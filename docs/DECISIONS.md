# Architecture Decision Records

Status of every record below: **Accepted.** These are the load-bearing decisions for navier. They are settled, not open for relitigation in this pass; the purpose of this document is to record _why_ each was chosen and what it costs us, so the choice can be revisited later with the original reasoning in hand. New work lands inside these constraints or comes back here with an ADR that supersedes one.

Each record follows the same shape: **Context → Decision → Rationale → Consequences → Alternatives considered.** Terminology is canonical — see [../GLOSSARY.md](./GLOSSARY.md). The crate DAG these records assume is laid out in [./ARCHITECTURE.md](./ARCHITECTURE.md).

The framing that conditions all of them: **the venue is reached over WebSocket/REST across the public internet (and later AWS, colocated by Availability Zone at best — think `ap-northeast-1` near the Hyperliquid validators).** Round-trip time to the matching engine dominates the wire and is measured in tens of milliseconds. navier's edge is therefore **determinism, low jitter, reliability, and headroom** — never being the bottleneck inside our own box, never stalling through a volatility spike, reconnecting flawlessly, keeping the tail tight. It is explicitly **not** DPDK / kernel-bypass / nanosecond tick-to-trade. Every record is written to that reality.

---

<a id="adr-0001"></a>

## ADR-0001 — Hybrid runtime: tokio control plane + core-pinned busy-spin hot path over lock-free SPSC rings

### Context

We need both mature, reliable async I/O (many concurrent WS/REST connections, subscriptions, signing, reconnection, supervision, telemetry) and a decision loop with flat, predictable wakeup latency that does not stall during a volatility burst or a reconnection storm. tokio gives us the former and is the wrong tool for the latter: its scheduler, work-stealing, and `.await` points introduce variance we cannot tolerate on the quote/risk path. A pure-async engine would interleave quoting decisions with arbitrary other futures and inherit scheduler jitter; a pure busy-spin process would have to hand-roll all the I/O and supervision tokio already does well.

### Decision

Split the system into two planes that communicate only at well-defined edges.

- **Control plane** — a tokio multi-thread runtime owns _all_ I/O and orchestration: per-connection WS reader tasks (`l2Book`, `bbo`, `trades`, `activeAssetCtx`, and the user channels `orderUpdates`/`userFills`/`userEvents`), REST `info`/`exchange`, the WS `post` action sender, msgpack + EIP-712 signing, nonce management, the `scheduleCancel` liveness heartbeat, the reconnect/resync supervisor, the rate-limit governor, and telemetry. It makes **no** quoting decisions.
- **Engine / hot path** — one or more dedicated `std::thread` workers that pin themselves to isolated cores and busy-spin. The spin loop runs `book → signal → strategy → allocator → risk → oms → plan` and is allocation-free and syscall-free in steady state.
- **The boundary** — the two planes cross **only** via lock-free SPSC ring buffers (disruptor-style): an **ingress ring** (control-plane producers → engine consumer; carries normalized `MarketEvent`s including looped-back own fills/order-updates) and an **egress ring** (engine producer → control-plane consumer; carries `OrderPlan`s). Never `.await` inside the spin loop; never run the engine on `spawn_blocking`/`block_in_place`.

### Rationale

Venue RTT dominates the wire, so the win available to us is eliminating _self-inflicted_ jitter, not shaving nanoseconds off framing or syscalls. A pinned, busy-spinning core gives the decision path flat wakeup latency with zero scheduler interference. SPSC rings keep the hand-off allocation-free and uncontended — disruptor-style designs measure roughly ~32 ns single / ~9 ns batched per cross versus ~65 ns for a general MPMC channel (TODO-VERIFY exact numbers on the target box; treat as order-of-magnitude). tokio remains the right tool for the control plane: its connection handling, timers, and task supervision are mature and reliable, exactly what reconnect/resync needs. `spawn_blocking` is an unpinned, capacity-capped pool intended for _short_ blocking bursts — semantically wrong for a thread that spins forever.

### Consequences

