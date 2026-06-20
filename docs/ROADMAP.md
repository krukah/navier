# Roadmap

Implementation sequencing for navier after the docs-first pass. This is a phased plan with **explicit go/no-go gates**: a phase does not start until the prior phase's gate is green. Dates are relative to phases, never calendar — the gate is the clock.

The ordering is deliberate and non-negotiable in shape: **read-only connectivity and recording before any simulator; a simulator with proven parity before any order ever leaves the box; testnet full-loop before mainnet; majors at tiny size before alts and the secondary strategies.** We earn the right to send orders by first proving we can faithfully observe, record, and replay the market. This sequencing is the operational expression of the parity invariant (ADR-0003) and the defense-in-depth posture (see [Risk](./RISK.md)).

Framing, restated so it governs every gate below: the venue is reached over WebSocket/REST across the public internet / AWS, so RTT to the matching engine dominates the wire. navier's edge is **determinism, low jitter, reliability, and headroom** — never be the bottleneck inside our own box, never stall through a volatility spike, reconnect flawlessly, keep tail latency tight. None of the gates reward shaving nanoseconds off framing; they reward never blowing out a tail, never losing reconciliation, never quoting blind. See [Runtime](./RUNTIME.md) and the [Glossary](./GLOSSARY.md) jitter-budget entry.

Crate names, terminology, and the runtime model are used verbatim from the [Design canon](./DECISIONS.md). The dependency DAG (rooted at `base`, venue-agnostic above `hyperliquid`) dictates buildout order within every phase; see [Crates](./ARCHITECTURE.md).

---

## Phase map at a glance

| Phase | Theme                                 | Orders to venue? | Capital at risk     | Primary crates landed                                                                                   |
| ----- | ------------------------------------- | ---------------- | ------------------- | ------------------------------------------------------------------------------------------------------- |
| **0** | Foundation: docs + workspace skeleton | No               | None                | `base`, `venue` (traits), skeletons of all                                                |
| **1** | Connectivity + recorder (read-only)   | **No**           | None                | `hyperliquid` (read path), `book`, `record`                                        |
| **2** | Simulator + research parity           | No               | None                | `signal`, `sim`, parity harness                                                           |
| **3** | Paper / testnet full loop             | Testnet only     | None (testnet)      | `strategy` (MM), `risk`, `oms`, `engine`, `hyperliquid` (write path) |
| **4** | Live on majors, tiny size             | **Mainnet**      | Minimal (capped)    | Hardening; no new crates                                                                                |
| **5** | Alts + CARRY + PREDICTION + scale     | Mainnet          | Scaled under limits | `strategy` (carry, prediction); universe expansion                                               |

Each phase below: **Goal → Deliverables → Gate**. The gate is what must be objectively true to advance; if a gate is amber, you stay in the phase.

---

## Phase 0 — Foundation

**Goal.** Lock the design and stand up a compiling workspace skeleton that encodes the canon's structure at the type and crate-boundary level. Nothing trades, nothing connects; this phase exists to make the subsequent phases mechanical rather than exploratory.

**Deliverables.**

