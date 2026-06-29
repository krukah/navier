# navier

A pluggable, multi-strategy perpetual-futures market-making system for Hyperliquid, built in Rust around a deterministic low-jitter hybrid runtime.

## What this is

navier is a garage-band market maker for Hyperliquid perps. It hosts distinct-but-composable strategies — spread capture + inventory management, funding carry, short-horizon prediction — over a shared signal substrate, with strict live/sim/research parity so a signal researched in Python behaves identically in live Rust execution.

The venue is reached over WebSocket/REST across the public internet (and later AWS, colocated by Availability Zone at best — `ap-northeast-1`, near HL validators). **Round-trip time to the matching engine dominates the wire.** Our edge is therefore:

- **Determinism** — same inputs produce the same intents; no wall-clock or nondeterministic ordering inside decisions.
- **Low jitter** — flat, predictable hot-loop latency; no GC-like pauses, no allocation, no lock contention, no syscalls in-loop.
- **Reliability** — reconnect flawlessly, resync from authoritative venue state, bound worst-case exposure with a venue-side dead-man's switch.
- **Headroom** — pre-allocate, pin, isolate, and batch so the system absorbs volatility bursts and reconnection storms without tail blowups or rate-limit exhaustion.

## What this is NOT

- **Not a colocated HFT shop.** No DPDK, no kernel bypass, no nanosecond tick-to-trade. We are not in the matching engine; RTT over the public internet is the floor. "Ultra-performance Rust" here means _never being our own bottleneck_ — not shaving nanoseconds off framing.
- **Not a single monolithic strategy.** Strategies are first-class, self-contained, and composed at the intent level by an Allocator (see [Strategy framework](./docs/strategy/FRAMEWORK.md)).
- **Not research-then-rewrite.** Live and research share `base` types and signal definitions; the simulator replays through the _same_ signal/strategy code paths (see [Parity](./docs/RESEARCH.md)).
- **Not implemented yet.** This pass is **docs & specs only**. Any Rust shown across these docs is a trait/type **SKETCH**, explicitly labeled, illustrative, not compiled, and not binding at field level (ADR-0004).

## Architecture at a glance

Two planes, joined by exactly two lock-free SPSC ring buffers. Nothing latency-critical ever touches the tokio scheduler.

- **Control plane (tokio):** all I/O and orchestration — WS/REST connections and subscriptions, msgpack/EIP-712 signing and action send (WS `post` preferred), liveness + `scheduleCancel` heartbeat, reconnect/resync supervisor, rate-limit governor, telemetry, recorder drain. Makes **no** quoting decisions.
- **Engine / hot path (core-pinned, busy-spin `std::thread`):** the decision loop `book → signal → strategy → allocator → risk → oms → plan`. Allocation-free and syscall-free in steady state. No `.await`, no locks, no async primitive in-loop.
- **Ingress / egress rings (disruptor-style SPSC):** the only hot async↔sync boundary. Ingress carries normalized `MarketEvent`s (L2 snapshot/diff, BBO, trades, funding/asset-ctx, plus looped-back own fills/order-updates) into the engine; egress carries `OrderPlan`s out to the control plane for signing and send.

Per-iteration hot loop: drain ingress (batched) → apply events to in-place book reconstruction → recompute affected signals into a `FeatureSnapshot` → update inventory from looped-back fills → run enabled strategies into `QuoteIntent`s → compose into one net target book per instrument (Allocator) → pre-trade risk (clamp/scale/veto) → diff against OMS believed state into a minimal `OrderPlan` → push to egress.

```mermaid
flowchart LR
    cp["control plane (tokio I/O)<br/>WS/REST · sign · liveness · resync"]
    eng["engine (pinned, busy-spin)<br/>book→signal→strategy→<br/>allocator→risk→oms→plan"]
    cp -->|"INGRESS RING (SPSC) — MarketEvents"| eng
    eng -->|"EGRESS RING (SPSC) — OrderPlans"| cp
```

See [Runtime](./docs/RUNTIME.md) for the full hybrid-runtime model, clocks, jitter budget, and shutdown semantics.

### Crate DAG (acyclic, rooted at `base`)

A Cargo workspace, one crate per responsibility, edition 2024. Library crates **never** depend on `hyperliquid`; the engine and sim program against `venue` traits, and the composition root (`app`) injects the concrete venue.