- We **burn** at least one physical core to spinning and must keep its hyperthread sibling idle. Production boxes need `isolcpus` + `nohz_full` + `rcu_nocbs` + IRQ steering to actually realize the isolation; app-level pinning alone is necessary but insufficient. See [./RUNTIME.md](./RUNTIME.md) and [./DEPLOYMENT.md](./ROADMAP.md).
- The async↔sync edge is the _only_ legal place to touch a tokio primitive (`mpsc`/`Notify`) for engine wakeups. `crossbeam-channel`/`tokio::sync::mpsc` are used only _within_ the control plane; `flume` where a channel must be both awaited and received sync.
- Cross-thread cursors/atomics are wrapped in `crossbeam_utils::CachePadded` (128 B on x86-64/aarch64) so producer- and consumer-written fields never share a line.
- On a dev laptop we fall back to a `Sleep`/`park` wait strategy and unpinned threads behind a feature/config flag, so the _same binary_ runs without kernel tuning.
- The monotonic engine clock is TSC-backed (`quanta`), valid _only because_ engine threads are core-pinned on invariant-TSC CPUs. Wall-clock is used only at the edges.

### Alternatives considered

- **Pure tokio (engine as a task/`spawn_blocking`).** Rejected: scheduler jitter and the unpinned, capped blocking pool blow the tail-latency budget and offer no isolation guarantee.
- **Pure busy-spin process, hand-rolled I/O.** Rejected: reimplements reconnection, timers, and supervision that tokio already does reliably; high bug surface for no latency win given RTT dominates.
- **`crossbeam` MPMC channels at the plane boundary.** Rejected on the hot edge: higher per-message cost and MPMC semantics we do not need (the boundary is strictly single-producer/single-consumer). Retained _within_ the control plane where fan-in is genuinely needed.
- **Thread-per-core sharded async (glommio/monoio).** Rejected for now: io_uring/thread-per-core buys little when RTT dominates and the win we want is a clean sync spin loop, not faster async I/O. Revisit only if control-plane I/O ever profiles hot.

---

<a id="adr-0002"></a>

## ADR-0002 — Strategies are first-class: distinct, generalized, composable over a shared signal substrate

### Context

We run several genuinely different edges (spread capture, funding carry, short-horizon prediction) and want to add more without rewiring the system. Naively, each strategy would recompute fair value, talk to the OMS, and place its own orders — producing inconsistent fair values across strategies, duplicated resting orders that waste the open-order and rate-limit budget, and untestable coupling between strategy logic and venue mechanics.

### Decision

Model each strategy as a self-contained implementor of a common `Strategy` trait that consumes an immutable, read-only `Snapshot` plus its own inventory/position view and emits a set of `QuoteIntent`s — **desired exposure and quotes around fair value, never raw orders.** Strategies do **not** talk to the venue, the OMS, risk, or each other. A **Portfolio/Allocator** layer deterministically composes per-strategy intents into a single net **target book** per instrument (netting desired inventory, merging/deduping price levels, sizing under shared capital, resolving direction conflicts) _before_ anything reaches risk/OMS. MM is strategy #1; carry and prediction are peers. The Allocator is itself a first-class, documented, testable component.

SKETCH (illustrative, not binding — field-level detail firms up at implementation):

```rust
/// Read-only fair-value/feature view shared by all strategies for one engine tick.
/// Borrows engine buffers; no allocation.
pub struct Snapshot<'a> { /* microprice, mid, spread, imbalance, multi-level
    OFI, CVD/trade-flow, VPIN-style toxicity, funding ctx (rate, next-funding,
    oracle/mark px), lead-lag; keyed by AssetId */ }

/// A strategy's desired exposure + quotes; NOT an order. Expressed around fair value.
pub struct QuoteIntent {
    pub asset: AssetId, pub side: Side, pub price: Pxx, pub qty: Qty,
    pub maker_only: bool, pub reduce_only: bool, pub urgency: Urgency,
    pub source: StrategyId, // originating strategy tag
}

pub trait Strategy {
    type Params;
    fn id(&self) -> StrategyId;
    fn on_features(&mut self, snap: &Snapshot<'_>, inv: &InventoryView, out: &mut IntentBuf);
    fn target_inventory(&self, snap: &Snapshot<'_>) -> SignedQty;
}
```

The engine calls `on_features` for each enabled strategy per tick, writing into a reused `IntentBuf` (no per-tick allocation). Composition specifics live in [./FRAMEWORK.md](./strategy/FRAMEWORK.md); the signal substrate in [./SIGNALS.md](./SIGNALS.md).

### Rationale

