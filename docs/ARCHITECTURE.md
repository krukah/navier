# System Architecture

The shape of navier: which crates exist, how they depend on one another, where the
async/sync boundary sits, and how one quote cycle flows from a market-data frame on
the wire to an `OrderPlan` headed back out to Hyperliquid. This document is the map.
For hot-loop internals — pinning, wait strategies, ring mechanics, clocks, jitter
budget — see [./RUNTIME.md](./RUNTIME.md). For the strategy contract and the
Allocator, see [./FRAMEWORK.md](./strategy/FRAMEWORK.md). For HL wire specifics, see
[./HYPERLIQUID.md](./venue/HYPERLIQUID.md). Vocabulary lives in [../GLOSSARY.md](./GLOSSARY.md).

## Framing

navier talks to Hyperliquid over WebSocket/REST across the public internet (and
later AWS `ap-northeast-1`, near the HL validators). Round-trip time to the matching
engine dominates the wire — tens of milliseconds — and there is nothing in our box we
can do about that number. So the architecture is not organized around shaving
nanoseconds off framing. It is organized around four things we _can_ control:
**determinism, low jitter, reliability, and headroom**. The job of every boundary
drawn below is to ensure navier is never its own bottleneck: never stalls through a
volatility burst, never allocates or blocks or takes a lock on the decision path,
reconnects flawlessly, and keeps its tail latency tight enough that the only variable
latency in the loop is the network.

That goal forces the central structural decision (ADR-0001): a **two-plane** system.
A tokio multi-thread runtime owns all I/O and orchestration — the _control plane_. One
or more core-pinned, busy-spinning `std::thread` workers own the decision loop — the
_engine_ / _hot path_. The two communicate **only** through lock-free SPSC ring
buffers at two well-defined edges. Nothing latency-critical ever touches the tokio
scheduler.

## Component diagram

```
                          HYPERLIQUID  (WS / REST  —  public internet / AWS)
                                 │  RTT dominates the wire (~tens of ms)
        ┌────────────────────────┼───────────────────────────────────────────┐
        │ inbound feeds                                       outbound actions │
        ▼                                                                      ▲
┌───────────────────────────────── CONTROL PLANE  (tokio multi-thread) ───────────────┐
│                                                                                       │
│  WS reader tasks            action sender             liveness            rate-limit  │
│  l2Book / bbo / trades      drains egress ring        scheduleCancel      governor    │
│  activeAssetCtx             msgpack + EIP-712 sign     dead-man's switch   (IP weight, │
│  user: orderUpdates,        WS 'post' (REST fallback)  + WS ping ~50s      per-addr)   │
│        userFills,                  ▲                                                   │
│        userEvents                  │                  reconnect / resync supervisor    │
│      │  parse (sonic-rs,           │                  re-subscribe, re-seed from        │
│      │  borrowed/zero-copy)        │                  isSnapshot + info queries,         │
│      ▼  normalize → navier-core    │                  reconcile OMS on every connect     │
│  ┌──────────────┐                  │                                                    │
│  │ MarketEvent  │   own fills/order-updates looped back as MarketEvents ───┐            │
│  └──────┬───────┘                  │                                       │            │
│         │                          │                                       │            │
└─────────┼──────────────────────────┼───────────────────────────────────────┼──────────┘
          │                          │                                       │
   ╔══════▼═══════╗  INGRESS RING     ║  EGRESS RING        ╔═════════════════▼═══════════╗
   ║  SPSC (POD,  ║  control → engine  ║  engine → control   ║   recorder TAP (off-path)   ║
   ║  no alloc)   ║                    ║                     ║   drained on a low-priority ║
   ╚══════╤═══════╝                    ╚═══════▲════════════ ║   thread, never in-loop     ║
          │                                    │             ╚═════════════════════════════╝
          │                                    │                    navier-record → disk
┌─────────▼────────────────────────────────────┼──────── ENGINE / HOT PATH ───────────────┐
│           core-pinned, busy-spin std::thread  │   allocation-free, syscall-free steady    │
│                                               │                                            │
│  drain ingress (batched)                      │   push OrderPlan onto egress              │
│        │                                      │            ▲                              │
│        ▼                                      │            │                              │
│  navier-book      → navier-signal  →  navier-strategy  →  Allocator  →  navier-risk  →  navier-oms
│  in-place L2        FeatureSnapshot    QuoteIntents       net target    clamp/scale/   diff target vs
│  reconstruct        (microprice,       per strategy       book per      veto;          believed resting
│  + BBO              OFI, CVD,           (pure fns)         instrument    kill switch /   → minimal OrderPlan
│                     VPIN, funding,                        (one shared   connectivity    (place/cancel/
│                     lead-lag)                             order set)    state)          batchModify)
└───────────────────────────────────────────────────────────────────────────────────────────┘

       SIM SUBSTITUTION: navier-sim provides an in-memory navier-venue impl + virtual
       Clock, fed by navier-record data, and runs the SAME book→signal→strategy→
       allocator→risk→oms code paths. navier-hyperliquid is simply not present.
```