- The complete doc set (this document is part of it): [CLAUDE](../CLAUDE.md), [README](../README.md), [DECISIONS](./DECISIONS.md) (the canon), [GLOSSARY](./GLOSSARY.md), [ARCHITECTURE](./ARCHITECTURE.md) (crate map + DAG), [RUNTIME](./RUNTIME.md), [CONVENTIONS](./CONVENTIONS.md), [SIGNALS](./SIGNALS.md), [FRAMEWORK](./strategy/FRAMEWORK.md), [ALLOCATOR](./strategy/ALLOCATOR.md), [MARKET_MAKING](./strategy/MARKET_MAKING.md), [FUNDING_CARRY](./strategy/FUNDING_CARRY.md), [PREDICTION](./strategy/PREDICTION.md), [HYPERLIQUID](./venue/HYPERLIQUID.md), [OMS](./OMS.md), [RISK](./RISK.md), [RESEARCH](./RESEARCH.md) (recorder format · simulator · parity harness), and [ROADMAP](./ROADMAP.md).
- A Cargo workspace (edition 2024), one crate per the [crate map](./ARCHITECTURE.md), directory name == crate name. Every crate compiles as an empty-or-stub shell.
- `base` first-pass domain vocabulary as real (not sketch) types where the shape is settled: `Price` / `Qty` / `Notional` fixed-point newtypes, `Side`, `AssetId` / `Instrument` metadata carrier, `Cloid` / `Oid`, monotonic + wall timestamp types, and the injectable `Clock` trait. Newtypes carry the tick/lot/`MAX_DECIMALS=6`/`$10` min-notional invariants as constructors even if some validation is stubbed.
- `venue` trait surface as **SKETCH-grade but compiling**: `MarketDataSource`, `ExecutionSink`, `AccountState`, and the normalized `MarketEvent` / command DTOs in `base` vocabulary.
- CI scaffolding: `cargo fmt` + `clippy` clean, `-D warnings`, and an architecture/dependency-direction check (cargo-deny or a layering test) that fails if any library crate gains a `hyperliquid` edge or if the DAG acquires a cycle.

**Sketch (illustrative, not binding — ADR-0004) — the venue seam everything else programs against:**

```rust
// venue — the only thing the engine/sim know about "a venue".
pub trait MarketDataSource {
    /// Normalized, base-typed events: L2 snapshot/diff, BBO, trade,
    /// funding/asset-ctx, and our own fill/order-update loopback.
    fn poll(&mut self, out: &mut MarketEventBuf);
}
pub trait ExecutionSink {
    /// Consumes OrderPlans; concrete impl serializes/signs/sends (HL) or simulates.
    fn submit(&mut self, plan: &OrderPlan);
}
pub trait AccountState { /* positions, balances, resting orders, leverage */ }
```

**Gate 0 → 1 (go/no-go).**

1. Workspace builds clean; `fmt`/`clippy`/`-D warnings` green in CI.
2. Dependency-direction check enforced and passing (acyclic DAG; no library crate depends on `hyperliquid`; engine/sim depend only on `venue` for venue access).
3. The doc set is internally consistent against the canon — crate names, terminology, runtime model match verbatim. No open contradiction between docs.
4. `base` newtype constructors reject obviously invalid prices/sizes (tick/lot/min-notional) in unit tests, even where deeper validation is stubbed.

---

## Phase 1 — Connectivity + recorder (read-only)

**Goal.** Connect to Hyperliquid, subscribe to the market-data and user channels, reconstruct the book in-place, and **record everything to the versioned on-disk format — with zero order-sending capability in the binary.** This is the observe-only phase: we prove we can ingest and faithfully persist the venue's view of the world. The write path of `hyperliquid` is not built yet; there is physically no code path that signs or sends an action.

**Deliverables.**