Purity makes strategies testable in isolation and identical across live/sim/research. A _shared_ signal substrate guarantees every strategy sees one consistent fair value and avoids each recomputing microprice/OFI/funding. Emitting intents rather than orders is what lets the system net opposing inventory across strategies, share a single set of resting orders per instrument (conserving the open-order and rate-limit budget), and centralize all venue/risk concerns in one place. The three edges are distinct in _objective_ yet compose cleanly because each reduces to "desired exposure + desired quotes around a fair value" — so prediction can skew MM's quotes and carry can bias the inventory target MM mean-reverts toward, all at the intent level.

### Consequences

- We need a `QuoteIntent` rich enough to express skew, size, urgency, and reduce-only/maker-only constraints, plus a deterministic composition policy. The Allocator's conflict-resolution and weighting policy is documented and tested, not ad hoc.
- Strategies must be pure functions of `(Snapshot, inventory, params)` wherever possible, so research and sim reproduce live decisions bit-for-bit (supports ADR-0003).
- `strategy` has **no** venue/OMS/risk dependency — strategies physically cannot reach the wire.
- Composition collapses N strategies into one shared resting book per instrument; the OMS diffs that single book into a minimal `OrderPlan`.

### Alternatives considered

- **Independent strategies, each owning its own orders.** Rejected: duplicated resting orders blow the open-order/rate-limit budget, strategies see inconsistent fair values, and self-trades become likely. Netting at the intent level is strictly better.
- **One monolithic super-strategy.** Rejected: collapses the orthogonal edges into untestable spaghetti and defeats independent toggling/calibration.
- **Strategies emit raw orders, Allocator dedupes afterward.** Rejected: reconciling already-placed orders post hoc is racy and couples strategies to venue mechanics; intents compose cleanly _before_ anything is placed.

---

<a id="adr-0003"></a>

## ADR-0003 — Rust research layer with enforced live/sim/research parity

> **Amended 2026-06-19.** Originally "polyglot": Rust live + recording, Python/Polars research. The Python layer was small and all batch (a journal decoder, a Parquet transcode, calibration math, a DuckDB/S3 VPIN refit) — no notebooks ever landed. It was ported to a single offline Rust crate (`research`) for **one toolchain**: no Python in dev or CI, and one definition of every signal rather than two. Parity is now preserved by shared `base` types + the all-Rust replay gate rather than a cross-language check; the byte-level format guarantee rests on the reproducible `reference.journal` fixture (`sim/tests/reference_journal.rs`). The original polyglot decision and its rationale are kept below struck-through-in-spirit by this note.

### Context

Signal research iterates fast; live execution must be Rust for determinism and latency. The standing risk in any split is **drift** — a signal that looks profitable in research but is computed differently (or on different data) by the live engine, so the backtest lies. A *language* split (Python research vs. Rust live) adds a second drift surface — two implementations of every signal — that a single-language layer does not have.

### Decision

Rust owns live execution, market-data recording, **and** research/calibration. The offline `research` crate reads recorded data (the tier-1 journal via the canonical `record` decoder, and the signal-output CSV `app` emits) and fits the parameters strategies consume. **The recorded on-disk format and the signal/feature definitions are the contract.** The same `base` domain types flow through live, sim, recorder, and research. The simulator (`sim`) replays recorded (or synthetic) data through the **same** `signal`/`strategy`/`risk`/`oms` code paths used live, via an in-memory `venue` and an injected virtual `Clock`. A **replay-parity harness** — replay a recorded session, assert signals/intents match — is a first-class CI artifact.

### Rationale

The only way to _trust_ a researched signal is parity: a feature used in research must equal the feature computed live. With one language there is no reimplementation to drift — research consumes the recorded Rust signal output (or recomputes through the same crates) rather than a parallel definition. Sharing `base` types and replaying through the real signal/strategy crates makes backtests faithful and structurally prevents research/live divergence.

### Consequences

- The recorded format must be **versioned, self-describing**, and capture enough state to deterministically reconstruct books and signals: full L2 snapshots + diffs, trades, BBO, funding/asset-ctx, our own order/fill events, and **monotonic + wall + venue-supplied** timestamps. Spec: [./RESEARCH.md](./RESEARCH.md).
- Signal definitions live once, in Rust; research reads recorded outputs rather than forking the hot-path accumulators. Spec: [./SIGNALS.md](./SIGNALS.md) and [./RESEARCH.md](./RESEARCH.md).
- The `research` crate carries the heavy offline deps (columnar Parquet via `polars`, the requester-pays S3 read via `duckdb`). It is a DAG leaf that `app` does **not** depend on, so the live binary never compiles them — the same discipline that keeps these deps off the latency path.
- Cross-venue/spot lead-lag feeds (ADR-0006, prediction) are external inputs the recorder and sim must _also_ capture, or parity breaks for that signal.
- Recording must not perturb the hot path: events drain to the recorder off the control plane / a dedicated low-priority thread, never inside the spin loop.