Read the engine row left-to-right: that is the steady-state quote cycle. Read the
control plane as a set of independently supervised, restartable tokio tasks that feed
and drain the engine but make **no quoting decisions**. The recorder is a tap, not an
inline stage. The sim is a swap at the `navier-venue` seam, not a parallel code path.

## Crate map

One Cargo workspace, edition 2024, one crate per node, all prefixed `navier-`, dir =
crate name. The DAG is acyclic with `navier-core` at the root. `navier-app` is the
only crate that may name `navier-hyperliquid`; everything above the venue layer
programs against `navier-venue` traits so the engine and sim stay venue-agnostic.

| Crate                  | Responsibility                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Depends on                                             |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| **navier-core**        | Domain vocabulary, pure types, zero I/O. `Price`/`Qty`/`Notional` fixed-point newtypes (tick/lot/MAX_DECIMALS=6 rounding, $10 min-notional enforced at the type level), `Side`, `AssetId`/`Instrument` with szDecimals/tick/lot/leverage/margin metadata, `Cloid`/`Oid`, monotonic + wall timestamps, the injectable `Clock` trait, error types.                                                                                                                              | —                                                      |
| **navier-book**        | Order-book reconstruction from L2 snapshots/diffs + BBO; depth, microprice, imbalance, top-of-book accessors. In-place, allocation-free updates for the hot loop.                                                                                                                                                                                                                                                                                                             | core                                                   |
| **navier-venue**       | Venue-abstraction traits: `MarketDataSource`, `ExecutionSink`, `AccountState`, and the normalized event/command DTOs they exchange (all in core vocabulary). Pure traits + types.                                                                                                                                                                                                                                                                                             | core                                                   |
| **navier-hyperliquid** | The HL implementation of `navier-venue`: WS feeds + user channels, REST info/exchange, WS `post` action send, msgpack hashing + phantom-agent EIP-712 signing with agent wallets, nonce management, scheduleCancel, asset-index/price-rounding rules, normalization to core types. Encodes hourly funding on oracle price, mark vs oracle, Alo, STP, batchModify, rate-limit weights.                                                                                         | core, venue, book                                      |
| **navier-signal**      | Composable feature computation over book/trade/funding streams: microprice, multi-level OFI, trade-flow/CVD, VPIN-style toxicity, funding/carry context, cross-venue lead-lag. Produces the read-only `FeatureSnapshot`. Definitions are the live/sim/research parity contract.                                                                                                                                                                                               | core, book                                             |
| **navier-strategy**    | The `Strategy` trait, the Portfolio/Allocator composition machinery, and the three families: `mm` (AS/GLFT spread+inventory), `carry` (funding), `prediction` (OFI/flow/lead-lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)` emitting `QuoteIntent`s — never orders, never touching venue/OMS/risk or each other.                                                                                                                          | core, signal                                           |
| **navier-risk**        | Pre-trade checks on the composed target book: position/inventory limits, notional/leverage caps, drawdown + kill switches, connectivity-loss state machine, rate-limit/open-order-cap awareness. Clamp / scale / veto; triggers emergency shutdown.                                                                                                                                                                                                                           | core, signal                                           |
| **navier-oms**         | Order lifecycle state machine + reconciliation. Tracks believed resting orders by `Cloid`/`Oid`, diffs the risk-approved target book into a minimal `OrderPlan` (place/cancel/batchModify/cancelByCloid), enforces throttling + nonce budget, reconciles believed vs venue state from orderUpdates/userFills and on reconnect. Emits plans, not wire actions.                                                                                                                 | core, venue                                            |
| **navier-engine**      | The hybrid runtime. Spawns and pins the busy-spin engine thread(s), owns the spin-loop wiring (book→signal→strategy→allocator→risk→oms→plan), constructs and owns the ingress/egress SPSC rings, wires the tokio control plane (venue tasks, liveness/scheduleCancel, reconnect/resync supervisor, rate-limit governor, telemetry), owns the engine `Clock`, backpressure policy, graceful/emergency shutdown. **Programs against `navier-venue`, not `navier-hyperliquid`.** | core, venue, book, signal, strategy, risk, oms         |
| **navier-record**      | Market-data + own-order-event recorder and the versioned, self-describing on-disk format. Captures L2 snapshots+diffs, BBO, trades, funding/asset-ctx, our order/fill events, with monotonic + wall + venue timestamps. The format is the research contract. Records off the control plane / dedicated low-priority drain — never in the spin loop.                                                                                                                           | core, venue                                            |
| **navier-sim**         | Event-driven simulator. Replays recorded (or synthetic) data through the SAME signal/strategy/risk/oms code paths used live, via an in-memory `navier-venue` impl and a virtual `Clock`. Models fills, fees (maker rebate/taker), funding accrual, latency. Hosts the replay-parity test harness.                                                                                                                                                                             | core, venue, book, signal, strategy, risk, oms, record |
| **navier-app**         | Binaries + composition root: live trader (injects `navier-hyperliquid` into `navier-engine`), recorder, replay/backtest runner (drives `navier-sim`). Owns config loading/validation (universe from HL meta, per-instrument params, core pinning/isolation, agent-wallet/credentials), CLI, process lifecycle. **The only crate that depends on `navier-hyperliquid`.**                                                                                                       | all                                                    |

### Dependency DAG

```
                              navier-core
            ┌───────────┬──────────┬─────────┬──────────────┐
            ▼           ▼          ▼         ▼              ▼
       navier-book  navier-    navier-   navier-       (Clock, newtypes,
            │        venue      signal*   record        AssetId used by all)
            │          │          ▲ *signal also deps book
            │          │          │
            ▼          │          ▼
   (book feeds signal) │     navier-strategy ──┐
            │          │          │            │ (strategy deps signal)
            │          │          ▼            │
            │          │     navier-risk  (deps core, signal)
            │          ▼
            │     navier-oms   (deps core, venue)
            │          │
            ▼          ▼
        ┌──────── navier-engine ────────┐   deps: core, venue, book,
        │   (programs against venue)    │         signal, strategy, risk, oms
        │                               │   ── does NOT dep navier-hyperliquid ──
        └───────────────┬───────────────┘
                        │
            navier-hyperliquid (impl of venue)        navier-sim (impl of venue,
                        │       deps core, venue, book   deps core, venue, book, signal,
                        │                                strategy, risk, oms, record)
                        └──────────────┬────────────────────────┘
                                       ▼
                                   navier-app
                       (composition root — names hyperliquid + sim,
                        injects the concrete venue into engine)
