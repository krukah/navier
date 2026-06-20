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

```mermaid
flowchart TB
    HL["HYPERLIQUID — WS / REST<br/>(public internet / AWS; RTT ~tens of ms dominates the wire)"]

    subgraph CP["CONTROL PLANE — tokio multi-thread (makes no quoting decisions)"]
        WS["WS reader tasks<br/>l2Book · bbo · trades · activeAssetCtx<br/>user: orderUpdates · userFills · userEvents<br/>parse (sonic-rs, zero-copy) → normalize → base"]
        ME(["MarketEvent"])
        SEND["action sender<br/>drain egress · msgpack + EIP-712 sign · WS 'post' (REST fallback)"]
        LIVE["liveness<br/>scheduleCancel dead-man's switch + WS ping ~50s"]
        GOV["rate-limit governor<br/>IP weight · per-addr budget"]
        SUP["reconnect / resync supervisor<br/>re-subscribe · re-seed from isSnapshot + info queries<br/>reconcile OMS on every connect"]
        WS --> ME
    end

    ING["INGRESS RING — SPSC (POD, no alloc)<br/>control → engine"]
    EGR["EGRESS RING — SPSC<br/>engine → control"]
    REC["recorder TAP (off-path)<br/>record → disk<br/>drained on a low-priority thread, never in-loop"]

    subgraph ENG["ENGINE / HOT PATH — core-pinned, busy-spin std::thread (alloc-free, syscall-free steady state)"]
        direction LR
        BOOK["book<br/>in-place L2 + BBO"] --> SIG["signal<br/>FeatureSnapshot<br/>(microprice, OFI, CVD,<br/>VPIN, funding, lead-lag)"]
        SIG --> STR["strategy<br/>QuoteIntents per strategy<br/>(pure fns)"]
        STR --> ALLOC["Allocator<br/>net target book<br/>per instrument"]
        ALLOC --> RISK["risk<br/>clamp / scale / veto<br/>kill switch"]
        RISK --> OMS["oms<br/>diff target vs resting<br/>→ minimal OrderPlan<br/>(place/cancel/batchModify)"]
    end

    HL -->|inbound feeds| WS
    SEND -->|outbound actions| HL
    LIVE -.ping / scheduleCancel.-> HL
    SUP -.reconnect / resync.-> HL
    GOV -.governs.-> SEND
    ME -->|control → engine| ING --> BOOK
    OMS --> EGR -->|engine → control| SEND
    ENG -.off-path tap.-> REC
```

> **Sim substitution.** `sim` provides an in-memory `venue` impl + virtual
> `Clock`, fed by `record` data, and runs the SAME
> `book → signal → strategy → allocator → risk → oms` code paths. `hyperliquid`
> is simply not present.

Read the engine row left-to-right: that is the steady-state quote cycle. Read the
control plane as a set of independently supervised, restartable tokio tasks that feed
and drain the engine but make **no quoting decisions**. The recorder is a tap, not an
inline stage. The sim is a swap at the `venue` seam, not a parallel code path.

## Crate map

One Cargo workspace, edition 2024, one crate per node, dir == crate
name. The DAG is acyclic with `base` at the root. `app` is the
only crate that may name `hyperliquid`; everything above the venue layer
programs against `venue` traits so the engine and sim stay venue-agnostic.

