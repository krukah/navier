# Write-Path Build Plan

> Canon: [HYPERLIQUID.md](./HYPERLIQUID.md) is the authoritative wire spec (§4 signing, §5 action catalog,
> §6 order params, §10 scheduleCancel). [ROADMAP.md](../ROADMAP.md) Phase 3 and [BUILD.md](../BUILD.md)
> Phase 6 gate this work. [CONVENTIONS](../CONVENTIONS.md) §9 is the binding wire-correctness summary. This doc is the
> **execution plan** for the `hyperliquid` write path — the sub-tasks, file layout, test strategy, and the
> TODO-VERIFY checklist — not new canon.

The read path proved we can observe, record, and replay the venue. The write path is the last seam: turn an
`OrderPlan` into a signed, accepted exchange action. It is **signature-critical** — wrong msgpack ordering,
address casing, trailing-zero handling, or nonce sequencing yields a valid-looking signature the venue
silently rejects. Everything here is encoded **once** in `hyperliquid` and verified against the live HL
Python SDK before it ships.

## Latency frame

Unchanged (see the [README](../../README.md)): RTT dominates the wire. The write path optimizes for **determinism, reliability,
and headroom** — send over WS `post` (skip per-action TLS), batch requotes via `batchModify`, never pay taker,
bound exposure with `scheduleCancel`. Signing is CPU-only (msgpack + keccak + secp256k1); the network send is
async on the control plane. Neither is a tick-to-trade race.

## Settled decisions (this plan)

| Decision | Choice | Rationale |
| --- | --- | --- |
| msgpack | `rmp-serde` | controlled field ordering; the hashing preimage |
| keccak-256 + secp256k1 + EIP-712 | `alloy` (`alloy-primitives`, `alloy-signer-local`, `alloy-sol-types`) | tested EIP-712 typed-data hashing + recoverable signing; matches `eth-account` |
| master-key handling | one-shot `app` subcommand (`navier approve-agent`) | the funded master key is touched in exactly one isolated place; all action signing uses the agent key |
| `ExecutionSink` async boundary | **keep the sync trait** `submit(&mut self, &OrderPlan)`; sign synchronously, enqueue the signed envelope onto a channel a tokio task drains | no trait-boundary change; the engine/caller never blocks on I/O; the WS send stays fully async on the control plane |

The sync-shape decision is a **decoupling**, not a permanent stance: `submit` does the CPU work (translate →
sign) inline and hands a ready-to-send envelope to the control-plane sender over a queue, so the concurrency is
explicit and reason-about-able — producer (sync `submit`) / consumer (async `post` task) with the queue as the
single seam.

## Build order

Offline and CI-testable through WP-4; WP-5/6 use a mock WS; nothing sends a real action until WP-8 (account +
explicit go-ahead). WP-8 is the hard stop line — operator track, not in this loop.

```mermaid
flowchart TD
  W0["WP-0 · golden vectors from the Python SDK"] --> W1["WP-1 · action model + msgpack"]
  W1 --> W2["WP-2 · action_hash + phantom-agent EIP-712 + signer"]
  W2 --> W3["WP-3 · nonce manager"]
  W3 --> W4["WP-4 · OrderPlan -> L1Action translation"]
  W4 --> W5["WP-5 · Execution sink (sync sign+enqueue)"]
  W5 --> W6["WP-6 · scheduleCancel DeadMansSwitch"]
  W6 --> W7["WP-7 · approveAgent user-signed"]
  W7 --> TX["transport loop · WS post + REST fallback"]
  TX --> W8["WP-8 · testnet smoke — HALT, needs account"]
```

**Status — the offline code track is complete: WP-0..WP-7, the `navier agent` mint CLI, and the `ActionSender`
transport loop are all built and green.** Every signed action is proven byte-for-byte against the Python SDK.
Only WP-8 sits below the halt line — the first real send (and the live-verification of the transport socket +
`post` response shape): it needs a funded account and explicit go-ahead.