```

The edges that matter and must hold in review (later: `cargo-deny` / an architecture
test):

- **Nothing above `navier-hyperliquid` names it.** `navier-engine` and `navier-sim`
  both depend only on `navier-venue`. Concrete venue selection lives at the
  composition root (`navier-app`). This is what makes the sim a drop-in (see below).
- **Strategies cannot reach the wire.** `navier-strategy` depends on `navier-core`
  and `navier-signal` only — not venue, OMS, or risk. A strategy physically cannot
  emit an order; it emits `QuoteIntent`s and the Allocator/OMS do the rest.
- **`navier-core` is the root and depends on nothing.** The same types flow through
  live, sim, and recorder, which is the structural basis for parity (ADR-0003).
- **No `f64` on the order path.** Floating point is permitted inside signal math only
  and is converted to tick/lot-valid `navier-core` newtypes before any intent leaves a
  strategy.

## The two planes and the boundary

The async/sync boundary is exactly the two SPSC rings. That is the only place a hot
thread is allowed to touch a tokio primitive (an `mpsc`/`Notify` for the wakeup), and
the only place the control plane reaches into engine-owned memory. Everything on one
side is async tokio work; everything on the other is a pinned busy-spin loop. Depth on
why this boundary is drawn here and how to honor it lives in
[./RUNTIME.md](./RUNTIME.md); the architectural facts are:

**Control plane (tokio multi-thread).** All I/O and orchestration, each task
supervised and independently restartable:

- per-connection **WS reader** tasks (`l2Book`, `bbo`, `trades`, `activeAssetCtx`, and
  user channels `orderUpdates`/`userFills`/`userEvents`) that parse with `sonic-rs`
  into borrowed views, normalize to `navier-core`, and push `MarketEvent`s onto the
  ingress ring;
- an **action sender** that drains the egress ring, serializes (msgpack for L1
  actions), EIP-712/phantom-agent signs with the agent wallet, and sends over the WS
  `post` channel (preferred — no HTTP handshake) or REST `/exchange` as fallback;
- a **liveness** task that pushes the `scheduleCancel` dead-man's-switch time forward
  every few seconds and pings the WS (~50s; 60s server idle timeout);
- a **reconnect/resync supervisor** that re-subscribes, re-seeds state from
  `isSnapshot` acks and info queries (`clearinghouseState`, `openOrders`), and
  reconciles OMS state on every (re)connect;
- a **rate-limit governor** tracking IP weight (1200/min) and per-address budget;
- **telemetry/metrics/log** drains and the **recorder** drain.

The control plane never makes a quoting decision.

**Engine / hot path (core-pinned busy-spin `std::thread`).** The decision loop:
`book → signal → strategy → allocator → risk → oms → plan`. Allocation-free and
syscall-free in steady state, timestamped with a TSC read at entry and exit. No
`.await`, no blocking, no async primitive, no lock inside the loop. Runs on a
self-pinned thread — never `spawn_blocking`/`block_in_place`.

**What crosses the rings.** Fixed-capacity, allocated once at startup, POD/Copy or
pre-owned event structs, no per-message heap alloc, `CachePadded` cursors:

- **Ingress ring** (control → engine): normalized `MarketEvent`s — L2 snapshot/diff,
  BBO, trade, funding/asset-ctx, **and our own fill/order-update events looped back**
  from the control plane. The loopback is the mechanism by which the engine learns its
  own fills: the OMS's authoritative reconciliation happens on the control plane and
  corrections re-enter the engine as ingress `MarketEvent`s, so the engine never
  blocks on the venue to know its inventory.
- **Egress ring** (engine → control): `OrderPlan`s — the minimal set of venue
  primitives (place/cancel/batchModify/cancelByCloid) to move resting orders to the
  target book. The engine does **not** serialize or sign; `navier-hyperliquid` does
  that on the control plane after draining the egress ring.

## One quote cycle

A market-data frame lands on the WS. Here is its life, end to end. Steps 2–10 are the
engine spin loop and are allocation-free in steady state.

```
[control plane]
 0. WS reader receives an l2Book diff frame.
 1. sonic-rs parses only the fields we need (borrowed &str / #[serde(borrow)]);
    normalize px/sz strings → navier-core Price/Qty newtypes; build a MarketEvent;
    push onto the ingress ring. (recorder tap also sees the raw+normalized event,
    off-path.)

[engine — pinned busy-spin core, one iteration]
 2. Drain the ingress ring, batched — pull all MarketEvents queued since last spin
    (incl. any looped-back own fills/order-updates).
 3. navier-book: apply each event to in-place L2 reconstruction. No alloc; reuse
    buffers. Update BBO/depth.
 4. navier-signal: recompute the affected features into a FeatureSnapshot —
    microprice, imbalance, multi-level OFI, CVD/trade-flow, VPIN toxicity, funding
    context (rate, next-funding, oracle/mark px), lead-lag. One consistent fair value
    for every strategy this tick.
 5. Update per-instrument inventory/position view from looped-back fills.
 6. navier-strategy: for each enabled strategy, call on_features(&snap, &inv, &mut
    out) → QuoteIntents written into a reused IntentBuf.
        - mm    : quote ladder around the AS/GLFT reservation price
        - carry : target_inventory tilt from funding sign/magnitude; folds expected
                  funding into reservation
        - pred  : directional skew/size (and optionally a budgeted taking intent)
 7. Allocator (navier-strategy): compose N strategies' intents into ONE net target
    book per instrument — sum target_inventory, net opposing intents, merge same-side
    levels, size under shared capital + rate-limit/open-order budget, round to
    tick/lot, enforce ≥$10 notional, Alo maker-only.
 8. navier-risk: run pre-trade checks against the composed target — position/notional/
    leverage limits, drawdown, connectivity state, toxicity/volatility defensive
    widening. Clamp / scale / veto. (May trigger kill switch.)
 9. navier-oms: diff the risk-approved target book against believed resting state
    (by Cloid/Oid) → minimal OrderPlan (batchModify to requote, cancels, places).
10. Push the OrderPlan onto the egress ring. TSC read at exit; record loop latency.

[control plane]
11. Action sender drains the egress ring, serializes (msgpack), EIP-712/phantom-agent
    signs with the agent wallet, sends over WS 'post' (REST /exchange fallback).
    Rate-limit governor accounts the IP weight (batchModify = 1 + floor(n/40)).
12. Venue acks; orderUpdates/userFills arrive on the WS user channels → normalized →
    pushed onto the ingress ring (back to step 2). OMS reconciles believed vs
    authoritative state; discrepancies loop back as corrections.
```

Two properties to hold onto. First, the cycle is a **pure function of its inputs** at
steps 4–9: same `FeatureSnapshot` + inventory + params ⇒ same `OrderPlan`. That is
what makes sim and research reproduce live decisions, and it is enforced structurally
by the no-`f64`-on-the-order-path and injectable-`Clock` rules. Second, the engine
**never waits on the venue** mid-cycle: fills arrive asynchronously as ingress events,
not as a blocking call, so a slow ack or a reconnection storm cannot stall the
decision loop. Worst case the engine quotes on slightly stale inventory for one RTT,
which `navier-risk` connectivity state and the `scheduleCancel` dead-man's switch
bound.

The relevant formulas the loop instantiates (full treatment in
[./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./SIGNALS.md](./SIGNALS.md),
[./FUNDING.md](./strategy/FUNDING_CARRY.md)):

```
microprice (quote-centering anchor):  P_micro = mid + g(imbalance, spread)
reservation (AS):                     r = P_micro − q·γ·σ²·(T−t)
reservation (GLFT, always-on MM):     half-spread δ = c1 + 0.5·σ·c2 ;  skew = σ·c2 per unit q
OFI → price impact (Cont–Kukanov–Stoikov):  ΔP ≈ β·OFI ,  β ≈ 1/(2·depth)
HL funding (hourly, on ORACLE px):    payment = size·oracle_px·F
                                      F = avg_premium + clamp(interest − premium, ±0.0005), cap 4%/hr
```

## Venue abstraction and sim substitution

The whole point of `navier-venue` is that `navier-engine` is written against three
traits and a set of DTOs, never against Hyperliquid. SKETCH (illustrative, not binding
at field level):

```rust
// navier-venue — SKETCH

/// Inbound market + account data, normalized to navier-core vocabulary.
pub trait MarketDataSource {
    /// Drives normalized MarketEvents toward the ingress ring.
    fn poll(&mut self) -> Option<MarketEvent>;   // shape illustrative only
}

/// Outbound order actions. navier-hyperliquid serializes/signs; sim mutates state.
pub trait ExecutionSink {
    fn submit(&mut self, plan: OrderPlan) -> Result<(), VenueError>;
}

/// Authoritative position/margin/open-order state for reconciliation.
pub trait AccountState {
    fn snapshot(&self) -> AccountSnapshot;        // clearinghouseState / openOrders analog
}
```

`navier-hyperliquid` implements these against live WS/REST: `MarketDataSource` parses
HL frames and normalizes; `ExecutionSink` msgpack-encodes, signs (phantom-agent
EIP-712), and posts; `AccountState` queries `clearinghouseState`/`openOrders`. The HL
specifics — funding hourly on oracle, mark vs oracle, Alo, STP expire-maker,
batchModify, nonce window, price rounding — are encoded **once, here**, verified
against the live Python SDK, and never duplicated upstream.

`navier-sim` implements the **same three traits** against recorded or synthetic data
plus a virtual `Clock`:

- `MarketDataSource` replays `navier-record` frames in recorded order, advancing the
  virtual clock to each event's monotonic timestamp.
- `ExecutionSink` does not hit a network: it models matching against the replayed book
  — maker fills when the book trades through a resting level, fees as maker
  rebate/taker, funding accrual on the oracle px, and an injected latency model so the
  fill that re-enters as a looped-back `MarketEvent` is delayed realistically.
- `AccountState` is the sim's own bookkeeping.

Because both implement `navier-venue`, the substitution is total and clean: in a
backtest, **`navier-hyperliquid` is simply not in the binary.** `navier-app`'s replay
runner injects `navier-sim`'s venue into the _same_ `navier-engine` wiring — the same
`book → signal → strategy → allocator → risk → oms` path that runs live. The strategy
code does not know whether its fills came from Tokyo or from a Parquet file. That is
the structural guarantee behind ADR-0003's parity: there is no separate backtest code
path to drift from production. The replay-parity harness (in `navier-sim`) closes the
loop — replay a recorded session and assert that signals and intents match what was
recorded live, as a first-class CI artifact. Recorder, sim, and parity mechanics are
detailed in [./RESEARCH.md](./RESEARCH.md) and [./RECORDING.md](./RESEARCH.md).

## Cross-references

- [./RUNTIME.md](./RUNTIME.md) — hot-path depth: pinning, isolation, wait strategies,
  ring mechanics, clocks, jitter budget, shutdown.
- [./FRAMEWORK.md](./strategy/FRAMEWORK.md) — the `Strategy` trait, `QuoteIntent`, the
  Allocator/Portfolio composition policy.
- [./HYPERLIQUID.md](./venue/HYPERLIQUID.md) — WS/REST surface, signing, nonces,
  rate limits, rounding, scheduleCancel.
- [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./FUNDING.md](./strategy/FUNDING_CARRY.md),
  [./SIGNALS.md](./SIGNALS.md) — the three edge theses and the signal substrate.
- [./RISK.md](./RISK.md) — limits, kill switch, connectivity-state machine, universe
  review cadence.
- [./RESEARCH.md](./RESEARCH.md), [./RECORDING.md](./RESEARCH.md) — recorded format,
  sim, parity harness.
- [../GLOSSARY.md](./GLOSSARY.md) — canonical terminology.

## Open questions

- **Engine thread count.** Single spin loop for the whole universe vs. sharded loops
  (e.g. per AssetId group) each on its own pinned core, each with its own ring pair.
  Sharding multiplies cores burned and complicates cross-instrument netting in the
  Allocator; deferred until we measure single-loop headroom across the full universe
  on the target box.
- **Allocator placement under sharding.** If the engine shards by instrument group,
  whether the Allocator runs per-shard (no cross-shard netting) or whether
  cross-instrument inventory netting (e.g. BTC/ETH correlation) warrants a
  pre-Allocator aggregation stage. Deferred to [./FRAMEWORK.md](./strategy/FRAMEWORK.md).
- **Backpressure policy on ring saturation.** Exact behavior when the ingress ring
  fills during a burst (drop-oldest L2 diffs and force a resnapshot, vs. block the
  producer briefly, vs. coalesce). Capacity sizing is a measured/RUNTIME concern.
- **Multi-agent / sub-account fan-out.** Whether quoting is spread across multiple
  agent wallets / sub-accounts to widen the 100-nonce window and multiply
  rate-limit/open-order budgets, and if so how the OMS and rate-limit governor
  partition state per agent. Touches `navier-oms` and `navier-hyperliquid`.
- **Recorder coupling to the engine clock.** Whether recorded engine-side events carry
  the in-loop TSC reading directly or a control-plane re-stamp; affects how faithfully
  sim can reproduce intra-tick ordering. Resolve in [./RECORDING.md](./RESEARCH.md).
- **TODO-VERIFY (external facts, confirm against live HL Python SDK before
  implementation):** exact wire fields and EIP-712 type structs for
  `updateLeverage`/`createSubAccount`/`approveAgent`; the base maker fee sign (rebate
  vs. fee); per-instrument `szDecimals` and margin-tier tables; whether any L4
  (queue-position) feed is available first-party (assumed not — L2 + own orderUpdates
  only). Sourced from internal research; not independently re-verified in this pass.