### Alternatives considered

- **Polyglot Python/Polars research (the original decision).** Reversed: the Python layer never grew past batch tooling and no notebooks landed, so its iteration-speed benefit went unrealized while it cost a second toolchain in CI and a second definition of each signal. A single Rust crate removes both.
- **Python-only backtester decoupled from live code.** Rejected: the drift trap — two implementations of every signal that silently diverge.
- **Reimplement hot-path signals for backtests.** Rejected: two implementations again. Research reads the recorded Rust output instead.

---

<a id="adr-0004"></a>

## ADR-0004 — This pass is docs & specs only — trait/type sketches, no implementation

### Context

The domain vocabulary, crate DAG, runtime model, and strategy contract are mutually entangled. Writing implementation code before they are locked guarantees expensive churn and internally inconsistent docs.

### Decision

Produce the design canon and the downstream docs first. Any Rust shown is a trait-signature or type **sketch**, explicitly labeled as such — illustrative, not compiled, not binding on field-level detail. No business logic, no working binaries in this pass. Each downstream doc cites the canon's terminology verbatim.

### Rationale

Locking the vocabulary, crate DAG, runtime model, and strategy contract against one source of truth before writing code prevents churn and keeps the doc set consistent. Sketches constrain _shape and intent_, not exact signatures.

### Consequences