| Crate                | Responsibility                                                                                                                                                                                                                                                                          |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `base`        | Domain vocabulary + core traits. `Price`/`Qty`/`Notional` fixed-point newtypes, `Side`, `AssetId`/`Instrument`, `Cloid`/`Oid`, monotonic + wall timestamps, injectable `Clock`. Zero I/O. Root of the DAG.                                                                              |
| `book`        | Order-book reconstruction from L2 snapshots/diffs + BBO; depth, microprice, imbalance, top-of-book. In-place, allocation-free.                                                                                                                                                          |
| `venue`       | Venue-abstraction traits (`MarketDataSource`, `ExecutionSink`, `AccountState`) and the normalized event/command DTOs. Pure traits.                                                                                                                                                      |
| `hyperliquid` | HL implementation of `venue`: WS feeds + user channels, REST info/exchange, WS `post`, msgpack hashing + phantom-agent EIP-712 signing, nonce mgmt, `scheduleCancel`, asset-index/price-rounding, normalization. The **only** crate `app` depends on for venue selection. |
| `signal`      | Composable feature computation → the read-only `FeatureSnapshot`: microprice, multi-level OFI, trade-flow/CVD, VPIN-style toxicity, funding/carry context, cross-venue lead-lag. Definitions are the parity contract.                                                                   |
| `strategy`    | The `Strategy` trait, the Portfolio/Allocator composition machinery, and the three families: `mm`, `carry`, `prediction`. Pure functions of `(FeatureSnapshot, inventory, params)` → `QuoteIntent`s. No venue/OMS/risk reach.                                                           |
| `risk`        | Pre-trade checks on the composed target: position/notional/leverage caps, drawdown, kill switch, connectivity state, rate-limit/open-order awareness. Clamp/scale/veto + emergency shutdown.                                                                                            |
| `oms`         | Order-lifecycle state machine + reconciliation. Diffs the risk-approved target book into a minimal `OrderPlan` (place/cancel/`batchModify`/`cancelByCloid`); reconciles believed vs venue state.                                                                                        |
| `engine`      | The hybrid runtime: spawns/pins engine threads, owns the spin-loop wiring + ingress/egress rings + `Clock` + backpressure + shutdown, wires the tokio control plane. Venue-agnostic (depends on `venue`, not `hyperliquid`).                                              |
| `vitals`      | Observability foundation: `tracing`/`metrics` init + Prometheus scrape endpoint, the typed metric-name catalog, and the hot-path-safe telemetry drain (`IterSample` ring → HDR p50/p99/p999). Infra crate, like `base`. See [Observability](./docs/OBSERVABILITY.md).                       |
| `record`      | Market-data + own-order-event recorder and the versioned, self-describing on-disk format. Monotonic + wall + venue timestamps. Read by the `research` crate. Never perturbs the hot path.                                                                                                  |
| `sim`         | Event-driven simulator/backtester replaying recorded/synthetic data through the **same** signal/strategy/risk/oms code paths via an in-memory `venue` + virtual `Clock`. Hosts the replay-parity harness.                                                                        |
| `research`    | Offline research/calibration (binary `research`): fits the SIGNALS §10 priors over recorded data, transcodes the Parquet lake, refits VPIN from Reservoir S3. Heavy offline deps (`polars`, `duckdb`); a leaf `app` does not depend on, so they stay off the live path.            |
| `app`         | Binaries + composition root: live trader, recorder, replay/backtest runner. Config loading/validation (universe from HL meta, per-instrument params, core pinning, agent-wallet creds), CLI, lifecycle.                                                                                 |

See [Crate map](./docs/ARCHITECTURE.md) for the full dependency edges and rationale.

## Edge theses

Three durable, literature-grounded edges, each first-class and independently toggle-able, composing at the intent level:

- **MM (spread capture + inventory):** quote ladder centered on the microprice fair value with an Avellaneda–Stoikov / Guéant–Lehalle–Fernández-Tapia reservation-price + inventory-skew law. AS reservation `r = microprice − q·γ·σ²·(T−t)`; the infinite-horizon GLFT variant (time-stationary half-spread, inventory skew `σ·c₂` per unit) is preferred for an always-on MM. Widen under Glosten–Milgrom adverse selection; pull/widen on VPIN toxicity or OFI bursts. Quotes Alo maker-only. See [Market making](./docs/strategy/MARKET_MAKING.md).
- **CARRY (funding carry):** HL funding is **hourly**, paid on the **oracle** price — `payment = size · oracle_px · rate`, `F = avg_premium + clamp(interest − premium, ±0.0005)`, capped 4%/hr; `F > 0` longs pay shorts. CARRY tilts `target_inventory` toward the side that collects funding and folds expected funding into the reservation price. See [Carry](./docs/strategy/FUNDING_CARRY.md).
- **PREDICTION (short-horizon directional):** multi-level OFI (`ΔP ≈ β·OFI`), signed trade-flow/CVD, and cross-venue/spot lead-lag (the leading venue's microprice as exogenous fair-value nudge). Primarily skews/sizes the composed quotes; may emit tightly-budgeted taking intents when conviction exceeds taker fee + adverse-selection cost. See [Prediction](./docs/strategy/PREDICTION.md).

`mark` drives margin/liquidation/TP-SL/uPnL; `oracle` drives funding. Never conflate them.

## Running (operator)

Funding and going live are terminal-native. A `cast` (Foundry) keystore holds the funded **master** key; `navier` signs the Hyperliquid actions with a low-privilege **agent** key that can trade but never withdraw. The full path — fund USDC + ETH on Arbitrum → Bridge2 deposit → testnet faucet (`navier faucet`) → `approveAgent` (`navier agent`) → `navier trade` — is [docs/OPERATIONS.md](./docs/OPERATIONS.md), every step wrapped as a `just` recipe in the repo-root `justfile`. Live params come from `config/trade.toml`, signals from `config/calibration.toml`.

## Documentation index

Start with the [Design canon](./docs/DECISIONS.md) — the single source of truth — and the [Glossary](./docs/GLOSSARY.md).

API docs: `just doc-open` renders the whole-workspace rustdoc and opens `target/doc/navier/index.html` in a browser (`just doc` builds without opening; CI gates it under `-D warnings`).

| Doc                                                                | Description                                                                                                                                                                                                                                                                                                                |
| ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [CLAUDE.md](./CLAUDE.md)                                           | Operating guide read first by any agent: identity, latency frame, settled decisions, repo layout, non-negotiable conventions, how to work here.                                                                                                                                                                            |
| [docs/DECISIONS.md](./docs/DECISIONS.md)                           | The canon and single source of truth: project mission, the six ADRs (ADR-0001…ADR-0006, with choice / rationale / consequences), and the open-questions register. Every other doc cites it; not to be relitigated.                                                                                                         |
| [docs/GLOSSARY.md](./docs/GLOSSARY.md)                             | Canonical vocabulary — control plane, engine, rings, `MarketEvent`, `FeatureSnapshot`, `QuoteIntent`, Allocator, reservation price, microprice, OFI/CVD/VPIN, mark vs oracle, funding, Alo, STP, `batchModify`, `scheduleCancel`, agent wallet, parity, jitter budget.                                                     |
| [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)                     | The crate map and acyclic dependency DAG rooted at `base`: per-crate responsibilities (including `base` newtypes and `book` reconstruction), plane separation, end-to-end data flow, and the venue-agnosticism boundary (`app` is the only `hyperliquid` dependent).                    |
| [docs/RUNTIME.md](./docs/RUNTIME.md)                               | The hybrid runtime (ADR-0001): tokio control plane + core-pinned busy-spin engine, SPSC rings, two-clock time model (TSC via `quanta`, wall-clock at edges), jitter budget, backpressure, graceful + emergency shutdown, isolation requirements (`isolcpus`/`nohz_full`/`rcu_nocbs`/IRQ steering).                         |
| [docs/CONVENTIONS.md](./docs/CONVENTIONS.md)                       | Engineering conventions: newtype discipline (tick/lot, HL rounding ≤5 sig figs and ≤ `MAX_DECIMALS−szDecimals`, `$10` min-notional), hot-path no-alloc/no-lock/no-syscall rules, atomics ordering, error handling, time/clock usage, testing and the parity/jitter CI gates.                                               |
| [docs/OBSERVABILITY.md](./docs/OBSERVABILITY.md)                   | The `vitals` crate and the two telemetry tiers: control-plane `tracing` + `metrics`→Prometheus, the hot-path-safe `IterSample`→HDR drain (RUNTIME §10), the metric catalog, the local docker-compose stack (Prometheus/Grafana/Loki), and the deferred AWS/OTLP path.                                                      |
| [docs/SIGNALS.md](./docs/SIGNALS.md)                               | `signal`: the `FeatureSnapshot` and every feature — microprice (Stoikov), order-book imbalance, multi-level OFI (Cont–Kukanov–Stoikov), CVD/trade-flow, VPIN toxicity, funding/carry context, lead-lag. Definitions are the parity contract.                                                                        |
| [docs/strategy/FRAMEWORK.md](./docs/strategy/FRAMEWORK.md)         | The strategy framework (ADR-0002): the `Strategy` trait, `QuoteIntent`, `InventoryView`, and how distinct strategies stay pure, generalized, and composable over the shared signal substrate.                                                                                                                              |
| [docs/strategy/ALLOCATOR.md](./docs/strategy/ALLOCATOR.md)         | The deterministic Allocator: nets per-strategy `target_inventory`, merges quotes into one net target book per instrument, resolves opposing-intent conflicts (self-cross netting), and allocates shared capital / rate-limit / open-order budget.                                                                          |
| [docs/strategy/MARKET_MAKING.md](./docs/strategy/MARKET_MAKING.md) | Strategy #1 — spread capture + inventory management. AS/GLFT reservation pricing and skew, Glosten–Milgrom adverse-selection widening, VPIN/OFI defenses, Almgren–Chriss unwind schedule, parameter calibration (`γ`, `σ`, `A`, `κ`).                                                                                      |
| [docs/strategy/FUNDING_CARRY.md](./docs/strategy/FUNDING_CARRY.md) | Funding-rate carry. HL hourly funding on the oracle price, the `F` formula and caps, folding expected funding into `target_inventory` and the reservation price, composition with MM.                                                                                                                                      |
| [docs/strategy/PREDICTION.md](./docs/strategy/PREDICTION.md)       | Short-horizon directional signals: multi-level OFI, signed CVD, cross-venue/spot lead-lag; quote skew/size vs taking budget; sub-second-to-seconds horizons; walk-forward beta/horizon calibration.                                                                                                                        |
| [docs/venue/HYPERLIQUID.md](./docs/venue/HYPERLIQUID.md)           | The HL wire spec: WS feeds + user channels, REST info/exchange, WS `post`, msgpack field ordering + EIP-712 (L1 phantom-agent vs user-signed), nonce window, rate-limit weights, `batchModify`, Alo, STP `expire maker`, `scheduleCancel`, asset index, price rounding, `$10` min-notional, mark/oracle/funding semantics. |
| [docs/OMS.md](./docs/OMS.md)                                       | `oms`: the order-lifecycle state machine, target-book→`OrderPlan` diffing, throttle + nonce/rate-limit budget, reconciliation against `orderUpdates`/`userFills` and on reconnect.                                                                                                                                  |
| [docs/RISK.md](./docs/RISK.md)                                     | `risk`: pre-trade checks, position/notional/leverage/drawdown limits, the kill switch + connectivity-state machine, rate-limit/open-order-cap awareness, defense-in-depth layering with the venue-side `scheduleCancel`; the target universe (ADR-0005) and its liquidity thresholds + review cadence.              |
| [docs/RESEARCH.md](./docs/RESEARCH.md)                             | The Rust research workflow and its contract: the `record` on-disk format, `sim` replay through the real code paths, fill/fee/funding/latency modeling, parameter calibration over recorded data in the `research` crate, and the live/sim/research replay-parity CI harness (ADR-0003).                         |
| [docs/ROADMAP.md](./docs/ROADMAP.md)                               | Implementation sequencing after this docs-first pass: crate buildout order, parity-harness-first milestones, the to-confirm-before-implementation list.                                                                                                                                                                    |
| [docs/OPERATIONS.md](./docs/OPERATIONS.md)                         | Terminal-native operator runbook (Foundry `cast` + `navier`): create the master keystore, fund USDC+ETH on Arbitrum, Bridge2 deposit, testnet faucet, `approveAgent`, run `navier trade`. The two-key model and the repo-root `justfile`.                                                                                   |

## Open questions

Deliberately deferred; tracked as to-confirm-before-implementation (ADR-0004), not resolved in this pass.

- **TODO-VERIFY** — Exact HL wire fields and EIP-712 types for `updateLeverage`, `createSubAccount`, and `approveAgent`, validated against the live Python SDK before implementing each action.
- **TODO-VERIFY** — Base maker fee sign (rebate vs charge) and the current maker/taker fee schedule; required for the sim fee model and for PREDICTION's take-vs-skip threshold.
- **TODO-VERIFY** — Per-instrument margin-tier tables and max leverage from HL meta; required for `risk` leverage/liquidation modeling.
- **TODO-VERIFY** — L4 (queue-position) data availability — not in the first-party HL API (L2 + own `orderUpdates` only); queue-aware features deferred behind an optional third-party/self-run-node feed.
- **TODO-VERIFY** — `scheduleCancel` operational limits (≥5s scheduled-time floor, ≥5s between ops, max 10 fires/UTC day) and WS idle timeout (~60s server / ~50s ping cadence) against current venue behavior.
- **Open** — Allocator conflict-resolution policy: explicit priority/weighting when strategies emit opposing same-instrument intents (netting is settled; the weighting function is not).
- **Open** — Multi-agent/sub-account fan-out for widening the 100-nonce window and multiplying rate-limit/open-order budgets: how many agents, and how the OMS partitions resting orders across them.
- **Open** — Concrete jitter-budget numbers (p50/p99/p999) are placeholders until measured on the target box; the budget is a regression gate, recalibrated on consumer metal now and `ap-northeast-1` AWS later.
- **Open** — Liquidity/turnover thresholds and review cadence for admitting/dropping alt perps from the curated universe (documented in [Markets](./docs/RISK.md) and [Risk](./docs/RISK.md)).
- **Open** — Cross-venue/spot lead-lag feed selection (which leading venues, ingestion path) and how the recorder/sim capture these external inputs for parity.