| Crate                  | Responsibility                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Depends on                                             |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| **base**        | Domain vocabulary, pure types, zero I/O. `Price`/`Qty`/`Notional` fixed-point newtypes (tick/lot/MAX_DECIMALS=6 rounding, $10 min-notional enforced at the type level), `Side`, `AssetId`/`Instrument` with szDecimals/tick/lot/leverage/margin metadata, `Cloid`/`Oid`, monotonic + wall timestamps, the injectable `Clock` trait, error types.                                                                                                                              | —                                                      |
| **book**        | Order-book reconstruction from L2 snapshots/diffs + BBO; depth, microprice, imbalance, top-of-book accessors. In-place, allocation-free updates for the hot loop.                                                                                                                                                                                                                                                                                                             | base                                                   |
| **venue**       | Venue-abstraction traits: `MarketDataSource`, `ExecutionSink`, `AccountState`, and the normalized event/command DTOs they exchange (all in core vocabulary). Pure traits + types.                                                                                                                                                                                                                                                                                             | base                                                   |
| **hyperliquid** | The HL implementation of `venue`: WS feeds + user channels, REST info/exchange, WS `post` action send, msgpack hashing + phantom-agent EIP-712 signing with agent wallets, nonce management, scheduleCancel, asset-index/price-rounding rules, normalization to core types. Encodes hourly funding on oracle price, mark vs oracle, Alo, STP, batchModify, rate-limit weights.                                                                                         | base, venue, book                                      |
| **signal**      | Composable feature computation over book/trade/funding streams: microprice, multi-level OFI, trade-flow/CVD, VPIN-style toxicity, funding/carry context, cross-venue lead-lag. Produces the read-only `FeatureSnapshot`. Definitions are the live/sim/research parity contract.                                                                                                                                                                                               | base, book                                             |
| **strategy**    | The `Strategy` trait, the Portfolio/Allocator composition machinery, and the three families: `mm` (AS/GLFT spread+inventory), `carry` (funding), `prediction` (OFI/flow/lead-lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)` emitting `QuoteIntent`s — never orders, never touching venue/OMS/risk or each other.                                                                                                                          | base, signal                                           |
| **risk**        | Pre-trade checks on the composed target book: position/inventory limits, notional/leverage caps, drawdown + kill switches, connectivity-loss state machine, rate-limit/open-order-cap awareness. Clamp / scale / veto; triggers emergency shutdown.                                                                                                                                                                                                                           | base, signal                                           |
| **oms**         | Order lifecycle state machine + reconciliation. Tracks believed resting orders by `Cloid`/`Oid`, diffs the risk-approved target book into a minimal `OrderPlan` (place/cancel/batchModify/cancelByCloid), enforces throttling + nonce budget, reconciles believed vs venue state from orderUpdates/userFills and on reconnect. Emits plans, not wire actions.                                                                                                                 | base, venue                                            |
| **engine**      | The hybrid runtime. Spawns and pins the busy-spin engine thread(s), owns the spin-loop wiring (book→signal→strategy→allocator→risk→oms→plan), constructs and owns the ingress/egress SPSC rings, wires the tokio control plane (venue tasks, liveness/scheduleCancel, reconnect/resync supervisor, rate-limit governor, telemetry), owns the engine `Clock`, backpressure policy, graceful/emergency shutdown. **Programs against `venue`, not `hyperliquid`.** | base, venue, book, signal, strategy, risk, oms         |
| **vitals**      | Observability foundation (CONVENTIONS §5, [OBSERVABILITY](./OBSERVABILITY.md)). One-call `init` for the `tracing` subscriber + Prometheus scrape endpoint; the typed metric-name catalog (single source of truth, over the `metrics` facade); and the hot-path-safe telemetry drain — the engine pushes a fixed-size `IterSample` onto an SPSC ring, a low-priority `Drain` folds them into HDR histograms (true p50/p99/p999) off-core. A foundational infra crate (like `base`); the `otlp` feature reserves the AWS seam.                       | base                                                   |
| **record**      | Market-data + own-order-event recorder and the versioned, self-describing on-disk format. Captures L2 snapshots+diffs, BBO, trades, funding/asset-ctx, our order/fill events, with monotonic + wall + venue timestamps. The format is the research contract. Records off the control plane / dedicated low-priority drain — never in the spin loop.                                                                                                                           | base, venue                                            |
| **sim**         | Event-driven simulator. Replays recorded (or synthetic) data through the SAME signal/strategy/risk/oms code paths used live, via an in-memory `venue` impl and a virtual `Clock`. Models fills, fees (maker rebate/taker), funding accrual, latency. Hosts the replay-parity test harness.                                                                                                                                                                             | base, venue, book, signal, strategy, risk, oms, record |
| **research**    | Offline research/calibration (ADR-0003), binary `navier-research`: reads the journal via `record` + the signal-output CSV, fits the SIGNALS §10 priors (VPIN bucket, OFI β, microprice drift), transcodes the Parquet lake, refits VPIN from Reservoir S3. Carries the heavy offline deps (`polars`, `duckdb`); a DAG leaf `app` does not depend on, so the live binary never compiles them. Never on the latency path.                                                  | base, record                                           |
| **app**         | Binaries + composition root: live trader (injects `hyperliquid` into `engine`), recorder, replay/backtest runner (drives `sim`). Owns config loading/validation (universe from HL meta, per-instrument params, core pinning/isolation, agent-wallet/credentials), CLI, process lifecycle. **The only crate that depends on `hyperliquid`.**                                                                                                       | all                                                    |

### Dependency DAG

```mermaid
flowchart TD
    base["base<br/>(root: Clock, newtypes, AssetId — used by all)"]
    book["book"]
    venue["venue"]
    signal["signal"]
    record["record"]
    strategy["strategy"]
    risk["risk"]
    oms["oms"]
    engine["engine<br/>(programs against venue —<br/>does NOT depend on hyperliquid)"]
    vitals["vitals<br/>(observability foundation;<br/>infra, like base)"]
    hl["hyperliquid<br/>(impl of venue)"]
    sim["sim<br/>(impl of venue)"]
    research["research<br/>(offline; polars + duckdb —<br/>app does NOT depend on it)"]
    app["app<br/>(composition root —<br/>names hyperliquid + sim)"]

    book --> base
    venue --> base
    vitals --> base
    signal --> base & book
    record --> base & venue
    strategy --> base & signal
    risk --> base & signal
    oms --> base & venue
    engine --> book & venue & signal & strategy & risk & oms & vitals
    hl --> book & venue & vitals
    sim --> book & venue & signal & strategy & risk & oms & record
    research --> base & record
    app --> engine & hl & sim & vitals