- Sketches may be refined when implementation begins; they bind shape and intent, not exact field layouts.
- Open items requiring external confirmation (exact HL wire fields, base maker-fee sign, margin-tier tables, L4 availability) are tracked as **to-confirm-before-implementation** (see [Open questions](#open-questions)), not resolved here.
- The crate map ([./ARCHITECTURE.md](./ARCHITECTURE.md)) and this ADR set are the reference every other doc resolves against.

### Alternatives considered

- **Prototype-first, document-after.** Rejected: produces churn and docs that lag (and contradict) the code; the entangled abstractions are cheaper to get right on paper.
- **Skip sketches, prose only.** Rejected: type/trait shapes are the most precise way to pin the strategy and event contracts; prose alone is ambiguous.

---

<a id="adr-0005"></a>

## ADR-0005 — Target markets: majors plus a curated set of liquid alt perps

### Context

We need a tradable universe with deep books and a reliable cross-venue lead-lag signal, without taking on illiquid or exotic tail risk. Hyperliquid's instrument set and its tick/lot/min-notional/margin rules evolve, so hard-coding instruments would rot.

### Decision

Trade **BTC, ETH, SOL** as the core majors, plus a **curated, periodically reviewed** set of liquid Hyperliquid alt perps. The universe is **config-driven** — loaded and validated against the HL `meta` universe at startup — not hard-coded. Per-instrument params (tick/lot/`szDecimals`, leverage, risk limits, strategy enablement) are keyed by `AssetId`.

### Rationale

Majors give the deepest books and the most reliable cross-venue lead-lag signal; a curated liquid-alt set extends edge without illiquid tail risk. Driving the universe from `meta` keeps tick/lot/min-notional rules correct as HL evolves and lets us add/drop instruments without code changes. Recall the HL asset index is the _position_ in the `meta` universe and is the order-wire `a` field — so the universe must be resolved from `meta`, never assumed.

### Consequences

- Instrument onboarding is a **config + validation** step (confirm `szDecimals`, `MAX_DECIMALS = 6` perp price rounding, **$10 min notional**, margin table) — not a code change.
- Liquidity/turnover thresholds and a **review cadence** for the alt set are documented in the risk doc ([./RISK.md](./RISK.md)).
- Capital, rate-limit budget, and open-order caps are **shared across the universe** and must be allocated per instrument by the Allocator (ADR-0002).
- Pxx/Qty/Notional are fixed-point newtypes that enforce tick/lot, the HL rounding rule (≤5 sig figs **and** ≤ `MAX_DECIMALS − szDecimals` decimals), and the $10 min-notional at the type level — never `f64` on the order path.

### Alternatives considered

- **BTC/ETH only.** Rejected: leaves liquid-alt edge on the table for little risk reduction once the alt set is liquidity-gated.
- **Trade the full HL universe.** Rejected: drags in illiquid/exotic perps with poor lead-lag signal and outsized tail risk.
- **Hard-coded instrument table.** Rejected: rots as HL changes tick/lot/margin rules; `meta`-driven validation keeps us correct.

---

<a id="adr-0006"></a>

## ADR-0006 — Three first-class, distinct-but-composable edge theses

### Context

A perp market maker on Hyperliquid has several durable, literature-grounded edges. They are distinct in objective but share a fair value and an inventory account, so they should compose rather than run as siloed bots.

### Decision

Implement three strategy families, each first-class and independently toggle-able, composing via the Allocator (ADR-0002):

- **(a) MM — spread capture + inventory management.** Center a quote ladder on the **microprice** fair value and apply an Avellaneda–Stoikov / Guéant–Lehalle–Fernández-Tapia reservation-price + inventory-skew law. AS reservation price:

  ```
  r = microprice − q · γ · σ² · (T − t)
  ```

  with the infinite-horizon **GLFT** variant preferred for an always-on MM (time-stationary half-spread `c₁ + 0.5·σ·c₂`, inventory skew `σ·c₂` per unit). Widen under Glosten–Milgrom adverse selection; pull/widen on VPIN toxicity or OFI bursts. Mean-revert inventory toward target via skew; use an Almgren–Chriss hyperbolic-sine schedule when actively unwinding unwanted inventory. Quote `Alo` maker-only. Detail: [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md).

- **(b) CARRY — funding-rate carry.** Funding on HL is **hourly** and paid on the **oracle** price (not mark, not Binance's 8h convention):

  ```
  payment = size · oracle_px · rate
  F = avg_premium + clamp(interest − premium, ±0.0005)   # capped 4%/hr
  # F > 0 ⇒ longs pay shorts
  ```

  CARRY tilts `target_inventory` toward the side that collects funding when the rate justifies the inventory risk, and folds accrued/expected funding into the reservation price so the MM holds carry-positive inventory slightly longer and sheds carry-negative inventory faster. It composes with MM rather than running separate orders. Detail: [./CARRY.md](./strategy/FUNDING_CARRY.md).

- **(c) PREDICTION — short-horizon directional.** Multi-level OFI (`ΔP ≈ β·OFI`, `β ≈ 1/(2·depth)`), signed trade-flow/CVD, and cross-venue/spot lead-lag (the leading venue's microprice as an exogenous fair-value nudge; lagging-venue stale quotes treated as toxic exposure per Glosten–Milgrom). Primarily skews and sizes the composed quotes; may emit tightly-budgeted **taking** intents when conviction and expected edge exceed taker fee + adverse-selection cost. Horizons sub-second to seconds; betas/horizons calibrated with strict walk-forward validation. Detail: [./PREDICTION.md](./strategy/PREDICTION.md).

### Rationale

These decompose along orthogonal axes: MM monetizes spread under inventory risk, CARRY monetizes the funding basis, PREDICTION reduces adverse selection and times skew. Composing at the intent level (shared fair value, netted inventory, merged quotes) captures correlation benefits — prediction skews MM quotes; carry biases the inventory target MM mean-reverts toward — that siloed bots would forfeit.

### Consequences

- Each thesis needs calibrated parameters (`γ, σ, A, κ` for AS/GLFT; funding horizon and carry weighting; OFI/lead-lag betas and horizons) with a defined calibration pipeline in research ([./RESEARCH.md](./RESEARCH.md)).
- **HL price semantics are non-negotiable and must not be conflated:** **mark** (median formula) drives margin, liquidation, TP/SL, and unrealized PnL; **oracle** (weighted CEX-spot median, ~3 s) drives funding. CARRY uses oracle for funding; MM reservation/margin uses mark where margin is implicated. See [../GLOSSARY.md](./GLOSSARY.md) and [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).
- PREDICTION's cross-venue feeds are external market-data dependencies the recorder and sim must also capture for parity (ADR-0003).
- All three are pure strategies under ADR-0002 — they emit intents, the Allocator composes, risk clamps, the OMS diffs.

### Alternatives considered

- **MM only.** Rejected: leaves the funding basis and the adverse-selection-defense edge unexploited, and MM alone is more exposed to toxic flow.
- **Separate bots per edge with independent orders.** Rejected (same as ADR-0002): forfeits correlation benefits, duplicates resting orders, fragments the inventory account.
- **Naive mid as the quote anchor.** Rejected: microprice is the imbalance/spread-adjusted martingale fair value and is the canonical centering anchor; raw mid is biased in the presence of book imbalance.

---

<a id="adr-0007"></a>

## ADR-0007 — Observability & infra as code: Grafonnet dashboards + Pulumi IaC, one definition across local and cloud

### Context

navier's mission is measurable or it is nothing ([CLAUDE.md](../CLAUDE.md) §2, [OBSERVABILITY](./OBSERVABILITY.md)). The full observability suite has to be **robust in the long run** — survive the move from consumer metal to AWS `ap-northeast-1` without rewriting dashboards, re-instrumenting code, or maintaining two definitions of anything. The standing risk is drift: a dashboard that works locally but not in managed Grafana, a metric named one way in code and another on a panel, an exporter swap that silently changes a series. Click-ops dashboards and hand-rolled cloud config are exactly the divergence traps ADR-0003 rejects for signals, applied to infra.

### Decision

- **Dashboards as code via Grafonnet.** Dashboards are authored in Grafonnet/jsonnet under [`infra/grafana/jsonnet/`](../infra/grafana/jsonnet) and compiled to the committed [`infra/grafana/dashboards/*.json`](../infra/grafana/dashboards). The JSON is the artifact; the jsonnet is the source. **One definition** — the same compiled JSON is provisioned by the local Docker Grafana and, later, loaded into managed Grafana (AMG). Edit jsonnet → recompile → commit JSON; never edit JSON or click-op in the UI.
- **IaC via Pulumi + TypeScript.** The AWS deployment is Pulumi + TypeScript under [`infra/aws/pulumi/`](../infra/aws/pulumi), mirroring the sibling `rbp` repo. State lives in **S3 + KMS**; region is **`ap-northeast-1`** (Tokyo, near HL validators). It compiles today; nothing is applied (`pulumi up`) until Phase 4.
- **The `infra/{local,grafana,aws}` split.** `local/` is the self-hosted Docker stack (Prometheus + Loki + promtail + Grafana). `grafana/` is dashboards + provisioning, **shared verbatim** by the local stack and eventual managed Grafana. `aws/` is the deferred Pulumi IaC.
- **One instrumentation, one dashboard set, swappable substrate.** The `tracing`/`metrics` call sites ([`vitals`](../crates/vitals)) and the dashboard JSON are reused **verbatim** across local and cloud. Only the exporter/runtime substrate changes, behind the `vitals` **`otlp` seam**: local scrapes a Prometheus `/metrics` endpoint; cloud ships the same series over OTLP to an ADOT sidecar → AMP. The binary's emission code does not know which it is.

### Rationale

One source of truth per concern, end to end: one signal definition (ADR-0003), one metric catalog ([OBSERVABILITY](./OBSERVABILITY.md) §3), one dashboard definition, one IaC language. Grafonnet makes dashboards reviewable diffs and lets local and AMG load the identical JSON. Pulumi+TypeScript matches `rbp` so the two repos share operator muscle memory and state conventions. Putting the substrate behind the `otlp` seam means the lift from laptop to Tokyo is a config/exporter swap, not a re-instrumentation — the suite scales without a rewrite.

### Consequences

- Editing a dashboard is a code change: edit jsonnet under `infra/grafana/jsonnet/`, recompile to JSON, commit both. UI edits are discarded on the next provision.
- `infra/grafana/` is the seam between local and cloud; neither stack forks the dashboard JSON.
- The Pulumi scaffold is **typed and compiling but never applied** this pass (ADR-0004 SKETCH discipline, Phase 4). No `pulumi up`, no credentials, no live AWS — building cloud IaC for a read-only Phase-1 system would be premature. Module table + the binary-side `otlp` seam: [`infra/aws/README.md`](../infra/aws/README.md).
- The `vitals` `otlp` feature stays a documented stub until Phase 4; the local Prometheus-scrape path is the only live exporter today.

### Alternatives considered

- **Click-ops dashboards exported as JSON.** Rejected: JSON-by-hand is unreviewable and drifts; Grafonnet gives composable, diffable source with one compiled artifact for both stacks.
- **Terraform / CloudFormation / hand-rolled cloud config.** Rejected: Pulumi+TypeScript mirrors `rbp` (shared conventions, S3+KMS state) and keeps IaC in a real typed language.
- **Separate cloud-native instrumentation (CloudWatch SDK in the binary).** Rejected: a second instrumentation surface to drift. The `otlp` seam keeps one set of call sites and swaps only the exporter.

---

<a id="adr-0008"></a>

## ADR-0008 — Runtime & deployment parity: arm64 everywhere, behavioral parity maximized, jitter parity not

### Context

navier's edge is determinism and trustworthy backtests, both of which rest on the live binary and the dev/research binary being the *same* program making the *same* decisions (ADR-0003). Where we run it conditions that. AWS Graviton (arm64) is the price/perf-sensible Fargate/EC2 target near the HL validators (`ap-northeast-1`, ADR-0007); the dev metal is Apple-Silicon Macs (also arm64). The standing risk is a deployment-shaped drift surface: a different ISA between dev and prod (x86 cloud vs arm64 Mac), a telemetry path that forks between laptop and cloud, or a config contract that differs by environment.

### Decision

- **Architecture: arm64 everywhere.** The deploy target is AWS Graviton (Fargate ARM64 / Graviton EC2). The dev metal is Apple Silicon. Same ISA ⇒ local builds and codegen are representative of prod. **One image**, built `--platform=linux/arm64` (Dockerfile), runs both places; the ECS task pins `runtimePlatform.cpuArchitecture = ARM64` (`infra/aws/pulumi/platform/ecs.ts`).
- **Two parities, treated oppositely.**
  - *Behavioral* parity (same code → same decisions) is **maximized** and is verifiable via record→replay (ADR-0003). Shared ISA removes one more divergence surface.
  - *Jitter* parity is **not pursued** on the Mac. The dev box is a different machine — Docker Desktop VM, no core pinning, no `isolcpus`/`nohz_full`. The jitter budget ([CONVENTIONS](./CONVENTIONS.md) §5.7) is measured **only** on a target-class Linux box / the AWS instance family, never on the laptop.
- **Telemetry path parity.** One emit, no code fork, in both environments:
  - *Metrics* stay on the Prometheus scrape endpoint. Local: Prometheus scrapes `/metrics`. AWS: the ADOT collector's prometheus-receiver scrapes the same endpoint → AMP. Identical emission.
  - *Traces* go via the `vitals` OTLP seam (tracing spans → OTLP → ADOT collector), toggled at runtime by `OTEL_EXPORTER_OTLP_ENDPOINT` — no build feature, one binary both places. Local: ADOT → Tempo. AWS: ADOT → X-Ray / AMP.
  - The **ADOT collector is the unifying component**, present in both. Local compose mirrors the ECS task (navier + ADOT sidecar).
- **One config/secrets contract.** Same image, same env/TOML contract; only the *source* differs — `.env` locally vs SSM / Secrets Manager in AWS (`infra/aws/pulumi/platform/ssm.ts`).

### Rationale

Maximizing local↔prod parity is the whole point: an arm64 Mac is strictly closer to a Graviton target than an x86 box would be, so dev codegen, behavior, and trace/metric shapes all match what ships. Graviton's price/perf makes arm64 the right cloud target independently. Splitting the two parities is honest about what a laptop can and cannot reproduce: behavior is deterministic and portable; tail latency is a property of the *box* (pinning, kernel tuning, NIC) and is meaningless to measure on a Docker Desktop VM. Routing both metrics and traces through one ADOT collector in both environments keeps a single instrumentation surface (ADR-0007's `otlp` seam) rather than a cloud-native fork.

### Consequences

- CI/build and local dev produce arm64 images; `docker buildx --platform linux/arm64` is the canonical build. x86 buildability is retained but is not the target.
- The jitter budget is a regression gate **on the target box only** ([CONVENTIONS](./CONVENTIONS.md) §5.7, [RUNTIME](./RUNTIME.md) §9). Laptop numbers are diagnostic, never a gate.
- Local compose carries an ADOT collector + Tempo so the trace pipeline mirrors AWS; metrics remain scraped in both ([OBSERVABILITY](./OBSERVABILITY.md) §1, §6).
- The `vitals` OTLP seam is implemented (traces), runtime-toggled by `OTEL_EXPORTER_OTLP_ENDPOINT` rather than a cargo feature — `opentelemetry`/`tonic` are now unconditional vitals deps (`hyper`/`tower` were already present via `reqwest`); the cloud lift is a config/exporter swap, not a re-instrumentation (ADR-0007).
- Any native dependency must build for arm64 (no x86-only crates on the live path).

### Alternatives considered

- **x86 cloud + arm64 Mac (cross-arch).** Rejected: adds an ISA divergence surface between dev and prod for no benefit; forfeits Graviton price/perf.
- **x86 everywhere (x86 Mac / Rosetta builds).** Rejected: emulated builds are slow and unrepresentative; arm64-native dev is closer to a Graviton target.
- **Chase jitter parity on the laptop.** Rejected: the Docker Desktop VM and an unpinned, untuned consumer box cannot reproduce target tail latency; pretending otherwise produces a misleading gate.
- **Cloud-native telemetry (CloudWatch SDK) distinct from local.** Rejected (as in ADR-0007): a second instrumentation surface to drift; the ADOT collector unifies both.

---

## Open questions

Deliberately deferred. Items marked **TODO-VERIFY** are unverified external facts to confirm against the live Hyperliquid Python SDK / docs before the relevant code is written (per ADR-0004).

### Parameters & policy (to calibrate / set in research and risk docs)

- **Risk limits.** Concrete per-instrument and portfolio position/inventory caps, notional and leverage caps, drawdown thresholds, and kill-switch trigger levels — TBD in [./RISK.md](./RISK.md).
- **Capital allocation.** Total deployed capital and its per-instrument / per-strategy split under the shared budget (ADR-0002, ADR-0005) — TBD.
- **Alt-perp selection & review cadence.** The actual curated alt list beyond BTC/ETH/SOL, the liquidity/turnover thresholds that gate entry, and the review interval — TBD in [./RISK.md](./RISK.md) / [./MARKETS.md](./RISK.md).
- **Strategy parameters.** `γ, σ, A, κ` (AS/GLFT), carry weighting and funding horizon, OFI/lead-lag betas and horizons — calibrated in [./RESEARCH.md](./RESEARCH.md) with walk-forward validation.
- **Jitter-budget numbers.** The p50/p99/p999 hot-loop targets are order-of-magnitude until measured on the target box (consumer metal now, `ap-northeast-1` AWS later); finalize as a regression gate in [./RUNTIME.md](./RUNTIME.md).

### Implementation choices not yet locked

- **SPSC ring crate final pick.** Disruptor-style is decided; the concrete crate (hand-rolled disruptor vs `rtrb` for a single clean stage) is not finalized — confirm against the measured hand-off cost on the target box (ADR-0001).
- **Engine clock backend.** `quanta` (TSC, cross-platform) is the default; `minstant` only if Linux-x86 _and_ profiled-justified (ADR-0001).
- **WS library.** `tokio-tungstenite` by default; switch to `fastwebsockets` only if framing CPU profiles hot.
- **Multi-agent fan-out.** Whether to spread quoting across multiple agent wallets / sub-accounts to widen the 100-nonce window and multiply rate-limit/open-order budgets — design TBD in [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).

### External facts to confirm (TODO-VERIFY against the live HL Python SDK / docs)

- **Exact wire fields & EIP-712 types** for `updateLeverage`, `createSubAccount`, `approveAgent`, and the L1 phantom-agent vs user-signed schemes — TODO-VERIFY.
- **Base maker fee sign** (rebate vs fee) and the current fee schedule used by the sim's fill/fee model — TODO-VERIFY.
- **Margin-tier tables** per instrument (maintenance margin, max leverage) loaded from `meta`/asset-ctx — TODO-VERIFY.
- **L4 / queue-position data availability.** L4 is not in the first-party HL API (L2 + own `orderUpdates` only); queue-position-aware features stay deferred behind an optional third-party / self-run-node feed — TODO-VERIFY feasibility.
- **Funding formula constants** (`±0.0005` clamp, 4%/hr cap, oracle-price basis, hourly cadence) — TODO-VERIFY against current HL docs.
- **scheduleCancel limits** (≥5 s scheduled-out, max 10 fires/UTC day, ≥5 s between ops) and the WS idle timeout (~60 s server idle; ping ~50 s) — TODO-VERIFY.

---

_See also:_ [../GLOSSARY.md](./GLOSSARY.md) · [./ARCHITECTURE.md](./ARCHITECTURE.md) · [./RUNTIME.md](./RUNTIME.md) · [./FRAMEWORK.md](./strategy/FRAMEWORK.md) · [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md) · [./HYPERLIQUID.md](./venue/HYPERLIQUID.md) · [./RISK.md](./RISK.md) · [./RESEARCH.md](./RESEARCH.md) · [./OBSERVABILITY.md](./OBSERVABILITY.md) · [../infra/aws/README.md](../infra/aws/README.md)
