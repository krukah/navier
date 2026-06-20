# Write-Path Build Plan

> Canon: [HYPERLIQUID.md](./HYPERLIQUID.md) is the authoritative wire spec (§4 signing, §5 action catalog,
> §6 order params, §10 scheduleCancel). [ROADMAP.md](../ROADMAP.md) Phase 3 and [BUILD.md](../BUILD.md)
> Phase 6 gate this work. CLAUDE.md §5.4 is the binding wire-correctness summary. This doc is the
> **execution plan** for the `hyperliquid` write path — the sub-tasks, file layout, test strategy, and the
> TODO-VERIFY checklist — not new canon.

The read path proved we can observe, record, and replay the venue. The write path is the last seam: turn an
`OrderPlan` into a signed, accepted exchange action. It is **signature-critical** — wrong msgpack ordering,
address casing, trailing-zero handling, or nonce sequencing yields a valid-looking signature the venue
silently rejects. Everything here is encoded **once** in `hyperliquid` and verified against the live HL
Python SDK before it ships.

## Latency frame

Unchanged (§2 of CLAUDE.md): RTT dominates the wire. The write path optimizes for **determinism, reliability,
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
  W4 --> W5["WP-5 · ExecutionSink (sync sign+enqueue) + WS post + REST fallback"]
  W5 --> W6["WP-6 · scheduleCancel dead-man's switch + ping"]
  W6 --> W7["WP-7 · approveAgent user-signed + app subcommand"]
  W7 --> W8["WP-8 · testnet smoke — HALT, needs account"]
```

| # | Task | Test | Risk |
| --- | --- | --- | --- |
| WP-0 | Pin an SDK commit; extract `(action, nonce, key) -> hash -> {r,s,v}` golden vectors | — | the oracle for everything below |
| WP-1 | `Network`, `L1Action` wire model + per-order struct (`a/b/p/s/r/t/c`, `{limit:{tif:"Alo"}}`, `grouping:"na"`), msgpack encode | bytes == SDK hash preimage | **highest** — field order, px/sz strings |
| WP-2 | `action_hash` = keccak(msgpack ++ nonce_be8 ++ vault_byte ++ expires_after) → phantom-agent EIP-712 → `{r,s,v}` | `{r,s,v}` == SDK, bit-for-bit | the signing gate |
| WP-3 | per-agent nonce cursor: strictly-increasing ms, bump-on-collision | monotonicity + collision bump | window exhaustion under load |
| WP-4 | translate venue `OrderAction`/`PlaceOrder` → `L1Action`; coalesce into fewest `batchModify`s | hand-built expectations | IP-weight discipline (`1 + floor(n/40)`) |
| WP-5 | `/exchange` envelope + WS `post` sender (≤100 inflight, id-correlated) + REST fallback + `ExecutionSink` impl | mock-WS integration | the async boundary (above) |
| WP-6 | `scheduleCancel` arm/refresh (≥5s spacing, 10/day) + ~50s ping | orchestration test | refresh cadence vs 5s floor |
| WP-7 | user-signed scheme (`approveAgent`): domain `HyperliquidSignTransaction`/42161, no action hash, no `expiresAfter` | golden vector | master-key path — isolate it |
| WP-8 | `app` wires agent creds + `Network::Testnet`; first tiny `Alo` order → cancel → batchModify → arm scheduleCancel | manual testnet smoke | **crosses the halt line** — account + go-ahead |

## File layout in `hyperliquid` (one type per file, mirroring the flat read-path convention)

```
network.rs         Network { Mainnet, Testnet } — source byte 'a'/'b', chain string, endpoints
action.rs          L1Action enum (Order/Cancel/CancelByCloid/Modify/BatchModify/ScheduleCancel)
order_wire.rs      per-order {a,b,p,s,r,t,c} + OrderType {limit:{tif}}; tif.rs holds Tif
modify_target.rs   ModifyTarget (oid|cloid, untagged) — how a batchModify names its target
wire_decimal.rs    base mantissa -> wire px/sz string (trailing-zero strip; inverse of from_decimal_str)
nonce.rs           per-agent strictly-increasing ms cursor
agent_wallet.rs    AgentWallet { key, address, nonce cursor }
action_hash.rs     msgpack ++ nonce_be8 ++ vault_byte ++ expires_after -> keccak256
phantom_agent.rs   EIP-712 Exchange domain + Agent type -> digest
signer.rs          ActionSigner impl -> Signature
signature.rs       Signature { r, s, v } wire shape
translate.rs       venue OrderAction/PlaceOrder -> L1Action (AssetId->a, Exec->p/s, Cloid->c)
exchange.rs        {action, nonce, signature, vaultAddress?, expiresAfter?} envelope
post.rs            WS post sender task (<=100 inflight, id correlation, REST /exchange fallback)
execution.rs       ExecutionSink impl (translate -> sign -> enqueue)
schedule_cancel.rs dead-man's-switch arm/refresh helper
user_signed.rs     approveAgent / user-signed actions (separate EIP-712 scheme)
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
