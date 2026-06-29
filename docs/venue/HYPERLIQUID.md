# Hyperliquid Venue Spec

> Canon: see [ADR-0001](../DECISIONS.md#adr-0001) (hybrid runtime), [ADR-0005](../DECISIONS.md#adr-0005) (config-driven universe), [ADR-0006](../DECISIONS.md#adr-0006) (funding/mark/oracle distinctions). Terminology is defined once in [../GLOSSARY.md](../GLOSSARY.md) and used verbatim. This is a **spec**, not implementation; every Rust block is a **SKETCH** (illustrative shape, not compiled, not binding at field level — per [ADR-0004](../DECISIONS.md#adr-0004)).
>
> This document is the **authoritative source for wire correctness**. Hyperliquid's signing, rounding, nonce, rate-limit, and min-notional rules are exacting and signature-critical; they are encoded **once** in `hyperliquid` ([CRATES.md#hyperliquid](../ARCHITECTURE.md)) and never duplicated upstream. Nothing above `hyperliquid` knows the venue exists — the engine and sim program against `venue` traits ([CRATES.md#venue](../ARCHITECTURE.md)).

## 0. Latency reality and what this spec owns

Hyperliquid is reached over WebSocket/REST across the public internet (later from AWS `ap-northeast-1`, near the HL validators). **RTT to the matching engine dominates the wire** — tens of milliseconds we do not own. Therefore this spec optimizes for **determinism, low jitter, reliability, and headroom**, never kernel-bypass tick-to-trade. The venue-facing wins available to us are concrete and bounded:

- **Send over the WS `post` channel, not REST**, to skip the HTTP/TLS handshake per action (§3.3).
- **Batch requotes via `batchModify`** so one signed action moves N resting orders, conserving IP weight (§5, §7).
- **Never pay taker**: quote `Alo` (post-only) and rely on STP `expire maker` (§6, §11).
- **Bound worst-case exposure at the venue** with `scheduleCancel` (dead-man's switch) plus a WS ping heartbeat, so orders auto-cancel even if our process dies uncleanly (§10).
- **Reconnect/resync flawlessly** from `isSnapshot` acks and info queries (§9).

All of this lives on the **control plane** (tokio). The engine never touches a socket. See [RUNTIME.md](../RUNTIME.md) for the plane split and the ingress/egress rings; this doc specifies what the control plane actually says on the wire.

### Endpoints

|                                   | Mainnet                        | Testnet                                |
| --------------------------------- | ------------------------------ | -------------------------------------- |
| REST                              | `https://api.hyperliquid.xyz`  | `https://api.hyperliquid-testnet.xyz`  |
| WebSocket                         | `wss://api.hyperliquid.xyz/ws` | `wss://api.hyperliquid-testnet.xyz/ws` |
| `info` (POST, `application/json`) | `…/info`                       | `…/info`                               |
| `exchange` (POST, signed)         | `…/exchange`                   | `…/exchange`                           |

Mainnet vs testnet is **not just a URL swap**: it changes the EIP-712 phantom-agent `source` byte (`'a'` mainnet / `'b'` testnet, §4) and the user-signed `hyperliquidChain` field (`"Mainnet"` / `"Testnet"`). It is a single config-root enum (`app`) threaded into `hyperliquid`; mixing the two produces a valid-looking signature the venue rejects. Source: [HL GitBook — websocket](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/websocket).

---

## 1. Channel inventory — what navier consumes and emits

We separate **market-data channels** (per-coin, public) from **user channels** (per-address, our own orders/fills) and **action emission** (signed, outbound). Everything ingressing is normalized into `base` `MarketEvent`s and pushed onto the ingress ring; nothing venue-shaped reaches the engine.

| Channel           | Type        | Plane role                                       | Normalized to                            |
| ----------------- | ----------- | ------------------------------------------------ | ---------------------------------------- | -------------------- |
| `l2Book`          | WS sub      | depth → book reconstruction                      | `MarketEvent::Book{snapshot              | diff}`→`book` |
| `bbo`             | WS sub      | cheap top-of-book (fires only on BBO change)     | `MarketEvent::Bbo`                       |
| `trades`          | WS sub      | signed trade flow / CVD                          | `MarketEvent::Trade`                     |
| `activeAssetCtx`  | WS sub      | mark/oracle/funding/OI per asset                 | `MarketEvent::AssetCtx`                  |
| `orderUpdates`    | WS user sub | OMS reconciliation (acks/cancels/rejects)        | `MarketEvent::OrderUpdate` (looped back) |
| `userFills`       | WS user sub | inventory updates, realized fills                | `MarketEvent::Fill` (looped back)        |
| `userEvents`      | WS user sub | funding payments, liquidations, non-user cancels | `MarketEvent::UserEvent`                 |
| `post` (action)   | WS outbound | drain egress ring → sign → send                  | —                                        |
| `info` (REST)     | REST        | (re)seed state, validate universe                | seed only, not hot                       |
| `exchange` (REST) | REST        | fallback action send if WS `post` unhealthy      | —                                        |

The looped-back own-order/own-fill events (`orderUpdates`, `userFills`) re-enter the engine through the **same ingress ring** as market data; this is how the OMS and inventory views stay consistent with the venue without the engine ever doing I/O. See [OMS.md](../OMS.md) for reconciliation semantics.

---

## 2. Market-data channels (formats we parse)

Parsing uses `sonic-rs` with borrowed/zero-copy fields and **partial parse on the hot frames** — we parse only the fields a signal actually needs; large book frames are not fully deserialized. The WS reader task normalizes into `base` types before the ingress ring (see [CONVENTIONS.md](../CONVENTIONS.md) §JSON parsing).

Subscribe envelope:

```json
{ "method": "subscribe", "subscription": { "type": "l2Book", "coin": "BTC" } }
```

The server first acks on channel `subscriptionResponse`; subsequent messages use the subscription `type` as the channel name. Time-series/user channels send `isSnapshot:true` as the first message, then incremental diffs.

### 2.1 `l2Book`

```
WsBook { coin, time, levels: [ bids: WsLevel[], asks: WsLevel[] ] }
WsLevel { px: str, sz: str, n: u32 }   // n = number of orders aggregated at that level
```

Default ~20 levels/side. Optional `nSigFigs` (2–5) and `mantissa` (1|2|5, only when `nSigFigs=5`) coarsen the price grid — **we subscribe at full resolution** (no `nSigFigs`) so `book` reconstructs the true L2. `book` applies snapshot/diff in place, allocation-free (see [CRATES.md#book](../ARCHITECTURE.md)).

> **L4 (per-order, with addresses/oids) is NOT in the first-party API.** Public data tops out at L2 + our own `orderUpdates`. Queue-position-aware features are **deferred** behind an optional third-party/self-run-node feed (see [SIGNALS.md](../SIGNALS.md) and §Open questions). Do not design the MM to require queue position.

### 2.2 `bbo`

```
WsBbo { coin, time, bbo: [ bidLevel | null, askLevel | null ] }
```

Emitted only when the BBO **changes on a block** — strictly lighter than `l2Book`. We subscribe to both: `bbo` for low-latency microprice/imbalance refresh, `l2Book` for depth-dependent signals (multi-level OFI, impact). On any disagreement the `l2Book` snapshot is authoritative.

### 2.3 `trades`

```
WsTrade { coin, side, px, sz, hash, time, tid, users: [buyer, seller] }
```

`side` is the aggressor side. Feeds signed trade-flow / CVD (see [SIGNALS.md](../SIGNALS.md)). Note STP `expire maker` fills produce **no** public print (§11), so our own taking does not pollute the trade feed; conversely we cannot infer others' STP from `trades`.

### 2.4 `activeAssetCtx`

Perps `ctx` carries `funding`, `openInterest`, `markPx`, `midPx`, `oraclePx`, `dayNtlVlm`, `prevDayPx`, `impactPxs`. This is the single channel that delivers **mark, oracle, and funding together** — the prices the CARRY strategy and MM reservation pricing must keep distinct (§8). `impactPxs` (avg execution price to move `impact_notional_usd` into the book) drives the premium computation (§8.2).

> **TODO-VERIFY**: exact `activeAssetCtx` perps field set and types against a live `metaAndAssetCtxs` response. Field list above is from secondary parsing of the docs. Source: [HL GitBook — info/perpetuals](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/info-endpoint/perpetuals).

---

## 3. User channels and action emission

### 3.1 `orderUpdates` (user)

```
WsOrder { order: WsBasicOrder { coin, side, limitPx, sz, oid, timestamp, origSz, cloid }, status, statusTimestamp }
```

`status` ∈ {`open`, `filled`, `canceled`, `rejected`, `triggered`, `marginCanceled`, …}. The OMS keys believed resting state by `cloid`/`oid` and reconciles against this stream. **TODO-VERIFY**: full enumerated `status` value set against the live SDK; treat unknown statuses defensively (do not panic — see [CONVENTIONS.md](../CONVENTIONS.md) error rules).

### 3.2 `userFills` (user)

```
{ isSnapshot?, user, fills: WsFill[] }   // first msg isSnapshot:true, then incremental
```

Optional `aggregateByTime`. Each fill updates the per-instrument inventory view in the engine (looped back via ingress). `userEvents` (subscription `type:"userEvents"`, but the **channel name is `user`**) is a tagged union `{fills} | {funding} | {liquidation} | {nonUserCancel}` — we consume it for **funding accrual** (the actual hourly payment, §8) and liquidation/non-user-cancel alarms feeding [RISK.md](../RISK.md).

### 3.3 Action emission — `post` over WS

Preferred outbound path. Drains the egress ring, serializes/signs (§4), sends:

```json
{"method":"post","id":<n>,"request":{"type":"action","payload":{<action>}}}
```

Response on channel `post`: `{id, response:{type:"action"|"info"|"error", payload}}`. Max **100 inflight** `post` messages. REST `/exchange` is the **fallback** when the `post` channel is unhealthy (the action sender task degrades, never blocks the engine — backpressure is the egress ring filling, which [RISK.md](../RISK.md) treats as a connectivity-degraded signal). Source: [HL GitBook — post-requests](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/websocket/post-requests).

---

## 4. Signing — EIP-712, action hashing, and the agent-wallet model {#signing}

Two distinct signing schemes. Getting msgpack field order, address casing, or trailing-zero stripping wrong yields a signature the venue silently rejects. This is encoded once and verified against the live Python SDK before any action ships.

### 4.1 L1 actions (order / cancel / modify / batchModify / scheduleCancel)

Phantom-agent EIP-712. The signed digest is over an **action hash**, not the JSON:

```
action_hash = keccak256( msgpack(action) ++ nonce_be8 ++ vault_byte ++ expires_after_bytes )

vault_byte         = 0x00                       if no vaultAddress
                   = 0x01 ++ vault_address_20   if acting on a sub-account/vault
expires_after_bytes = (empty)                   if no expiresAfter
                    = 0x00 ++ expires_after_be8  if expiresAfter present

phantom_agent = { source: "a" (MAINNET) | "b" (TESTNET), connectionId: action_hash }
```

EIP-712 domain: `{ name:"Exchange", version:"1", chainId:1337, verifyingContract:0x0000…0000 }`. The `Agent` type = `[{source:string},{connectionId:bytes32}]`. Signature returned as `{r:hex, s:hex, v:int}`.

**Non-negotiable wire rules** (from [CONVENTIONS.md](../CONVENTIONS.md), restated here as the canonical home):

- msgpack **field ordering is fixed** — emit fields in the SDK's order, not serde-default order.
- addresses are **lowercase hex**.
- **strip trailing zeros** from every `px`/`sz` string before hashing (§7.3).
- nonce is **strictly increasing ms** (§nonces).

### 4.2 User-signed actions (transfers, approveAgent, approveBuilderFee, usdSend/spotSend)

Domain `{ name:"HyperliquidSignTransaction", version:"1", chainId:421614, verifyingContract:0x0000…0000 }`. These sign the typed-data fields directly (no action hash), and include `{ hyperliquidChain:"Mainnet"|"Testnet", signatureChainId:"0x66eee", … }`. **User-signed transfer actions must NOT include `expiresAfter`** (it is for L1 actions). The primary type names carry a colon, e.g. `HyperliquidTransaction:ApproveAgent(string hyperliquidChain,address agentAddress,string agentName,uint64 nonce)`.

> **VERIFIED 2026-06-20 (approveAgent)** against the live SDK `sign_agent`/`sign_user_signed_action`: `signatureChainId` is `"0x66eee"` = **421614** (Arbitrum Sepolia) — *not* `42161` — and the EIP-712 domain `chainId` equals that. Encoded once in `hyperliquid` (`user_signed`/`approve_agent`/`master_wallet`) and pinned by golden vectors (named + unnamed, both networks). **VERIFIED 2026-06-28** against the live SDK `exchange.py` and pinned by golden vectors: `updateLeverage` (`{type, asset, isCross, leverage}`) and `updateIsolatedMargin` (`{type, asset, isBuy, ntli}`, `ntli` = USD × 1e6) — both L1 phantom-agent-signed. Still **TODO-VERIFY** before implementing each: `createSubAccount`, `subAccountTransfer`, `approveBuilderFee`, `usdSend`/`spotSend`. Source: [signing.py](https://raw.githubusercontent.com/hyperliquid-dex/hyperliquid-python-sdk/master/hyperliquid/utils/signing.py).

### 4.3 Agent (API) wallet model

- We **never sign with the funded master key.** All action signing uses an **agent wallet** approved via `approveAgent` (a user-signed action from the master). Agents can sign but cannot be _queried_ for account data — info queries always use the master/sub address.
- **Each agent address has its own nonce set** (§nonces). Master starts with 3 API wallets, +2 per sub-account.
- Agents expire / are pruned on deregistration/expiry/funds-loss. **Do not reuse agent addresses.**
- **Scaling lever**: spread quoting across multiple agent wallets and/or sub-accounts to (a) widen the effective 100-nonce window, (b) parallelize signing, (c) multiply per-address rate-limit and open-order budgets (§rate-limits). This is a config + Allocator-budget concern, not a hot-path one.
- **Keystore-native approval**: navier can approve an *externally generated* agent address (`MasterWallet::approve_agent_request_hex`, `navier agent --agent-address 0x..`) — the agent key is created and held outside navier (e.g. a `cast` keystore) and is never generated or printed. Otherwise `navier agent` mints one in-place. Either path leaves the master key the only secret the binary touches. See [OPERATIONS.md](../OPERATIONS.md).

```rust
// SKETCH — hyperliquid. Shapes only.
pub struct AgentWallet { /* signing key, address, nonce cursor (per-agent) */ }
pub enum Network { Mainnet, Testnet }   // sets source byte 'a'/'b' and hyperliquidChain
pub trait ActionSigner {
    fn sign_l1(&self, action: &L1Action, nonce: u64, vault: Option<Address>, expires_after: Option<u64>) -> Signature;
    fn sign_user(&self, action: &UserSignedAction) -> Signature;
}
```

### 4.4 Nonces {#nonces}

Per-signer (master or agent) replay protection. Rules:

- nonce must be **strictly greater than the smallest of that signer's 100 highest-seen nonces**;
- never reused;
- within `(T − 2 days, T + 1 day)` where `T` is block time in ms.

Use the current wall-clock ms timestamp, **bump on collision** to stay strictly increasing. Because only the **100 most recent** nonces are tracked, a high-throughput MM sending many actions/second can exhaust the window on one agent — hence the multi-agent fan-out (§4.3). Nonce/wall-clock reads happen **only at the control-plane edge** (the engine clock is monotonic TSC, see [RUNTIME.md](../RUNTIME.md) time model). Source: [HL GitBook — signing](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/signing.md).

---

## 5. Exchange request envelope and action catalog

Envelope:

```
{ action, nonce: <ms>, signature: {r,s,v}, vaultAddress?: <sub/vault>, expiresAfter?: <ms> }
```

- `vaultAddress` — act on a sub-account/vault (signed by master/leader). Mirrors the `vault_byte` in the action hash (§4.1).
- `expiresAfter` — optional ms after which the action is rejected. **Caveat: an action canceled due to a stale `expiresAfter` consumes 5× the normal address rate limit** — use it deliberately, not as a default. User-signed transfers must omit it.
- Response: `{status:"ok", response:{type, data}}`.

### Actions we use

| Action           | Shape (abbreviated)                                         | navier use                                   |
| ---------------- | ----------------------------------------------------------- | -------------------------------------------- |
| `order`          | `{type:"order", orders:[…], grouping:"na", builder?:{b,f}}` | initial placement                            |
| `cancel`         | `{type:"cancel", cancels:[{a,o}]}`                          | cancel by oid                                |
| `cancelByCloid`  | `{type:"cancelByCloid", cancels:[{asset, cloid}]}`          | cancel by our cloid (preferred on reconcile) |
| `modify`         | `{type:"modify", oid, order}`                               | single requote (rare)                        |
| `batchModify`    | `{type:"batchModify", modifies:[{oid, order}]}`             | **primary requote primitive**                |
| `scheduleCancel` | `{type:"scheduleCancel", time?:<ms>}`                       | dead-man's switch (§10)                      |

`batchModify` atomically cancel+replaces many resting orders in one signed action — the standard MM requote, and the reason a full ladder requote costs near-constant IP weight (§7). `cancel`/`cancelByCloid` accept many cancels per action (1 IP request, N address requests). `grouping` is `"na"` for our quotes; `normalTpsl`/`positionTpsl` (TP/SL attachment) are not used by the MM. Source: [HL GitBook — exchange-endpoint](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/exchange-endpoint).

The egress ring carries `OrderPlan`s (place/cancel/batchModify primitives in `base` vocabulary); `hyperliquid` serializes/signs them — the engine never builds wire JSON. See [OMS.md](../OMS.md) for how the target book diffs into a minimal `OrderPlan`.

---

## 6. Order parameters we use

Per-order wire (abbreviated keys):

```
a = asset index (int, §12)        b = isBuy (bool)
p = price (str, §7.3)             s = size (str, §7.3)
r = reduceOnly (bool)             t = order type
c = cloid (128-bit hex, optional, navier-assigned)
```

Order type `t`:

- limit: `{limit:{tif:"Alo"|"Ioc"|"Gtc"}}`
- trigger: `{trigger:{isMarket, triggerPx, tpsl:"tp"|"sl"}}` — **not used by the MM**.

navier's parameter discipline:

- **`Alo` (Add-Liquidity-Only, post-only) is the default for all quotes.** We never cross, never pay taker. Relies on STP `expire maker` (§11) to avoid self-fills.
- **`Ioc`** only for the PREDICTION strategy's tightly-budgeted _taking_ intents, when expected edge exceeds taker fee + adverse-selection cost (see [PREDICTION.md](../strategy/PREDICTION.md)). `Gtc` is not used (we manage resting state ourselves).
- **`reduceOnly`** for inventory-shedding orders the Allocator/risk emits, so they can never flip us net. Note reduce-only/trigger orders may be **rejected at ≥1000 open orders** (§rate-limits).
- **`cloid`** is set on every order we place — 128-bit hex, navier-assigned — so the OMS reconciles by client id and survives oid-discovery races on `orderUpdates`. See [OMS.md](../OMS.md).

```rust
// SKETCH — base order-type vocabulary (venue-agnostic; hyperliquid maps to a/b/p/s/r/t/c).
pub enum Tif { Alo, Ioc, Gtc }
pub struct Cloid(/* u128, hex on wire */);
pub struct OrderIntentWire { asset: AssetId, side: Side, px: Pxx, sz: Qty, reduce_only: bool, tif: Tif, cloid: Cloid }
```

---

## 7. Rate limits, weights, and our budget {#rate-limits}

Two independent budgets: **per-IP weight** and **per-address request count**. We track both in the rate-limit governor on the control plane and expose headroom to [RISK.md](../RISK.md) so quoting throttles _before_ we hit a wall.

### 7.1 Per-IP (aggregate, 1200 weight / minute)

- Info weights: `2` (l2Book, allMids, clearinghouseState, orderStatus, spotClearinghouseState, exchangeStatus), `20` (most others), `60` (userRole). Data-heavy endpoints add weight per 20 items returned.
- **Exchange action weight = `1 + floor(batch_len / 40)` per IP.** A 79-order batch = weight 2. **This is why `batchModify` is the requote primitive** — a full multi-instrument requote folded into few large batches costs a handful of weight, not one-per-order. Here `batch_len` (n) is the element count of a _single_ action's array (orders/cancels/modifies); K separate batched actions in one tick cost `sum_i (1 + floor(n_i/40))`, **not** `1 + floor((sum_i n_i)/40)` — so coalescing into fewer, larger actions is what conserves weight.
- WS limits: 10 connections/IP, 30 new conn/min, 1000 subscriptions, 10 unique users for user subs, 2000 msgs/min, 100 inflight `post`.

### 7.2 Per-address

- **1 request per 1 USDC cumulative traded volume** since address inception, plus a **10000-request initial buffer**. Throttled → 1 request / 10s.
- **Cancels get a higher cap**: `min(limit + 100000, limit * 2)` — so we can _always_ cancel even when throttled. The kill switch and `scheduleCancel` rely on this.
- **Open-order cap**: `1000 + 1 per 5M USDC volume`, capped at **5000**. At ≥1000 open orders, new reduce-only/trigger orders may be rejected.
- During congestion, an address is limited to ~2× its previous-day maker-share of block space.

### 7.3 navier budget policy

- **Maintain healthy maker fill volume** — it expands both the per-address request budget and the open-order cap. This is a first-class operational goal, not incidental.
- **Batch aggressively** to conserve IP weight; coalesce requotes within an engine tick into the fewest `batchModify` actions.
- **Shared budget across the universe**: IP weight, address requests, and open-order cap are _shared_ across all instruments and split per instrument by the Allocator (see [FRAMEWORK.md](../strategy/FRAMEWORK.md#allocator)). Multi-agent/sub-account fan-out (§4.3) multiplies per-address budgets but **not** the per-IP 1200/min — IP weight is the binding constraint from a single box.
- **Never let a stale `expiresAfter` fire** (5× penalty, §5).

Source: [HL GitBook — rate-limits](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/rate-limits-and-user-limits). **TODO-VERIFY**: precise reduce-only/trigger rejection rules at ≥1000 open orders, and whether the `f` "fast" flag on cancel/cancelByCloid currently does anything beyond rejecting trigger orders (docs imply no-op).

---

## 8. Funding, mark, and oracle — keep them distinct {#funding}

This is the most error-prone area for a perp MM and the one ADR-0006 explicitly calls out. **Three prices, three purposes; never conflate them.**

| Price      | Formula (summary)                                                                                               | Drives                                     | Update             |
| ---------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------ | ------------------ |
| **Oracle** | weighted median of CEX **spot** mids (Binance 3, OKX 2, Bybit 2, Kraken 1, Kucoin 1, Gate 1, MEXC 1, HL-spot 1) | **funding**                                | ~3s, by validators |
| **Mark**   | median of {oracle + 150s EMA(HL mid − oracle); median(HL bid, ask, last); weighted-median CEX **perp** mids}    | margin, liquidation, TP/SL, unrealized PnL | ~3s                |
| **Mid**    | HL perp book mid                                                                                                | reference only                             | per book update    |

The oracle deliberately **excludes HL's own perp book** (manipulation-resistant). Mark **includes** it. CARRY and MM reservation pricing **must use the correct price per purpose** — funding math is oracle-denominated; our liquidation distance and unrealized PnL track mark.

### 8.1 Funding interval and payment

**Funding is HOURLY** (not Binance's 8h) and **paid on the ORACLE price**:

```
payment = position_size * oracle_px * funding_rate          // at each hour boundary
F = avg_premium + clamp(interest_rate - premium, -0.0005, +0.0005)
interest_rate = 0.01% per 8h = 0.00125% per hour   (TODO-VERIFY: assumed from the Binance 8h convention — confirm HL's constant against live docs)
F capped at ±4% / hour
```

`F > 0` → longs pay shorts. `avg_premium` is the premium sampled every 5s and averaged over the hour.

### 8.2 Premium

```
premium = ( max(impact_bid_px - oracle_px, 0) - max(oracle_px - impact_ask_px, 0) ) / oracle_px
```

where `impact_bid_px`/`impact_ask_px` are the average execution prices to trade `impact_notional_usd` into the book (delivered in `activeAssetCtx.impactPxs`, §2.4). HIP-3 (builder-deployed) perps use `premium = 0.5*(impact_bid + impact_ask)/oracle - 1`.

### 8.3 navier consumption

- **CARRY** ([CARRY.md](../strategy/FUNDING_CARRY.md)) tilts `target_inventory` toward the funding-collecting side when the hourly rate justifies the inventory risk, and folds expected funding into the reservation price (hold carry-positive inventory longer, shed carry-negative faster).
- The **actual** funding payment arrives on `userEvents` (`{funding}`); the **predicted/realized** rate and next-funding time come from `activeAssetCtx` and the `predictedFundings`/`fundingHistory` info queries. The recorder ([RECORDING.md](../RESEARCH.md)) captures all three so sim/research reproduce carry PnL.
- **MM** reservation pricing uses **microprice** (off the book) for centering and **mark** for risk/liquidation distance — never oracle.

Sources: [HL GitBook — funding](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/funding), [robust-price-indices](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/robust-price-indices).

---

## 9. Reconnect, resync, and state seeding

HL warns disconnects happen without announcement; MMs must handle graceful reconnect. The reconnect/resync supervisor (control plane, [RUNTIME.md](../RUNTIME.md)) owns this:

1. On (re)connect, **re-subscribe** all channels.
2. **Seed state** from the `isSnapshot:true` first message on each time-series/user channel (`l2Book`, `userFills`, `orderUpdates`).
3. **Re-query authoritative state** via `info`: `clearinghouseState` (positions, margin), `openOrders`/`frontendOpenOrders` (resting orders), `userFills` (recent fills). Reconcile the OMS believed-resting set against `openOrders` — cancel orphans, re-place missing quotes. See [OMS.md](../OMS.md) reconciliation.
4. **Until resync completes, do not quote.** On disconnect the engine widens/halts via [RISK.md](../RISK.md) connectivity state; the `scheduleCancel` dead-man's switch (§10) bounds exposure regardless of process health.

Reconciliation corrections loop back through the **ingress ring** as `MarketEvent`s — the engine learns the corrected OMS state the same way it learns everything else.

### Info endpoints we call (seed/validate only — never hot path)

| Query                               | Returns                                              | navier use                           |
| ----------------------------------- | ---------------------------------------------------- | ------------------------------------ |
| `meta`                              | perp universe + margin tables                        | universe validation at startup (§12) |
| `metaAndAssetCtxs`                  | `[meta, assetCtxs[]]`, ctx aligned to universe index | seed mark/oracle/funding/impactPxs   |
| `clearinghouseState`                | positions, margin, account value                     | resync inventory/margin              |
| `openOrders` / `frontendOpenOrders` | resting orders                                       | OMS reconcile                        |
| `userFills`                         | fill history                                         | inventory resync                     |
| `fundingHistory`                    | `[{coin, fundingRate, premium, time}]`               | CARRY research/seed                  |
| `predictedFundings`                 | cross-venue predicted rates + nextFundingTime        | CARRY                                |
| `perpsAtOpenInterestCap`            | OI-capped perps                                      | risk gate (avoid capped names)       |

**Testnet faucet (operator, onboarding).** `POST /info {type:"claimDrip", user:<addr>}` — **unsigned** — credits 1,000 mock USDC to `user`, gated venue-side by a prior **mainnet** deposit on the same address (anti-sybil). Testnet only. Wired as `hyperliquid::claim_drip` / `navier faucet`; full operator runbook in [OPERATIONS.md](../OPERATIONS.md).

---

## 10. scheduleCancel — the dead-man's switch {#schedule-cancel}

`{type:"scheduleCancel", time?:<ms>}`:

- `time` must be **≥ 5s in the future**; on trigger, **all open orders cancel**.
- Omitting `time` **removes** the schedule.
- **Max 10 actual triggers per UTC day; min 5s between operations.** The 10/day cap is on _fires_, not on rescheduling.

navier policy: the liveness task pushes the scheduled cancel time forward continuously (e.g. every few seconds, target a few seconds out) so that **if our process dies, all orders auto-cancel at the venue within seconds** — our worst-case exposure bound, independent of process health. Paired with the WS **ping heartbeat** (`{"method":"ping"}` → `{"channel":"pong"}`; ping ~every 50s because the **server closes after 60s** of inbound silence).

This pairs with the kill switch ([RISK.md](../RISK.md)): emergency shutdown fires a blanket cancel _and_ relies on the already-armed `scheduleCancel`. Because rescheduling counts against neither the trigger cap nor (meaningfully) the rate budget, and cancels have the elevated rate cap (§rate-limits), we can always disarm/rearm. See [RUNTIME.md](../RUNTIME.md) shutdown section.

> Reconcile the "few seconds out, refreshed every few seconds" cadence against the 5s-minimum-between-ops constraint at implementation — the refresh interval must respect the 5s floor. **TODO-VERIFY** exact minimum-spacing semantics. Source: [HL GitBook — exchange-endpoint](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/exchange-endpoint).

---

## 11. Self-trade prevention (`expire maker`)

When an aggressing order would match a resting order **from the same address**, HL cancels the resting (maker) order instead of filling — **`expire maker`**, currently the only documented STP mode (TODO-VERIFY exclusivity against the live venue; STP options can change). **No fee, no public trade print**; the aggressor continues against liquidity behind our quote.

navier implication: we quote `Alo` (post-only) and never worry about washing against ourselves. A PREDICTION `Ioc` taker that would hit our own resting bid simply expires that maker order and takes the next level — clean, free, invisible. Note STP is **per address**, so multi-agent/sub-account fan-out (§4.3) means orders on _different_ agents/subs **can** self-cross and print — the Allocator must net opposing intents into one address's book per instrument (see [FRAMEWORK.md](../strategy/FRAMEWORK.md#allocator)) so we never quote both sides across two addresses on the same name. Source: [HL GitBook — self-trade-prevention](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/self-trade-prevention).

---

## 12. Per-asset specs and how base models them

### 12.1 Asset index (`a` field)

```
perp                    : a = index in meta universe            (BTC = 0 on mainnet)
spot                    : a = 10000 + spotInfo.index
builder-deployed perp   : a = 100000 + perp_dex_index*10000 + index_in_meta
```

The universe is **config-driven and validated against `meta` at startup** (ADR-0005) — no hard-coded asset indices. Indices shift as HL adds markets; we resolve `name → a` from the live `meta` universe each session.

### 12.2 Tick / lot / price rounding

```
size  : rounded to szDecimals (per-asset, from meta)
price : valid iff  (≤ 5 significant figures)  AND  (≤ MAX_DECIMALS - szDecimals decimal places)
        MAX_DECIMALS = 6 (perps), 8 (spot)
        integer prices are ALWAYS valid regardless of sig figs
min notional : $10  (orders below ~$10 value rejected)
```

Examples (perp): `1234.5` valid; `1234.56` invalid (6 sig figs); `0.001234` valid; `0.0012345` invalid (7 decimals). With `szDecimals=1`, allowed decimals = `6 − 1 = 5`. **Strip trailing zeros** before signing (§7.3 / §4.1).

### 12.3 base modeling

These rules become **type-level invariants**, not runtime asserts. `Pxx`/`Qty`/`Notional` are fixed-point newtypes carrying per-`AssetId` metadata; an intent that violates tick/lot/sig-fig/min-notional **cannot be constructed** that reaches the wire (see [CONVENTIONS.md](../CONVENTIONS.md) §Newtype discipline). Strategies do float math internally, then convert to tick/lot-valid newtypes before any intent leaves the strategy (ADR-0002).

```rust
// SKETCH — base. Per-asset metadata sourced from `meta` at startup.
pub struct AssetId(/* perp universe index, resolved from name at startup */);
pub struct Instrument {
    asset: AssetId,
    sz_decimals: u8,
    max_decimals: u8,     // 6 perp / 8 spot
    max_leverage: u8,
    margin_table_id: u32, // → margin tiers (§12.4)
    // tick/lot derived from sz_decimals + max_decimals + 5-sig-fig rule; $10 min-notional
}
// Construction enforces: round-to-szDecimals, ≤5 sig figs AND ≤(max_decimals−sz_decimals) dp, ≥$10.
pub fn round_price(raw: f64, inst: &Instrument) -> Option<Pxx>; // None if it can't be made valid ≥ min-notional
```

### 12.4 Margin and leverage

- Initial margin = `position_notional / leverage`; integer leverage `1..=maxLeverage`, validated **only at entry**.
- Maintenance margin = **half** the initial margin at max leverage (liquidation leverage = 2× max leverage).
- **Margin tiers** reduce max leverage for larger positions via the meta margin table (`lowerBound notional → maxLeverage`); pulled live from `meta.marginTables`.
- Liquidation when `account_value < maintenance_margin_fraction * total_notional`. Withdrawable requires `remaining_margin ≥ max(initial_margin_required, 0.1 * total_position_value)`.
- Cross pools collateral + unrealized PnL across positions; isolated confines per asset; `strictIsolated` cannot remove margin. `updateLeverage`/`updateIsolatedMargin` adjust these.

> Margin tiers (`lowerBound notional → maxLeverage`) are pulled live from `meta.marginTables` and keyed onto each `Instrument` (`max_leverage_at`); the exact per-asset numerics stay venue-sourced, never hard-coded. `updateLeverage`/`updateIsolatedMargin` wire fields are **VERIFIED** against the SDK and golden-tested (§4.1). Source: [HL GitBook — margining](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/margining), [tick-and-lot-size](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/tick-and-lot-size).

---

## 13. Fees and the maker-rebate situation {#fees}

Perp fees are tiered by 14-day rolling volume. **The base-tier maker fee sign is unresolved in the research** and matters for whether MM spread capture must clear a maker _cost_ or banks a maker _rebate_ — treat conservatively (assume maker **pays** base) until verified.

| 14d volume | taker  | maker                         |
| ---------- | ------ | ----------------------------- |
| base       | 0.045% | **0.015% (TODO-VERIFY sign)** |
| > $5M      | 0.040% | 0.012%                        |
| > $25M     | 0.035% | 0.008%                        |
| > $100M    | 0.030% | 0.004%                        |
| > $500M    | 0.028% | 0%                            |
| > $2B      | 0.026% | 0%                            |
| > $7B      | 0.024% | 0%                            |

- **Maker-volume-share rebates** (true negatives, paid to maker): share > 0.5% → −0.001%, > 1.5% → −0.002%, > 3.0% → −0.003%.
- HYPE staking discounts 5%–40%.
- Spot: base taker 0.070% / maker 0.040%; spot volume counts **2×** toward the tier.
- Fees assessed at end of UTC day; rebates credited continuously.
- Sub-accounts inherit the master's fee tier (referral discounts excluded).

The MM economics ([MARKET_MAKING.md](../strategy/MARKET_MAKING.md)) and sim fee model ([SIMULATION.md](../RESEARCH.md)) must use the **verified** base maker sign — the difference between paying 1.5 bps and earning a rebate flips half-spread breakevens.

> **TODO-VERIFY** (economics-critical): exact base-tier maker fee **sign and value**. The fetched page rendered base maker as positive `0.015%` in one place; the tier table shows positive maker fees declining to 0, with _separate_ negative maker-share rebate tiers. Confirm against the live page. Source: [HL GitBook — fees](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/fees).

---

## 14. Builder codes and sub-accounts (deferred but specified)

**Builder codes**: `order.builder = {b:builderAddress, f:feeTenthsBp}` (`10` = 1 bp; max 10 bps perps). Requires the user to first sign `approveBuilderFee` (master, not agent). **Not used in this pass** — noted for completeness; if navier ever fronts flow for a builder, this is the hook.

**Sub-accounts**: up to 10 after $100k volume, +1 per $100M, max 50. Act via `vaultAddress`; each sub-account has its **own** address rate-limit budget and open-order cap — the parallelization lever (§4.3, §rate-limits). Managed via `createSubAccount`/`subAccountTransfer`. **TODO-VERIFY** wire fields (§4.2). Sources: [builder-codes](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/builder-codes), [sub-accounts](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/sub-accounts).

---

## 15. Venue-abstraction boundary (sketch)

`hyperliquid` is the **only** implementor of the `venue` traits ([CRATES.md#venue](../ARCHITECTURE.md)); the engine and sim never name it. This keeps the system venue-agnostic and the sim a drop-in.

```rust
// SKETCH — venue traits hyperliquid implements (and sim mocks).
pub trait MarketDataSource {  // WS feeds → normalized MarketEvents onto the ingress ring
    fn subscribe(&mut self, instruments: &[AssetId]) -> Result<(), VenueError>;
    // reader tasks push MarketEvent into the ingress ring (base vocabulary)
}
pub trait ExecutionSink {     // drains egress OrderPlans → serialize/sign/send
    fn submit(&self, plan: &OrderPlan) -> Result<(), VenueError>; // batchModify/cancel/place
}
pub trait AccountState {      // info seeding + reconcile
    fn clearinghouse(&self) -> Result<AccountSnapshot, VenueError>;
    fn open_orders(&self) -> Result<Vec<RestingOrder>, VenueError>;
}
```

---

## Open questions

Deferred decisions and unverified external facts (each **TODO-VERIFY** names the source to check before implementing the dependent code):

- **TODO-VERIFY (economics-critical)** — base-tier perp **maker fee sign and value** (§13). Flips MM half-spread breakevens. Source: [fees](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/fees).
- **TODO-VERIFY (signature-critical)** — exact wire fields + EIP-712 type tuples for `createSubAccount`, `subAccountTransfer`, `approveBuilderFee`, `usdSend`/`spotSend` (§4.2). Read live `exchange.py` / `signing.py`. (`updateLeverage`, `updateIsolatedMargin`, `approveAgent` are VERIFIED + golden-tested.)
- Per-asset margin-tier numerics are pulled live from `meta.marginTables` and never hard-coded (§12.4).
- **TODO-VERIFY** — exact `activeAssetCtx` perps ctx field set/types vs a live `metaAndAssetCtxs` response (§2.4).
- **TODO-VERIFY** — full enumerated `orderUpdates` `status` values (§3.1); engine treats unknowns defensively.
- **TODO-VERIFY** — reduce-only/trigger rejection rules at ≥1000 open orders, and whether the `f` "fast" cancel flag is currently a no-op (§7.3).
- **TODO-VERIFY** — `scheduleCancel` minimum-spacing semantics vs our refresh cadence; reconcile the "refresh every few seconds" loop with the 5s-between-ops floor (§10).
- **TODO-VERIFY** — exact `$10` min-notional rejection threshold and whether it is evaluated at mark/mid/limit price (§12.2).
- **TODO-VERIFY** — `webData2` vs `webData3` schema if we ever depend on either (we currently do not).
- **DEFERRED** — **L4 (per-order/queue-position) feed**: not in the first-party API; available only via self-run node or third-party indexer (e.g. Dwellir). Confirm provider availability, licensing, and cost before designing any queue-position-aware signal. The MM must not require it (§2.1, [SIGNALS.md](../SIGNALS.md)).
- **DEFERRED** — **multi-agent / multi-sub-account topology** for budget multiplication (§4.3): how many agents/subs, how the Allocator splits per-address budget and avoids cross-address self-crossing (§11). Specified as a lever; the concrete topology is a deployment decision.
- **DEFERRED** — **builder codes** (§14): hook documented, not used this pass.
- **DEFERRED** — **`tokio-tungstenite` vs `fastwebsockets`**: start with `tokio-tungstenite`; switch only if WS framing CPU profiles hot ([CONVENTIONS.md](../CONVENTIONS.md)).