```

Edges point from each crate to what it depends on. `app` depends on every
crate; the edges shown (`engine`, `hyperliquid`, `sim`) are the ones it wires directly,
which transitively pull the rest.

The edges that matter and must hold in review (later: `cargo-deny` / an architecture
test):

- **Nothing above `hyperliquid` names it.** `engine` and `sim`
  both depend only on `venue`. Concrete venue selection lives at the
  composition root (`app`). This is what makes the sim a drop-in (see below).
- **Strategies cannot reach the wire.** `strategy` depends on `base`
  and `signal` only — not venue, OMS, or risk. A strategy physically cannot
  emit an order; it emits `QuoteIntent`s and the Allocator/OMS do the rest.
- **`base` is the root and depends on nothing.** The same types flow through
  live, sim, and recorder, which is the structural basis for parity (ADR-0003).
- **No `f64` on the order path.** Floating point is permitted inside signal math only
  and is converted to tick/lot-valid `base` newtypes before any intent leaves a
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
  into borrowed views, normalize to `base`, and push `MarketEvent`s onto the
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
  target book. The engine does **not** serialize or sign; `hyperliquid` does
  that on the control plane after draining the egress ring.

## One quote cycle

A market-data frame lands on the WS. Here is its life, end to end. Steps 2–10 are the
engine spin loop and are allocation-free in steady state.

```
[control plane]
 0. WS reader receives an l2Book diff frame.
 1. sonic-rs parses only the fields we need (borrowed &str / #[serde(borrow)]);
    normalize px/sz strings → base Price/Qty newtypes; build a MarketEvent;
    push onto the ingress ring. (recorder tap also sees the raw+normalized event,
    off-path.)

[engine — pinned busy-spin base, one iteration]
 2. Drain the ingress ring, batched — pull all MarketEvents queued since last spin
    (incl. any looped-back own fills/order-updates).
 3. book: apply each event to in-place L2 reconstruction. No alloc; reuse
    buffers. Update BBO/depth.
 4. signal: recompute the affected features into a FeatureSnapshot —
    microprice, imbalance, multi-level OFI, CVD/trade-flow, VPIN toxicity, funding
    context (rate, next-funding, oracle/mark px), lead-lag. One consistent fair value
    for every strategy this tick.
 5. Update per-instrument inventory/position view from looped-back fills.
 6. strategy: for each enabled strategy, call on_features(&snap, &inv, &mut
    out) → QuoteIntents written into a reused IntentBuf.
        - mm    : quote ladder around the AS/GLFT reservation price
        - carry : target_inventory tilt from funding sign/magnitude; folds expected
                  funding into reservation
        - pred  : directional skew/size (and optionally a budgeted taking intent)
 7. Allocator (strategy): compose N strategies' intents into ONE net target
    book per instrument — sum target_inventory, net opposing intents, merge same-side
    levels, size under shared capital + rate-limit/open-order budget, round to
    tick/lot, enforce ≥$10 notional, Alo maker-only.
 8. risk: run pre-trade checks against the composed target — position/notional/
    leverage limits, drawdown, connectivity state, toxicity/volatility defensive
    widening. Clamp / scale / veto. (May trigger kill switch.)
 9. oms: diff the risk-approved target book against believed resting state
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
which `risk` connectivity state and the `scheduleCancel` dead-man's switch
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

The whole point of `venue` is that `engine` is written against three
traits and a set of DTOs, never against Hyperliquid. SKETCH (illustrative, not binding
at field level):

```rust
// venue — SKETCH

/// Inbound market + account data, normalized to base vocabulary.
pub trait MarketDataSource {
    /// Drives normalized MarketEvents toward the ingress ring.
    fn poll(&mut self) -> Option<MarketEvent>;   // shape illustrative only
}

/// Outbound order actions. hyperliquid serializes/signs; sim mutates state.
pub trait ExecutionSink {
    fn submit(&mut self, plan: OrderPlan) -> Result<(), VenueError>;
}

/// Authoritative position/margin/open-order state for reconciliation.
pub trait AccountState {
    fn snapshot(&self) -> AccountSnapshot;        // clearinghouseState / openOrders analog
}
```

`hyperliquid` implements these against live WS/REST: `MarketDataSource` parses
HL frames and normalizes; `ExecutionSink` msgpack-encodes, signs (phantom-agent
EIP-712), and posts; `AccountState` queries `clearinghouseState`/`openOrders`. The HL
specifics — funding hourly on oracle, mark vs oracle, Alo, STP expire-maker,
batchModify, nonce window, price rounding — are encoded **once, here**, verified
against the live Python SDK, and never duplicated upstream.

`sim` implements the **same three traits** against recorded or synthetic data
plus a virtual `Clock`:

- `MarketDataSource` replays `record` frames in recorded order, advancing the
  virtual clock to each event's monotonic timestamp.
- `ExecutionSink` does not hit a network: it models matching against the replayed book
  — maker fills when the book trades through a resting level, fees as maker
  rebate/taker, funding accrual on the oracle px, and an injected latency model so the
  fill that re-enters as a looped-back `MarketEvent` is delayed realistically.
- `AccountState` is the sim's own bookkeeping.

Because both implement `venue`, the substitution is total and clean: in a
backtest, **`hyperliquid` is simply not in the binary.** `app`'s replay
runner injects `sim`'s venue into the _same_ `engine` wiring — the same
`book → signal → strategy → allocator → risk → oms` path that runs live. The strategy
code does not know whether its fills came from Tokyo or from a Parquet file. That is
the structural guarantee behind ADR-0003's parity: there is no separate backtest code
path to drift from production. The replay-parity harness (in `sim`) closes the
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
  (e.g. per AssetId group) each on its own pinned base, each with its own ring pair.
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
  partition state per agent. Touches `oms` and `hyperliquid`.
- **Recorder coupling to the engine clock.** Whether recorded engine-side events carry
  the in-loop TSC reading directly or a control-plane re-stamp; affects how faithfully
  sim can reproduce intra-tick ordering. Resolve in [./RECORDING.md](./RESEARCH.md).
- **TODO-VERIFY (external facts, confirm against live HL Python SDK before
  implementation):** exact wire fields and EIP-712 type structs for
  `updateLeverage`/`createSubAccount`/`approveAgent`; the base maker fee sign (rebate
  vs. fee); per-instrument `szDecimals` and margin-tier tables; whether any L4
  (queue-position) feed is available first-party (assumed not — L2 + own orderUpdates
  only). Sourced from internal research; not independently re-verified in this pass.
