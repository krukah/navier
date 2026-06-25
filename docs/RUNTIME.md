# Runtime & Concurrency Model

> Canon: see [ADR-0001](./DECISIONS.md#adr-0001) (hybrid runtime). Terminology is defined once in [../GLOSSARY.md](./GLOSSARY.md) and used verbatim here. This document is a **spec**, not implementation; every Rust block is a **SKETCH** (illustrative shape, not compiled, not binding at field level — per [ADR-0004](./DECISIONS.md#adr-0004)).

## 0. Latency reality (the frame for everything below)

Hyperliquid is reached over WebSocket/REST across the public internet (and, later, from AWS `ap-northeast-1` near the HL validators). **Round-trip time to the matching engine dominates the wire** — tens of milliseconds, and we do not own that number. The win available to navier is therefore not nanosecond tick-to-trade; it is **determinism, low jitter, reliability, and headroom**: never be the bottleneck inside our own box, never stall through a volatility burst, reconnect flawlessly, keep tail latency tight and _flat_.

Concretely, this means the runtime is optimized so that the variance of our internal decision latency is small and bounded relative to the venue RTT, not so that its mean is microscopic. A p999 of 200 µs inside the box is invisible against a ~20 ms RTT — but a 50 ms GC-like stall, a lock convoy during a quote storm, or a botched reconnect is _catastrophic_, because it lands exactly when adverse selection is highest. The entire design is biased toward eliminating those tail events.

## 1. Plane separation

Two planes, communicating only through two lock-free SPSC rings. This split is the load-bearing decision of the whole system.

```mermaid
flowchart TB
    subgraph CP["CONTROL PLANE — tokio multi-thread (makes no quoting decisions)"]
        cp1["WS readers · REST info/exchange · action sender · liveness / scheduleCancel"]
        cp2["reconnect/resync supervisor · rate-limit governor · telemetry / recorder drains"]
    end

    ing["INGRESS RING<br/>SPSC · fixed cap · alloc-free"]
    egr["EGRESS RING<br/>SPSC · fixed cap · alloc-free"]

    subgraph ENG["ENGINE / HOT PATH — core-pinned, busy-spin std::thread"]
        eng1["book → signal → strategy → allocator → risk → oms<br/>alloc-free & syscall-free steady state · TSC clock · no .await, no lock"]
    end

    cp1 -->|"MarketEvent — normalized,<br/>incl. looped-back own fills/order-updates"| ing
    ing -->|"drain (batched)"| eng1
    eng1 -->|OrderPlan| egr
    egr -->|publish| cp2
```

- **Control plane** = the tokio multi-thread runtime. Owns _all_ I/O and orchestration: WS/REST connections, subscriptions, account-state sync, signing and sending actions, the `scheduleCancel` heartbeat, reconnect/resync, rate-limit governance, telemetry, recording. **It makes no quoting decisions.**
- **Engine / hot path** = one (later N) core-pinned, busy-spinning `std::thread` worker(s) running the decision loop `book → signal → strategy → allocator → risk → oms → plan`. Allocation-free and syscall-free in steady state. **It touches no socket, no async primitive, no lock.**
- **The only legal async↔sync boundary is the ingress/egress rings.** A tokio primitive (`mpsc`/`Notify`) may be touched _only_ at the edge, for wakeups — never inside the spin loop.

Why this split and not "just async everywhere": tokio's work-stealing scheduler is excellent for throughput and reliability but injects wakeup jitter and can park a task behind unrelated work. A busy-spinning pinned core gives flat, predictable wakeup latency with zero scheduler interference. Conversely, hand-rolling the I/O/reconnect/supervision layer in a spin loop would be a reliability disaster. We use each tool where it is strongest. See [./HYPERLIQUID.md](./venue/HYPERLIQUID.md) for the venue-specific I/O the control plane drives.

## 2. Threads and what is pinned

| Thread / pool               | Plane   | Count                              | Pinned?                                                | Wait strategy                       |
| --------------------------- | ------- | ---------------------------------- | ------------------------------------------------------ | ----------------------------------- |
| Engine worker(s)            | Engine  | 1 (≥1 later, sharded by `AssetId`) | **Yes** — isolated physical core, HT sibling left idle | **Busy-spin** w/ `spin_loop()` hint |
| tokio worker pool           | Control | `n` (≤ remaining cores)            | No (or pinned to a non-isolated set)                   | Park (epoll)                        |
| WS reader task(s)           | Control | per connection                     | No                                                     | Park                                |
| Action sender task          | Control | 1                                  | No                                                     | Park (wakes on egress notify)       |
| Liveness / `scheduleCancel` | Control | 1                                  | No                                                     | Park (timer)                        |
| Reconnect/resync supervisor | Control | 1                                  | No                                                     | Park                                |
| Rate-limit governor         | Control | 1                                  | No                                                     | Park                                |
| Recorder / telemetry drain  | Control | 1+ (low priority)                  | No                                                     | Park                                |

**Pinning is necessary but not sufficient.** App-level `core_affinity` (`get_core_ids()` + `set_for_current()` as the first act inside the engine closure) keeps _our_ threads on the core but does not stop the kernel from injecting timer/RCU/IRQ work. On the production box we additionally boot with:

```
isolcpus=<engine cores>      # remove from the scheduler's general pool
nohz_full=<engine cores>     # stop the periodic scheduler tick on those cores
rcu_nocbs=<engine cores>     # offload RCU callbacks elsewhere
```

…and steer NIC/device IRQs _away_ from the engine cores, leave each engine core's hyperthread sibling idle (SMT contention is jitter), and set `SCHED_FIFO` on the engine thread (`thread-priority`). Use `hwloc`/`hwlocality` **at startup only** to discover NUMA/L3/HT topology so we pin to a physically isolated core on the NIC's NUMA node — it is discovery tooling, never a hot-path dependency.

**Dev fallback.** On a consumer laptop none of the kernel tuning exists. Behind a config/feature flag the same binary runs unpinned with a `Sleep`/park wait strategy, so it is _runnable_ anywhere; the jitter budget (§9) is simply not a gate in that mode. One binary, two profiles — this is a [app](./ARCHITECTURE.md) config concern, not a separate build.

> SKETCH — engine bootstrap shape (illustrative, not binding):
>
> ```rust
> // in engine
> pub struct EnginePin { pub core: Option<CoreId>, pub rt_priority: bool, pub wait: WaitStrategy }
> pub enum WaitStrategy { BusySpinWithHint, Sleep }   // BusySpinWithHint in prod; Sleep on dev laptop
>
> fn spawn_engine(pin: EnginePin, /* rings, clock, wiring */) -> std::thread::JoinHandle<()> {
>     std::thread::Builder::new().name("engine".into()).spawn(move || {
>         if let Some(c) = pin.core { core_affinity::set_for_current(c); }
>         if pin.rt_priority { /* thread-priority: SCHED_FIFO */ }
>         engine_spin_loop(/* ... */);   // never returns until shutdown
>     }).expect("engine thread")
> }
> ```

## 3. The hot path, stage by stage

One engine iteration. Steps 1–9 are allocation-free and syscall-free in steady state, and bracketed by a TSC read at entry and exit (§5, §10). Crate ownership in brackets.

1. **Drain ingress (batched).** Pop a batch of normalized `MarketEvent`s from the ingress ring: L2 snapshot/diff, BBO, trade, funding/asset-ctx, and our _own_ looped-back fills/order-updates. Batched draining amortizes the ring's synchronization and is where the disruptor-style design earns its keep (§4). [engine]
2. **Apply to the book.** In-place, allocation-free L2 reconstruction from snapshots/diffs; update BBO, depth ladders. Reuse buffers; never grow. [[book](./ARCHITECTURE.md)]
3. **Recompute affected signals → `Snapshot`.** Microprice (the quote-centering anchor), order-book imbalance, multi-level OFI accumulators, signed trade-flow/CVD, VPIN-style toxicity gauge, funding/carry context (HL hourly rate on the **oracle** price, next-funding time, oracle vs mark), cross-venue lead-lag. Only the features touched by this batch's events are recomputed. Definitions are the live/sim/research **parity contract** ([ADR-0003](./DECISIONS.md#adr-0003)); see [./SIGNALS.md](./SIGNALS.md). [[signal](./ARCHITECTURE.md)]
4. **Update inventory/position view** from looped-back fills (own `userFills`/`orderUpdates` arrive as `MarketEvent`s). [engine]
5. **Run enabled strategies → per-strategy `QuoteIntent`s.** Each `Strategy` is a pure function of `(Snapshot, InventoryView, Params)`, writing into a reused `IntentBuf` (no per-tick alloc). MM emits a ladder around the AS/GLFT reservation price; CARRY tilts target inventory and folds expected funding into its reservation; PREDICTION skews/sizes from OFI/CVD/lead-lag. Strategies cannot reach the venue/OMS/risk or each other. [[strategy](./ARCHITECTURE.md)] — see [./FRAMEWORK.md](./strategy/FRAMEWORK.md), [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md).
6. **Compose intents → net target book per instrument** via the Allocator/Portfolio: sum `target_inventory`, net opposing intents (consistent with HL STP "expire maker"), merge/dedupe same-side levels, size under shared capital and rate-limit/open-order budget, resolve conflicts by an explicit priority policy. One shared set of resting quotes per instrument regardless of contributor count. [strategy] — see [./FRAMEWORK.md](./strategy/FRAMEWORK.md#allocator).
7. **Pre-trade risk on the composed target.** Position/notional/leverage caps, drawdown and kill-switch state, connectivity-state widening, rate-limit/open-order awareness. Clamp / scale / veto; can trigger emergency shutdown (§8). [[risk](./ARCHITECTURE.md)] — see [./RISK.md](./RISK.md).
8. **Diff against OMS believed state → minimal `OrderPlan`.** Diff the risk-approved target book against the OMS's believed resting orders (keyed by `Cloid`/`Oid`) to emit the smallest set of `batchModify`/cancel/place primitives. Maker-only `Alo`, correct tick/lot rounding, ≥ $10 min-notional, ≤ MAX_DECIMALS=6 price rounding — all enforced by [base](./ARCHITECTURE.md) newtypes. [[oms](./ARCHITECTURE.md)] — see [./OMS.md](./OMS.md).
9. **Publish `OrderPlan` to the egress ring.** The control plane's action sender drains it, serializes (msgpack for L1 actions), EIP-712/phantom-agent signs with the agent wallet, and sends over the WS `post` channel (REST `/exchange` fallback). Serialization and signing are _not_ the engine's job. [engine → control plane]

> SKETCH — the loop skeleton (illustrative; real version is buffer-reuse-heavy):
>
> ```rust
> fn engine_spin_loop(mut ctx: EngineCtx) -> ! {
>     let mut batch = IntentBuf::with_capacity(MAX_INTENTS);   // reused, never reallocated
>     loop {
>         let t0 = ctx.clock.now_tsc();                        // TSC read, no syscall
>         let n = ctx.ingress.drain_into(&mut ctx.events);     // batched SPSC pop
>         if n == 0 { core::hint::spin_loop(); continue; }     // BusySpinWithHint
>         ctx.book.apply(&ctx.events);                         // (2) in-place
>         let snap = ctx.signal.recompute(&ctx.book, &ctx.events); // (3) borrows engine buffers
>         ctx.inventory.apply_fills(&ctx.events);              // (4)
>         batch.clear();
>         for s in ctx.strategies.enabled_mut() {              // (5) pure fns
>             s.on_features(&snap, &ctx.inventory.view(s.id()), &mut batch);
>         }
>         let target = ctx.allocator.compose(&batch, &ctx.inventory); // (6)
>         let approved = ctx.risk.check(target, &snap);        // (7) clamp/scale/veto
>         if let Some(plan) = ctx.oms.diff(&approved) {        // (8) minimal plan
>             ctx.egress.publish(plan);                        // (9) wakes sender at edge
>         }
>         ctx.metrics.record_iter(ctx.clock.now_tsc() - t0);   // (10) SPSC to telemetry
>     }
> }
> ```
>
> Floating-point lives only inside signal math (step 3) and strategy reasoning (step 5); every price/qty crosses into a tick/lot-valid `base` newtype before it leaves a strategy as an intent. The order path never sees `f64`.

## 4. Queues: lock-free SPSC at exactly two edges

Two rings, allocated **once at startup**, fixed capacity, holding POD/`Copy` or pre-owned event structs (no per-message heap alloc). Both are **SPSC** — single producer, single consumer — because each edge has exactly one engine endpoint:

- **Ingress ring**: control-plane producers → engine consumer. Carries normalized `MarketEvent`s (incl. looped-back own fills/order-updates). Multiple control-plane _tasks_ produce, but they funnel through a single producer handle/fan-in stage so the ring stays SPSC at the hot boundary; control-plane-internal fan-in uses `crossbeam-channel` or `tokio::sync::mpsc` _before_ the ring, never the ring itself.
- **Egress ring**: engine producer → control-plane consumer. Carries `OrderPlan`s.

**Crate choice.** Use the `disruptor` crate (v4.x) for the hot rings: it gives the lowest hand-off latency, a built-in batch-publish path, integrated core-pinning (`.pin_at_core`), and the busy-spin wait strategies we want (`BusySpinWithSpinLoopHint`). Reported figures: single-event ~32 ns vs crossbeam-channel ~65 ns; batch-of-10 ~9 ns vs ~68 ns — the batched number is the relevant one because we drain in batches (step 1). It explicitly _trades CPU for latency_ (it busy-spins a core), which is exactly the trade we are making on the engine core anyway. `rtrb` (wait-free SPSC, capacity allocated once, realtime-safe) is an acceptable minimal-dependency fallback for a single clean stage if we ever want to drop the disruptor dependency; `ringbuf` if we need non-`Copy` item types. **TODO-VERIFY**: run a microbenchmark of `disruptor` vs `rtrb` on the actual target box with our real `MarketEvent`/`OrderPlan` sizes and core layout before locking it in — published cross-crate benchmarks are usage-dependent and not directly comparable.

**Why lock-free, not a mutex'd queue.** A mutex on the hot edge admits priority inversion and lock convoys: under a quote storm the control plane and engine would contend for the same lock precisely when both are busiest, and a control-plane thread descheduled while holding the lock would stall the engine for a scheduling quantum. That is the exact tail-latency blowout we exist to prevent. A lock-free SPSC ring has no shared lock — producer and consumer touch disjoint cursors — so neither can block the other; the worst case is "ring full" / "ring empty", handled by the backpressure policy (§7), not by waiting on a lock.

**Channels elsewhere.** Within the control plane: `crossbeam-channel` for sync MPSC fan-in, `tokio::sync::mpsc`/`Notify` for async wakeups, `flume` where a single channel must be both `.await`ed and received synchronously. None of these belong on the hot rings.

> SKETCH — ring edge types (illustrative):
>
> ```rust
> // engine owns construction; producers/consumers are split handles.
> pub struct IngressRing;  // SPSC<MarketEvent>; engine holds the Consumer
> pub struct EgressRing;   // SPSC<OrderPlan>;   engine holds the Producer
>
> pub trait IngressConsumer { fn drain_into(&mut self, out: &mut Vec<MarketEvent>) -> usize; }
> pub trait EgressProducer  { fn publish(&mut self, plan: OrderPlan) -> Result<(), Backpressure>; }
> ```

## 5. Time and clocks

Two clocks, sharply separated by purpose.

1. **Monotonic engine clock** — TSC-backed, read in the hot loop with **no syscall**. We read the raw TSC (`rdtsc`) via `quanta` (cross-platform, calibrated, mockable `Clock`) by default; `minstant` is the Linux-x86-only faster alternative (~10 ns/call vs quanta ~31 ns) if profiling justifies it. **Preconditions, both mandatory**: invariant/constant TSC (every modern CPU) _and_ core-pinned engine threads — `rdtsc` is per-core, so deltas are only meaningful on a pinned thread. Both libraries fall back to `CLOCK_MONOTONIC`/std if the TSC is unstable; on the dev laptop that fallback is fine.
2. **Wall clock** (unix ms) — touched **only at the edges**, never in the loop: nonces (strictly-increasing ms, bump on collision, respect the 100-nonce window per agent — see [./HYPERLIQUID.md](./venue/HYPERLIQUID.md#nonces)), `expiresAfter`, `scheduleCancel` times, and recorded timestamps.

**Every recorded event carries three timestamps**: the monotonic engine TSC instant, the wall-clock ms, and the venue-supplied time. This is what lets [sim](./ARCHITECTURE.md) reconstruct ordering deterministically and lets the parity harness assert live≡sim≡research ([ADR-0003](./DECISIONS.md#adr-0003)). The `Clock` is an **injectable trait**: prod uses the TSC clock, sim drives a virtual clock, tests mock it — so the same engine code reproduces live behavior bit-for-bit off recorded data.

> Injectable clock (`base`):
>
> ```rust
> // base — the monotonic hot-path source and the edge-only wall source are separate traits.
> pub trait Clock {
>     fn now(&self) -> MonoInstant;     // monotonic, hot-loop safe, no syscall (TSC-backed)
> }
> pub trait WallClock {
>     fn now_unix_ms(&self) -> WallMs;  // edge-only: nonces, expiresAfter, recording
> }
> // prod: MonoClock (quanta/minstant)   sim: VirtualClock   tests: ManualClock
> ```

## 6. Allocation & false-sharing discipline

**Zero heap allocation in the steady-state hot loop.** Concretely:

- Ring capacities allocated once at construction (the ring crates already do this).
- All engine buffers — event batch, book ladders, signal accumulators, `IntentBuf`, OMS diff scratch — pre-sized at startup and **reused**, never grown in-loop.
- `smallvec` for small bounded inline collections (e.g. the per-instrument intent set) so they stay on the stack until they exceed the inline bound (which, sized correctly, they never do in steady state).
- `bumpalo` arena for per-tick transients that are **bulk-reset** each iteration — allocate freely within a tick, reset the arena pointer once at the top of the loop, never pay per-object free.
- No global-allocator hit in-loop. The control plane may use jemalloc/mimalloc and allocates freely; the engine must not.

**False sharing.** Every cross-thread atomic/cursor is wrapped in `crossbeam_utils::CachePadded` (the standalone `cache-padded` crate is deprecated). Padding is 128 B on x86-64/aarch64 (covers adjacent-line prefetch). Lay out ring/handshake structs so **producer-written and consumer-written fields live on separate cache lines** — otherwise one side's write invalidates the other's line and we pay a coherence miss on every hand-off, silently inflating the p99.

## 7. Busy-spin vs park, and backpressure

**Busy-spin the decision core; park everything else.** The engine uses `BusySpinWithSpinLoopHint` (disruptor) / `core::hint::spin_loop()`: it spins on the ingress ring and only emits the architectural pause hint, which cuts power draw and SMT contention while keeping wakeup latency flat. It never parks in prod. The control plane parks on epoll/timers as normal — those threads should _not_ spin. `Sleep`/park on the engine is dev-only (§2).

**Backpressure is a policy, not an afterthought**, because the two rings can fill and each direction has a different correct response:

- **Egress full** (engine producing `OrderPlan`s faster than the control plane can sign+send — e.g. the WS post channel is slow or rate-limited). The engine must **not** block-spin waiting for room, and must **not** silently drop a plan. Policy: the OMS coalesces — because an `OrderPlan` is a _diff toward a desired target book_, a newer plan supersedes an older unsent one for the same instrument. The control plane's send queue therefore holds at most one in-flight plan per instrument; a fuller egress signals the engine (via a `CachePadded` flag the control plane sets) to **widen/slow quoting** rather than pile up actions it cannot send. This dovetails with the rate-limit governor (IP weight 1200/min; `batchModify` weight `1 + floor(n/40)`) — see [./OMS.md](./OMS.md) and [./HYPERLIQUID.md](./venue/HYPERLIQUID.md#rate-limits).
- **Ingress full** (market-data bursts faster than the engine drains — should be rare given batched draining, but a reconnect snapshot flood can do it). The control plane must not block its reader tasks indefinitely. Policy: for _coalescible_ data (L2/BBO/asset-ctx), the latest snapshot supersedes stale diffs, so the reader may collapse pending updates; for _non-coalescible_ data (trades, our own fills/order-updates — which the OMS needs for correctness), the ring is sized for worst-case burst and a true overflow is a **hard fault** that trips the connectivity/kill-switch state (§8) rather than dropping a fill silently.

The unifying rule: **bounded queues + explicit overflow policy**, never an unbounded queue (which converts a latency problem into an out-of-memory crash) and never a silent drop of correctness-bearing events.

> SKETCH — backpressure surface (illustrative):
>
> ```rust
> pub enum Backpressure { EgressFull, IngressFull }
> // egress flag the control plane raises and the engine reads each iter:
> pub struct QuotePressure(CachePadded<AtomicU8>);  // 0=normal 1=widen 2=halt
> ```

## 8. Shutdown

**Graceful.** Stop strategy intent generation → OMS cancels all resting orders (batched cancel / `cancelByCloid`) → confirm cancels via `orderUpdates` → flush telemetry and the recorder → drain rings → stop the engine spin loop → stop the tokio runtime. Ordered so we never leave the venue with orders we've stopped reasoning about.

> **Implemented (live `trade`, 2026-06).** Graceful shutdown is wired to `SIGINT`: a `tokio::select!` on `ctrl_c()` queries `openOrders` and cancels every resting order by `(asset, oid)` over REST `/exchange`, then exits. The same clear runs on **startup**, so a prior crash/kill leaves no orphans on the book. After the sender stops, no new orders ship, so the cancel is final. The `scheduleCancel` dead-man's switch (the emergency backstop below) is **volume-gated** by HL ($1M traded) and config-disabled on a fresh account, so startup/shutdown cancel is the orphan defense until the account qualifies.

**Emergency (kill switch).** Triggered by a risk breach, connectivity loss, or the operator. Immediately stop quoting, fire `scheduleCancel` and/or a blanket cancel, and rely on the **already-armed `scheduleCancel` dead-man's switch** so that even if the process dies uncleanly, all orders auto-cancel at the venue within seconds. The kill switch and connectivity-state machine live in [risk](./ARCHITECTURE.md); see [./RISK.md](./RISK.md).

**Connectivity loss is explicit, not implicit.** On WS disconnect the engine widens/halts quoting (driven by `risk` connectivity state set via the §7 pressure flag); the reconnect/resync supervisor re-subscribes, re-seeds state from `isSnapshot` acks and info queries (`clearinghouseState`, `openOrders`), reconciles OMS believed-vs-venue state, and only _then_ allows quoting to resume. Throughout, the `scheduleCancel` dead-man's switch bounds worst-case exposure regardless of process health. The defense layers — pre-trade checks, position/drawdown limits, connectivity widening, kill switch, venue-side `scheduleCancel` — are deliberately stacked so exposure is bounded even on uncleaned process death.

> SKETCH — shutdown surface (illustrative):
>
> ```rust
> pub enum Shutdown { Graceful, Emergency { reason: KillReason } }
> pub enum KillReason { RiskBreach, ConnectivityLoss, Operator }
> // scheduleCancel is armed continuously by the liveness task; shutdown does not depend on it firing,
> // but it is the floor under worst-case exposure if everything else fails.
> ```

## 9. Jitter budget

Rough internal targets for the **decision-path budget inside our box**, _excluding_ the dominant venue RTT. These are headroom/jitter targets — proof we are never our own bottleneck — **not tick-to-trade claims**:

| Percentile | Target (per hot-loop iteration) |
| ---------- | ------------------------------- |
| p50        | low single-digit µs             |
| p99        | < ~50 µs                        |
| p999       | < ~200 µs                       |

The **explicit goal is that the tail does not blow out during a volatility burst** — no GC-like pauses, no allocation, no lock contention, no syscalls in-loop. The mean matters far less than the absence of multi-millisecond outliers, because outliers correlate with exactly the moments of peak adverse selection.

These numbers are **measured on the target box and recalibrated** — consumer metal now, `ap-northeast-1` AWS later — never assumed. The budget is a **CI regression gate** (per [conventions](./DECISIONS.md#conventions)): a build that regresses p99/p999 past threshold on the reference box fails. It is not a marketing figure. **TODO-VERIFY**: establish the concrete per-box baselines (laptop dev profile vs AWS prod profile) and wire the gate; until then the table is a target, not a measured fact.

## 10. Observability without perturbing the hot path

The cardinal rule: **measuring the engine must not slow the engine.** Therefore:

- **In-loop**: the engine only reads the TSC at iteration entry/exit and writes fixed-size counters/latency samples into a **per-engine-thread buffer or a dedicated SPSC ring** to the telemetry drain. No formatting, no allocation, no syscall, no lock, no `log!` macro in the loop.
- **Off the hot path**: a low-priority control-plane drain consumes those samples, maintains HDR-style histograms (so we get true p99/p999, not averages), and exports metrics/logs. Same discipline as the recorder.
- **Recording never perturbs the hot path** ([ADR-0003](./DECISIONS.md#adr-0003), [conventions](./DECISIONS.md#conventions)): `MarketEvent`s and own-order events are drained to [record](./ARCHITECTURE.md) off the control plane / a dedicated low-priority thread, **never inside the spin loop**. The on-disk format is versioned, self-describing, carries monotonic+wall+venue timestamps, and is read by the `research` crate — it _is_ the research contract. See [./RECORDING.md](./RESEARCH.md).
- **What we watch**: per-stage hot-loop latency (the §9 percentiles), ingress/egress ring occupancy and high-water marks (early warning of §7 backpressure), batch sizes, reconnect counts and resync durations, rate-limit weight consumption, nonce-window headroom, and the connectivity/kill-switch state. See [./OBSERVABILITY.md](./OBSERVABILITY.md).

Implemented in the [`vitals`](../crates/vitals) crate: the engine pushes an `IterSample` onto an
SPSC ring ([`vitals::telemetry_ring`](../crates/vitals/src/sample.rs)); a low-priority
[`vitals::Drain`](../crates/vitals/src/drain.rs) folds them into HDR histograms off-core and
publishes p50/p99/p999 + occupancy through the `metrics` facade. Full catalog and wiring in
[./OBSERVABILITY.md](./OBSERVABILITY.md).

> The hot-path hand-off type (`vitals::IterSample`):
>
> ```rust
> #[derive(Clone, Copy)]
> pub struct IterSample { pub dur_ns: u64, pub batch: u16, pub ingress_occ: u16, pub egress_occ: u16 }
> // engine pushes IterSample to an SPSC ring; a low-priority drain builds HDR histograms off-core.
> ```

## Open questions

- **Hot-ring crate (disruptor vs rtrb).** Locked to `disruptor` v4.x pending a target-box microbenchmark against `rtrb` with real `MarketEvent`/`OrderPlan` sizes and core layout. **TODO-VERIFY** the benchmark before implementation; published cross-crate numbers are not directly comparable.
- **Engine sharding.** Single engine thread now; multiple core-pinned engine threads sharded by `AssetId` later. Open: shard boundary (per-instrument vs per-instrument-group), whether each shard owns its own ingress/egress ring pair, and how the Allocator composes across shards if a strategy spans instruments on different shards. Deferred until single-shard is proven.
- **Concrete jitter baselines.** The §9 p50/p99/p999 targets are unmeasured until run on the reference boxes (dev laptop profile and AWS `ap-northeast-1` prod profile). **TODO-VERIFY**: establish baselines and wire the CI regression gate.
- **Clock library final choice.** `quanta` (cross-platform, mockable) is the default; switch to `minstant` only if Linux-x86-only and profiling shows the ~20 ns/call delta matters in aggregate. Deferred to profiling.
- **WS framing crate.** `tokio-tungstenite` (>0.26.2) is the default; reach for `fastwebsockets` only if framing/copy CPU is profiled hot. Network RTT dominates, so unlikely to matter — but **TODO-VERIFY** with a framing benchmark if WS CPU ever surfaces. (Control-plane concern; noted here because it feeds the ingress ring.)
- **Egress coalescing granularity.** §7 assumes at most one in-flight `OrderPlan` per instrument with newer-supersedes-older. Open: whether some plans (e.g. an emergency cancel) must bypass coalescing and jump the send queue. Resolve with [./OMS.md](./OMS.md).
- **`spawn_blocking` for recorder I/O.** The recorder drain does blocking disk I/O off the hot path; whether it lives on a dedicated `std::thread` or tokio's blocking pool is an implementation detail deferred to [record](./ARCHITECTURE.md). It is explicitly _not_ the engine.