| # | Delivered | Status |
| --- | --- | --- |
| WP-0 | `(action, nonce, key) → hash → {r,s,v}` golden vectors (`tests/golden/`) | ✅ 11 vectors, 3 cross-checked vs the SDK's own tests |
| WP-1 | `Network`/`Tif`/`OrderWire` + the `L1Action` catalog; msgpack via `rmp-serde` `with_struct_map` | ✅ |
| WP-2 | `action_hash` → phantom-agent EIP-712 (`alloy`) → `AgentWallet::sign_l1` `{r,s,v}` | ✅ golden, byte-for-byte |
| WP-3 | `Nonce` per-agent cursor — strictly-increasing ms, bump-on-collision, no backward skew | ✅ unit |
| WP-4 | `translate(asset, &OrderPlan) → Vec<L1Action>`; `wire_decimal`; `ModifyTarget` (requote-by-cloid) | ✅ unit |
| WP-5 | `ExchangeRequest`/`PostRequest`/`Network` URLs + `Execution` impl `ExecutionSink` (sync sign+enqueue) | ✅ unit + JSON-shape |
| WP-6 | `DeadMansSwitch` `scheduleCancel` arm/refresh (≥5s spacing/future); the ~50s ping is already in `reader.rs` | ✅ unit |
| WP-7 | user-signed `approveAgent`: `MasterWallet` + hand-rolled EIP-712 (`HyperliquidSignTransaction`/**421614**); `navier agent` CLI mints + approves | ✅ 4 golden + dry-run; `--submit` operator-run |
| TX | **transport loop** — `ActionSender`: drains the egress channel → WS `post` (id-correlated, ≤100 inflight) → reconnect; `submit_rest` REST fallback | ✅ pure core unit-tested; live socket + response shape verified at WP-8 |
| WP-8 | `app` → `Network::Testnet`, drain egress over `ActionSender`, first `Alo` order → cancel → batchModify → arm scheduleCancel | ⛔ **HALT** — account + go-ahead |

## File layout in `hyperliquid` (one type per file, as shipped)

```
network.rs            Network { Mainnet, Testnet } — source byte 'a'/'b', chain, REST/WS URLs
tif.rs                Tif { Alo, Ioc, Gtc }
order_wire.rs         OrderWire {a,b,p,s,r,t,c} + private OrderType {limit:{tif}}
modify_target.rs      ModifyTarget (oid | cloid, untagged) — how a batchModify names its target
order_action.rs       OrderAction  (type:"order")
cancel_action.rs      CancelAction (type:"cancel", {a,o})
cancel_by_cloid_action.rs  CancelByCloidAction (type:"cancelByCloid", {asset,cloid})
batch_modify_action.rs     BatchModifyAction (type:"batchModify", {oid:ModifyTarget, order})
schedule_cancel_action.rs  ScheduleCancelAction (type:"scheduleCancel", time?)
l1_action.rs          L1Action — untagged enum over the five action structs
action_hash.rs        msgpack ++ nonce_be8 ++ vault_byte ++ expires_after -> keccak256
phantom_agent.rs      EIP-712 Exchange/1/1337/0x0 + Agent type -> digest (alloy sol!)
signature.rs          Signature { r, s, v } — minimal-hex r/s; serde -> {r,s,v}
sign_error.rs         SignError
agent_wallet.rs       AgentWallet — sign_l1 (agent key)
nonce.rs              Nonce — per-agent strictly-increasing ms cursor
wire_decimal.rs       base mantissa -> wire px/sz string (inverse of from_decimal_str)
translate.rs          venue OrderPlan -> Vec<L1Action> (AssetId->a, Exec->p/s, Cloid->c hex)
exchange.rs           ExchangeRequest {action, nonce, signature, vaultAddress?, expiresAfter?}
post_request.rs       PostRequest — WS post frame {method:"post", id, request:{type,payload}}
execution.rs          Execution<C: WallClock> impl ExecutionSink (translate -> sign -> try_send)
dead_mans_switch.rs   DeadMansSwitch — scheduleCancel arm/refresh policy
user_signed.rs        the HyperliquidSignTransaction EIP-712 digest (hand-rolled) + ABI word helpers
approve_agent.rs      ApproveAgent action + its EIP-712 hashStruct
master_wallet.rs      MasterWallet — approve_agent (master key, user-signed; operator, once)
```

## Test strategy — golden vectors are the spine

The signing layer gets the same treatment the read path got with `reference_journal`: a **bit-for-bit parity
oracle**. The HL Python SDK ships signing test vectors (`(action, nonce, key) -> hash -> {r,s,v}`). Port them as
Rust fixtures; WP-1/WP-2 pass *only* when they match exactly. That one gate proves msgpack ordering, action-hash
construction, and EIP-712 simultaneously — the wire analogue of the ADR-0003 parity invariant. Everything else is
plain unit tests (nonce monotonicity, translation, px strings). No network until WP-5's mock-WS tests; no real
send until WP-8, behind the account and an explicit go-ahead.

## TODO-VERIFY checklist (resolve against the pinned SDK before merging each)

- [ ] msgpack **field order** per action (order/cancel/cancelByCloid/modify/batchModify/scheduleCancel) — SDK order, not serde-default
- [ ] both EIP-712 schemes: phantom-agent (`Exchange`/1/1337/0x0, `Agent=[source,connectionId]`) and user-signed (`HyperliquidSignTransaction`/42161)
- [ ] `action_hash` byte layout: `nonce_be8`, `vault_byte` (`0x00` / `0x01`++addr20), `expires_after` (empty / `0x00`++be8)
- [ ] px/sz strings: trailing-zero strip, ≤5 sig figs AND ≤(6−szDecimals) dp, integer-always-valid, $10 min-notional + which price it is checked at
- [ ] nonce window: strictly > smallest of the 100 highest-seen; within (T−2d, T+1d); per-agent
- [ ] order keys `a/b/p/s/r/t/c`, `{limit:{tif:"Alo"}}`, `grouping:"na"`
- [ ] `approveAgent` wire fields + EIP-712 type tuple — **gates the operator track**
- [ ] WS `post` envelope + response shape + 100-inflight cap; REST `/exchange` fallback
- [ ] `scheduleCancel`: ≥5s out, omit=remove, 10 fires/UTC day, ≥5s between ops — reconcile refresh cadence

## Operator track (not in this loop — only the account holder can do it)

BUILD.md Phase 6: wallet → testnet USDC faucet → `approveAgent` (agent wallet — trades, cannot withdraw) →
store the agent key as a secret. Independent of the code track; the two converge only at the first testnet
order (WP-8). WP-7 produces the `approve-agent` tool that this track runs.