- `hyperliquid` **read path**: WS reader tasks on the tokio control plane for `l2Book`, `bbo`, `trades`, `activeAssetCtx`, and the user channels (`orderUpdates`, `userFills`, `userEvents`); REST `info` queries (`meta`, `clearinghouseState`, `openOrders`) for state seeding. Parsing with `sonic-rs` using borrowed/zero-copy fields, partial/lazy parse of large book frames. Normalization to `base` `MarketEvent`s.
- The ingress SPSC ring wired end-to-end: control-plane producers → a (trivial, this phase) engine consumer that drives `book` reconstruction. No egress ring consumer that can act; the egress side is absent or a no-op sink.
- `book`: in-place, allocation-free L2 reconstruction from `isSnapshot` + diffs and BBO; depth / imbalance / microprice / top-of-book accessors. Validated against `bbo` and against periodic full snapshots.
- `record`: the versioned, self-describing format capturing L2 snapshots+diffs, BBO, trades, funding/asset-ctx, and our own order/fill events, each stamped with **monotonic + wall + venue** timestamps. The recorder drains off the control plane / a dedicated low-priority thread and **must not perturb the hot path**.
- Control-plane reliability primitives, exercised read-only: WS ping (~50s; 60s server idle timeout), and the reconnect/resync supervisor that re-subscribes and re-seeds from `isSnapshot` acks + `info` queries on every (re)connect. (`scheduleCancel` and the liveness dead-man's-switch are armed-and-tested here as orchestration even though there are no orders to cancel — we want the reconnect/resync machinery proven before it ever guards capital.)
- Universe loading: parse and validate the config-driven universe against the HL `meta` universe at startup — `szDecimals`, tick/lot, `MAX_DECIMALS=6` price rounding, `$10` min-notional, asset index. See [Markets](./RISK.md).
- The `research` crate reads the recorded format and reproduces BBO/microprice from the recording — the first, weak parity check (the byte-level format anchor: `sim/tests/reference_journal.rs`).
- **Observability foundation** (`vitals`, CONVENTIONS §5 / [Observability](./OBSERVABILITY.md)): structured `tracing` logs + the `metrics`→Prometheus scrape endpoint, plus the hot-path-safe `IterSample`→HDR drain (RUNTIME §10) — all exercised read-only by `tape`/`record`. A local docker-compose stack (Prometheus + Grafana + Loki) ships the jitter and connectivity/feed dashboards as code; live P&L/inventory dashboards wait for Phase 4.

**Gate 1 → 2 (go/no-go).**

1. **Book fidelity.** Reconstructed top-of-book matches the venue `bbo` stream within tolerance over a long continuous session across all majors; periodic re-seed from full snapshots shows no cumulative drift. Mismatch rate below an agreed threshold (define in [Book](./ARCHITECTURE.md)).
2. **Reconnect/resync correctness.** Forced disconnects (kill the socket repeatedly, including mid-snapshot) always recover to a correct book and correct seeded account state, with no silent gaps in the recording. Resync re-seeds from `clearinghouseState` / `openOrders` deterministically.
3. **Recording is lossless and self-describing.** A recorded session round-trips: the `research` crate reconstructs BBO and microprice from the file and they agree with the live Rust values within tolerance. Format carries monotonic+wall+venue timestamps on every event and a version header.
4. **No hot-path perturbation from recording.** Ingest+book hot-loop tail latency is unchanged with the recorder on vs off (recorder confined to control plane / low-priority drain). Measured on the dev box; see jitter-budget note below.
5. **No write path exists.** Code review + a build-level check confirm the binary cannot sign or send an exchange action. (This is a hard gate, not a courtesy.)

---

## Phase 2 — Simulator + research parity

**Goal.** Build the event-driven simulator and the signal substrate, then **prove parity**: signals/intents computed live equal those computed by replaying the recording through the _same_ `signal` / `strategy` code paths. The `research` crate calibrates over that same recorded output (one Rust definition, no reimplementation). This is the phase that makes every later backtest trustworthy. Still no orders, still no capital.

**Deliverables.**

- `signal`: the `FeatureSnapshot` and the full feature set — microprice (Stoikov), order-book imbalance, multi-level OFI (Cont–Kukanov–Stoikov), signed trade-flow/CVD, VPIN-style toxicity, funding/carry context, cross-venue/spot lead-lag. Allocation-free on the hot path; definitions are the parity contract. See [Signals](./SIGNALS.md).
- `sim`: an in-memory `venue` implementation backed by recorded (or synthetic) data and driven by an **injected virtual `Clock`**, replaying events through the real engine wiring where possible. Models fills, fees (maker rebate / taker), funding accrual on the oracle price, and latency.
- The **replay parity harness** as a first-class CI artifact: replay a recorded session and assert that `FeatureSnapshot`s — and, once MM exists in Phase 3, `QuoteIntent`s — match between the live recording and the sim replay, bit-for-bit where types are deterministic and within explicit tolerance where float math is involved.
- The `research` crate matured: `navier-research` calibrates over the recorded format, reading each signal's **recorded Rust output** rather than reimplementing it — one definition, no drift surface (ADR-0003).
- Canonical formulas locked in code and docs, including:
  - Microprice (quote-centering anchor): `P_micro = mid + g(imbalance, spread)`.
  - OFI linear price response: `ΔP ≈ β · OFI`, with `β ≈ 1/(2·depth)`.
  - HL funding (hourly, on **oracle** price): `payment = size · oracle_px · rate`, `F = avg_premium + clamp(interest − premium, ±0.0005)`, capped 4%/hr.

**Gate 2 → 3 (go/no-go).**

1. **Parity passes in CI.** The replay harness shows live-recorded `FeatureSnapshot`s equal sim-replay `FeatureSnapshot`s (exact for integer/fixed-point fields; within documented tolerance for float signals) across multiple recorded sessions covering quiet and volatile regimes.
2. **Rust ↔ Python signal agreement.** Every signal that exists in both Rust and Python agrees on recorded data within documented tolerance; every Rust-only hot-path signal is recorded and consumed (not reimplemented) by Python.
3. **Determinism.** Same recorded input → same `FeatureSnapshot` sequence on repeated runs; virtual clock fully drives sim time with no wall-clock leakage into decisions.
4. **Sim economics are honest.** Fee model (maker rebate/taker), funding accrual on oracle price, and a latency model are present and unit-tested against hand-worked examples; the sim does not assume optimistic fills.

---

## Phase 3 — Paper / testnet full loop

**Goal.** Close the loop end-to-end against **testnet**: strategy (MM only) → Allocator → risk → OMS diff → `OrderPlan` → signed action over the write path → fills loop back through ingress → reconcile. Prove the engine spins the full `book→signal→strategy→allocator→risk→oms→plan` pipeline on the pinned hot path, that the OMS reconciles believed vs venue state correctly, and that risk and the dead-man's switch actually fire. No mainnet capital.

**Deliverables.**

- `strategy`: the `Strategy` trait, the `IntentBuf` / `QuoteIntent` types, the deterministic **Portfolio/Allocator**, and **MM as strategy #1** — a microprice-centered quote ladder under the AS/GLFT reservation-price + inventory-skew law. CARRY and PREDICTION are _not_ enabled this phase; MM runs alone so the loop is auditable. See [Framework](./strategy/FRAMEWORK.md) and [Market making](./strategy/MARKET_MAKING.md).
  - AS reservation: `r = microprice − q · γ · σ² · (T − t)`.
  - GLFT infinite-horizon variant (preferred for an always-on MM): time-stationary half-spread `c₁ + 0.5 · σ · c₂`, inventory skew `σ · c₂` per unit.
- `risk`: pre-trade checks on the composed target book — position/inventory limits, notional/leverage caps, drawdown and kill switches, connectivity-state machine — able to clamp/scale/veto and trigger emergency shutdown. Runs in the hot loop after composition, before OMS diffing. See [Risk](./RISK.md).
- `oms`: the order-lifecycle state machine keyed by `Cloid`/`Oid`; diffs the risk-approved target book into a minimal `OrderPlan` (place/cancel/`batchModify`/`cancelByCloid`); throttle + nonce/rate-limit budget; reconciliation against `orderUpdates`/`userFills` and on reconnect (corrections loop back through the ingress ring). See [OMS](./OMS.md).
- `engine`: spawns and pins the busy-spin engine thread(s), owns the spin-loop wiring + the **egress ring** (now live) + the `Clock` + backpressure + graceful/emergency shutdown, and wires the full tokio control plane (action sender, liveness/`scheduleCancel`, reconnect/resync supervisor, rate-limit governor, telemetry). Programs against `venue` only.
- `hyperliquid` **write path**: msgpack action hashing, EIP-712 / phantom-agent signing with an **agent wallet**, nonce management (strictly-increasing ms, bump-on-collision, respect the 100-nonce window), WS `post` send (REST `/exchange` fallback), Alo maker-only quoting, STP `expire maker`, `batchModify` requote, `scheduleCancel` arm/refresh. **All wire fields and EIP-712 schemes verified against the live Python SDK before sending the first testnet action** (see Open questions / TODO-VERIFY).
- `app` composition root: injects `hyperliquid` into `engine`, wires config (universe, per-instrument params, core pinning/isolation flags, agent-wallet credentials), CLI, and process lifecycle for live / recorder / replay binaries.
- A parity extension: the Phase-2 harness now also asserts **`QuoteIntent` parity** (live recording vs sim replay) for the MM strategy.

**Gate 3 → 4 (go/no-go).**

1. **Full-loop correctness on testnet.** Quotes are placed, modified via `batchModify`, and cancelled as intended; fills loop back and the OMS's believed resting state reconciles to the venue's authoritative state (`orderUpdates`/`openOrders`) with zero unexplained divergence over a long session, including across forced reconnects.
2. **Risk and kill switch demonstrably fire.** Inject limit breaches and connectivity loss; confirm risk clamps/vetoes, the connectivity-state machine widens/halts quoting, and emergency shutdown + blanket cancel execute. Confirm the **`scheduleCancel` dead-man's switch actually auto-cancels** all resting orders when the process is killed uncleanly.
3. **Wire correctness.** No rejected actions due to msgpack ordering, hex-casing, trailing-zero, nonce, or rounding errors over a sustained testnet run; min-notional and `MAX_DECIMALS=6` rounding always satisfied.
4. **Rate-limit discipline.** The governor keeps IP weight under budget (1200/min) and respects per-address budget under a realistic requote cadence; `batchModify` batching keeps weight `= 1 + floor(n/40)` as expected.
5. **MM intent parity.** Live-recorded vs sim-replay `QuoteIntent`s match within tolerance, so the testnet behavior is reproducible in sim.
6. **Jitter budget on the dev box.** Hot-loop per-iteration p99 / p999 within the documented headroom targets on consumer metal (with the Sleep/park fallback wait strategy if cores are not isolated); no allocation/syscall/lock in-loop confirmed by profiling. This is a headroom check, not a tick-to-trade claim.

---

## Phase 4 — Live on majors, tiny size

**Goal.** Go live on **mainnet** with MM only, on **BTC/ETH/SOL**, at deliberately tiny size and tight per-instrument caps. The objective is operational hardening under real adverse selection, real funding, and real reconnection storms — not PnL. We are buying confidence in the machine, paying for it in spread and small losses if necessary.

**Deliverables.**

- Hardening, no new crates. Conservative defaults: small `γ`-driven spreads wide enough to survive, tight inventory/notional caps, aggressive connectivity-state widening, low open-order counts.
- Production isolation path validated where applicable: `isolcpus` + `nohz_full` + `rcu_nocbs` + IRQ steering on the eventual AWS box (ap-northeast-1, near HL validators), with app-level pinning + busy-spin; the dev-laptop Sleep/park + unpinned fallback remains behind the feature/config flag. See [Runtime](./RUNTIME.md).
- Live observability **extends the Phase-1 foundation** ([Observability](./OBSERVABILITY.md)): add the live-trading dashboards — fills, realized/unrealized PnL, inventory, funding accrued, reject rates, rate-limit headroom — on top of the existing connectivity/feed/jitter ones; wire the order-path metrics (OMS reconcile, risk veto/clamp, kill-switch state). Optionally flip the `vitals` `otlp` seam to AWS AMP/AMG (`infra/aws`).
- Continuous recording in production feeding the same parity harness; periodic replay of live sessions to confirm live behavior still reproduces in sim (parity does not rot).
- A written operating runbook: start/stop, emergency kill, expected reconnect behavior, what each kill-switch trigger means, escalation.

**Gate 4 → 5 (go/no-go).**

1. **Reliability over a sustained live window.** No uncontrolled exposure events; every disconnect recovered cleanly with correct resync; the dead-man's switch never had to be the last line (but is confirmed armed throughout). Reject/error rate negligible.
2. **Tail latency holds through volatility.** Live hot-loop p99/p999 stay within budget _through_ measured volatility bursts and reconnection storms — no GC-like pauses, no in-loop allocation/syscall/lock. The system is never its own bottleneck.
3. **Economics intelligible and not pathological.** Realized PnL, fees (maker rebate vs taker), and funding accrual on majors are within the envelope predicted by sim on the same period (parity of _outcomes_, not just signals); adverse-selection losses are bounded by the GLFT/Glosten–Milgrom widening as designed. We do not need to be profitable to pass, but losses must be explained, bounded, and matching the model.
4. **Inventory control works live.** Inventory mean-reverts toward target via skew; no runaway one-sided accumulation through trends; the Almgren–Chriss unwind path behaves when invoked.
5. **Operational confidence.** The runbook has survived at least one real incident (forced or natural) cleanly.

---

## Phase 5 — Alts + CARRY + PREDICTION + scale

**Goal.** Extend the universe to the curated liquid-alt perps and layer in the two remaining first-class strategies (CARRY, PREDICTION), composing them with MM through the Allocator, then scale capital and instrument count under the shared budgets. This is where the three edge theses (ADR-0006) compose: prediction skews MM quotes; carry biases the inventory target the MM mean-reverts toward.

**Deliverables.**

- Universe expansion to the curated liquid-alt set, each onboarded as a **config + validation step** (not code): confirm `szDecimals`, tick/lot, `MAX_DECIMALS=6` rounding, `$10` min-notional, margin table from HL `meta`. Liquidity/turnover admission thresholds and review cadence documented in [Markets](./RISK.md) and [Risk](./RISK.md).
- **CARRY** (`strategy`): tilts `target_inventory` toward the funding-collecting side when the rate justifies the inventory risk, and folds expected/accrued funding into the reservation price — using the **oracle** price for funding and **mark** for margin/liquidation/TPSL, never conflating them. Composes with MM rather than running separate orders. See [Carry](./strategy/FUNDING_CARRY.md).
- **PREDICTION** (`strategy`): multi-level OFI, signed CVD, and cross-venue/spot lead-lag (the leading venue's microprice as exogenous fair-value nudge; lagging-venue stale quotes treated as toxic per Glosten–Milgrom). Primarily skews/sizes the composed quotes; may emit tightly-budgeted taking intents when conviction exceeds taker fee + adverse-selection cost. Horizons sub-second to seconds, betas/horizons calibrated with strict walk-forward validation in research. See [Prediction](./strategy/PREDICTION.md).
- External market-data feeds for the leading venue(s) added to the recorder and sim so cross-venue lead-lag is captured for parity (the recorder/sim must see what PREDICTION sees).
- Allocator composition under load: per-strategy `target_inventory` netted into one desired exposure; `QuoteIntent`s merged/deduped (opposing intents net, consistent with STP `expire maker`); shared capital, leverage, and rate-limit/open-order budgets allocated per instrument; one shared resting-order set per instrument.
- A calibration pipeline in research producing `γ`, `σ`, `A`, `κ` (MM), funding horizon/weighting (CARRY), and OFI/lead-lag betas/horizons (PREDICTION), fed back into Rust params; walk-forward validated.
- Multi-agent / sub-account quoting if rate-limit / open-order / nonce-window budgets become the binding constraint (widen the 100-nonce window, multiply budgets via `approveAgent`).

**Gate (Phase 5 is iterative; each capability has its own admission gate).**

- **Each new strategy must demonstrate parity and additivity before enablement at size.** Enable CARRY (then PREDICTION) first in sim, then on testnet, then live tiny — same staged path as MM. Replay-parity (signals _and_ intents) must pass before any live enablement.
- **Composition must not regress MM.** With CARRY/PREDICTION composed in, the Allocator's net target book is auditable and the combined live behavior reproduces in sim; MM's risk envelope is not silently widened by composition.
- **Each new alt must pass onboarding validation** (config + `meta` validation + liquidity/turnover threshold) before quoting, and gets the tiny-size live treatment before scaling.
- **Scaling is gated on headroom, not on PnL.** Capital, instrument count, and quote cadence scale only while jitter budget, rate-limit headroom, and reconciliation correctness all hold. Any breach of the Phase-4 tail-latency or reliability gates on the larger universe halts scaling.

There is no terminal "done" gate; Phase 5 is the steady-state operating regime — calibrate, review the alt universe on cadence, add edges that prove out in sim-then-live, and keep parity green.

---

## Open questions

Deliberately deferred decisions and parameters, and external facts to confirm before the dependent phase. Items marked **TODO-VERIFY** are unverified external facts that must be checked against the live Hyperliquid Python SDK / docs before the implementation that depends on them.

- **TODO-VERIFY (gates Phase 3 write path):** Exact wire fields and the two EIP-712 schemes (L1 phantom-agent vs user-signed) for every action we send — `order`/`batchModify`/`cancel`/`cancelByCloid`, `scheduleCancel`, `updateLeverage`, `createSubAccount`, `approveAgent` — including msgpack field ordering, lowercase-hex addressing, and trailing-zero stripping on `px`/`sz`. Verify against the live Python SDK before the first testnet action.
- **TODO-VERIFY (gates Phase 4 economics gate):** The base maker fee **sign** (rebate vs fee) and current maker/taker schedule; the sim fee model and the Phase-4 economics gate depend on getting this exactly right.
- **TODO-VERIFY (gates Phase 5 onboarding):** Per-instrument **margin-tier tables** and leverage caps for the curated alt set, pulled/validated from HL `meta`/`assetCtx`.
- **TODO-VERIFY:** Whether any L4 / queue-position-aware feed is available (first-party API is L2 + own `orderUpdates` only). Queue-position-aware features remain deferred behind an optional third-party / self-run-node feed; confirm before designing any such signal. See [Book](./ARCHITECTURE.md).
- **TODO-VERIFY:** Rate-limit specifics under real load — IP weight 1200/min and the per-address budget, `batchModify` weight `1 + floor(n/40)`, `scheduleCancel` constraints (≥5s out, max 10 fires/UTC day, ≥5s between ops). Confirm current values; they drive the Phase-3 rate-limit gate and the Phase-5 scaling gate.
- **Deferred — concrete jitter-budget numbers.** The p50/p99/p999 targets are headroom/regression gates to be **measured on the target box** (consumer metal now, ap-northeast-1 AWS later) and recalibrated — not fixed here. The number is whatever the box reproducibly delivers under load, used as a regression gate. See [Runtime](./RUNTIME.md).
- **Deferred — book-fidelity and parity tolerances.** The exact mismatch threshold for Gate 1 book fidelity and the float tolerances for Gate 2/3 signal/intent parity are to be set in [Book](./ARCHITECTURE.md), [Signals](./SIGNALS.md), and [Parity](./RESEARCH.md) when the harness exists.
- **Deferred — strategy parameters.** `γ`, `σ`, `A`, `κ` (MM/AS-GLFT); funding horizon and carry weighting (CARRY); OFI/lead-lag betas and horizons (PREDICTION). Calibrated in research (Phase 5 pipeline), walk-forward validated, injected — not hard-coded. See [Market making](./strategy/MARKET_MAKING.md), [Carry](./strategy/FUNDING_CARRY.md), [Prediction](./strategy/PREDICTION.md).
- **Deferred — alt universe membership.** Liquidity/turnover admission thresholds and the review cadence for adding/dropping alt perps. Documented in [Markets](./RISK.md) and [Risk](./RISK.md); the concrete list is config-driven and reviewed, not fixed in this doc.
- **Deferred — cross-venue feed selection.** Which leading venue(s) feed PREDICTION's lead-lag, and the recorder/sim capture format for those external feeds (required for Phase 5 parity).
- **Deferred — multi-agent / sub-account topology.** Whether and how to spread quoting across multiple agent wallets / sub-accounts to multiply rate-limit/open-order budgets and widen the nonce window; decided in Phase 5 only if budgets become binding.
- **Deferred — testnet ↔ mainnet behavioral deltas.** Any liquidity/fee/funding differences on testnet that make the Phase-3 gate non-representative of mainnet; to be characterized during Phase 3.
