# Strategy & Signal Framework

> Canon: see [ADR-0002](../DECISIONS.md#adr-0002) (strategies first-class, distinct, composable), [ADR-0006](../DECISIONS.md#adr-0006) (the three edge theses), and [ADR-0003](../DECISIONS.md#adr-0003) (live/sim/research parity). Terminology is defined once in [../../GLOSSARY.md](../GLOSSARY.md) and used verbatim here. This document is a **spec**, not implementation; every Rust block is a **SKETCH** — illustrative shape, not compiled, not binding at field level (per [ADR-0004](../DECISIONS.md#adr-0004)).

This is the heart of the system. Everything else — the [runtime](../RUNTIME.md), the [venue layer](../venue/HYPERLIQUID.md), the [OMS](../OMS.md) — exists to deliver a clean `FeatureSnapshot` to strategies and to faithfully execute the composed quotes that come back. This document specifies the contract: how signals are computed once and shared, how strategies consume them as pure functions, how distinct strategies stay self-contained yet compose into one set of resting orders per instrument, and how the whole thing is parameterized and hot-reloaded.

## 0. The compositional thesis (why this shape)

The instinct comes from game solvers: a solver is not a monolith, it is a small set of orthogonal, composable pieces — an abstraction that buckets infosets, a regret-minimizing update that is a pure function of `(infoset, strategy profile)`, a tree walk that composes those updates, a clean separation between the _thing being computed_ and the _machinery doing the computing_. CFR works because the per-node update is local, pure, and identical whether you run it in a unit test, a Monte Carlo rollout, or the full external-sampling solve. Parity across those contexts is not an afterthought; it is the reason you can trust the solver at all.

navier is built on the same instinct, transposed to market making:

- **Signals are the abstraction layer** — composable, cacheable, pure-ish functions over the book/trade/funding streams that bucket raw microstructure into a compact, shared fair-value-and-feature view ([§2](#2-the-signal-substrate)). Every strategy reads the _same_ abstraction. No strategy recomputes microprice; no two strategies disagree about fair value.
- **A `Strategy` is the local update rule** — a pure function of `(FeatureSnapshot, InventoryView, Params) → QuoteIntent`s ([§3](#3-the-strategy-trait)). Like a CFR node update, it is identical in live, sim, and research, and that identity is the thing that makes a backtest believable ([ADR-0003](../DECISIONS.md#adr-0003)).
- **The Allocator is the composition operator** — the deterministic fold that takes N strategies' intents and produces one net target book per instrument ([§4](#4-composition-the-allocator)). It is the analogue of the tree walk that composes per-node regrets into a coherent profile: the strategies do not know about each other; composition happens once, in one documented place.

The payoff is the same payoff CFR gets from purity: testability in isolation, reproducibility across contexts, and the ability to add a strategy (or a signal) without touching the others or the execution machinery. MM is strategy #1; CARRY and PREDICTION are peers ([ADR-0006](../DECISIONS.md#adr-0006)). They are _genuinely distinct_ in objective — spread under inventory risk, funding basis, short-horizon edge — yet they all reduce to "desired exposure + desired quotes around a fair value," which is exactly why they compose.

## 1. Data flow (where the framework sits in the hot loop)

The framework owns steps 3–6 of the engine spin loop (the full loop is specified in [../RUNTIME.md](../RUNTIME.md#3-the-engine-spin-loop)). Each iteration, on the core-pinned busy-spin engine thread, allocation-free in steady state:

```
ingress ring ──▶ [1] apply MarketEvents to book        (navier-book)
                 [2] recompute affected signals          (navier-signal) ──┐
                 [3] update InventoryView from own fills  (navier-oms loopback) │
                                                                              ▼
                 [4] for each enabled Strategy:  on_features(&snap, &inv, &mut buf)   ◀── FeatureSnapshot
                       MM ─▶ QuoteIntents     (navier-strategy)
                       CARRY ─▶ QuoteIntents
                       PREDICTION ─▶ QuoteIntents
                                                                              │
                 [5] Allocator.compose(intents) ─▶ one net target book/instr  │  (navier-strategy)
                                                                              ▼
                 [6] risk.check(target)  ─clamp/scale/veto─▶  approved target  (navier-risk)
                 [7] oms.diff(approved)  ─▶  OrderPlan                          (navier-oms)
egress ring ◀────────────────────────────────────────────────────────────────┘
```

Three hard rules the framework lives under, inherited from the canon ([conventions](../DECISIONS.md#conventions)):

1. **Strategies are pure and reach nothing.** A `Strategy` sees a read-only `FeatureSnapshot`, a read-only `InventoryView`, and its own `Params`. It cannot touch the venue, the OMS, [navier-risk](../ARCHITECTURE.md), or another strategy. It emits `QuoteIntent`s, never wire actions. This is what makes it a CFR-style local rule.
2. **Allocation-free in the loop.** Strategies write into a reused `IntentBuf`; the `FeatureSnapshot` borrows engine buffers; the Allocator works in pre-sized scratch. `smallvec` for bounded inline collections, a `bumpalo` arena bulk-reset each tick for transients. No global allocator hits inside steps 3–6.
3. **Float in, newtype out.** Signal and strategy math may use `f64` internally; every value that leaves a strategy as a `QuoteIntent` price/size is converted to a tick/lot-valid [navier-core](../ARCHITECTURE.md) `Price`/`Qty` newtype, which enforces HL rounding (≤5 sig figs **and** ≤ `MAX_DECIMALS−szDecimals` decimals, `MAX_DECIMALS=6` for perps) and the $10 min-notional at the type level. See [../HYPERLIQUID.md](../venue/HYPERLIQUID.md#price-rounding).

## 2. The signal substrate

A single shared substrate ([navier-signal](../ARCHITECTURE.md)) computes every feature **once per affected event** into an immutable `FeatureSnapshot`, so all strategies see one consistent fair value and feature set. This is the parity contract ([ADR-0003](../DECISIONS.md#adr-0003)): a signal's definition is identical in live Rust and in the Python/Polars research that reads recorded data. Full signal mathematics live in [../SIGNALS.md](../SIGNALS.md); this section specifies how signals behave _as a substrate_ — composable, cacheable, pure-ish — and what the framework guarantees about them.

### 2.1 Signals as composable, cacheable, pure-ish functions

A signal is conceptually `fn(stream state) -> value`, but the streams are high-rate and the engine is allocation- and syscall-free, so signals are realized as **incrementally-updated accumulators** with a pure _read_ and an impure-but-local _update_:

- **Pure read.** Reading a signal's current value out of the `FeatureSnapshot` is a pure projection of substrate state. Two reads in the same tick return the same value; strategies cannot perturb it.
- **Local update.** `update(&mut self, event)` folds one `MarketEvent` into the accumulator. It is "pure-ish": deterministic in `(prior state, event)`, no I/O, no clock except the injectable engine `Clock`, no allocation. Given the same event stream from the same seed state it produces the same trajectory — the property the [navier-sim](../ARCHITECTURE.md) parity harness asserts.
- **Cacheable / memoized within a tick.** A derived signal (e.g. microprice) is computed once when its inputs change and cached for the rest of the tick. Strategies that all want microprice pay for it once. This is the same memoization discipline as caching infoset abstractions in a solver: compute the bucket once, read it many times.
- **Composable.** Signals form a small DAG: `imbalance` and `spread` feed `microprice`; per-level OFI feeds aggregate OFI; trades feed CVD and VPIN; funding/asset-ctx feeds the carry context. The substrate recomputes only the sub-DAG touched by the current event batch (dirty-flag propagation), never the whole set.

### 2.2 The feature set (canonical, shared)

| Signal                       | What it is                                                                                                  | Primary consumer                      | Reference                                                                        |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------- | -------------------------------------------------------------------------------- |
| **Microprice** `P^micro`     | Stoikov imbalance/spread-adjusted martingale fair value; the canonical quote-centering anchor (not raw mid) | all                                   | [GLOSSARY](../GLOSSARY.md#microprice), [../SIGNALS.md](../SIGNALS.md#microprice) |
| **Order-book imbalance** `I` | best-level (and multi-level) size imbalance                                                                 | MM, PREDICTION                        | [../SIGNALS.md](../SIGNALS.md#imbalance)                                         |
| **Multi-level OFI**          | Cont–Kukanov–Stoikov net best-quote queue flow, extended deeper                                             | PREDICTION (skew), MM (defense)       | [GLOSSARY](../GLOSSARY.md#ofi-order-flow-imbalance)                              |
| **CVD / trade-flow**         | signed cumulative executed volume (buy-initiated − sell-initiated)                                          | PREDICTION                            | [GLOSSARY](../GLOSSARY.md#cvd-cumulative-volume-delta--trade-flow)               |
| **VPIN-style toxicity**      | volume-clock order-flow-toxicity gauge; defensive trigger                                                   | MM, [navier-risk](../ARCHITECTURE.md) | [GLOSSARY](../GLOSSARY.md#vpin--toxicity)                                        |
| **Funding/carry context**    | HL **hourly** rate on the **oracle** price, next-funding time, oracle vs mark                               | CARRY, MM (reservation)               | [GLOSSARY](../GLOSSARY.md#funding-hyperliquid)                                   |
| **Volatility** `σ`           | short-horizon realized vol estimate (drives AS/GLFT spread & skew)                                          | MM, [navier-risk](../ARCHITECTURE.md) | [../SIGNALS.md](../SIGNALS.md#volatility)                                        |
| **Cross-venue lead-lag**     | leading venue's microprice as an exogenous fair-value nudge                                                 | PREDICTION                            | [GLOSSARY](../GLOSSARY.md#lead-lag)                                              |

The microprice is the load-bearing one. Every strategy quotes _around_ it, which is precisely why it must be computed once in the substrate: if MM and PREDICTION disagreed about fair value, composition would be incoherent. The relationship to the naive weighted-mid is exact and worth pinning here:

```
mid     M = (P_bid + P_ask) / 2
spread  S = P_ask - P_bid
imbal   I = V_bid / (V_bid + V_ask)          # best-level sizes
wmid      = I*P_ask + (1-I)*P_bid = M + (I - 1/2)*S
P^micro   = M + g(I, S)                        # g estimated, NOT closed-form (see Open questions)
```

`g(I,S)` is the data-estimated adjustment (Stoikov's Markov-chain limit of `E[M_{t+i} | I, S]`); `wmid` is the analytic first cut. The substrate exposes both so research can compare; live MM centers on `P^micro`. See [../SIGNALS.md](../SIGNALS.md#microprice).

### 2.3 The `FeatureSnapshot` (SKETCH)

```rust
// SKETCH — illustrative shape, not binding (ADR-0004).
// Read-only fair-value/feature view shared by all strategies for ONE engine tick.
// Borrows engine buffers; constructed once per tick, never allocated per-strategy.
pub struct FeatureSnapshot<'a> {
    // keyed/indexed by AssetId; below is the per-instrument view a strategy reads.
    fair: &'a FairValue,        // microprice (anchor), mid, spread
    book: &'a BookFeatures,     // imbalance I (best + multi-level), depth ladders
    flow: &'a FlowFeatures,     // multi-level OFI, signed CVD/trade-flow
    tox:  &'a Toxicity,         // VPIN-style gauge, recent burst flags
    vol:  &'a Volatility,       // short-horizon σ (per horizon)
    fund: &'a FundingCtx,       // HL hourly rate on ORACLE px, next-funding time, oracle vs mark
    lead: &'a LeadLag,          // leading-venue microprice + estimated betas/horizons
    t_engine: EngineInstant,    // monotonic TSC read at tick entry (injectable Clock)
}

impl<'a> FeatureSnapshot<'a> {
    pub fn microprice(&self, a: AssetId) -> Price;     // the quote-centering anchor
    pub fn sigma(&self, a: AssetId, h: Horizon) -> f64;
    pub fn ofi(&self, a: AssetId, levels: u8) -> f64;
    pub fn funding(&self, a: AssetId) -> FundingCtx;   // rate (hourly, oracle px), next ts
    pub fn lead_microprice(&self, a: AssetId) -> Option<Price>;
    // ... pure projections; no &mut self, no interior mutability that strategies can reach.
}
```

A signal that is **Rust-only on the hot path** (an accumulator too hot to reimplement in Python) is _recorded_ so research reads its emitted output rather than reimplementing it — the recorder ([navier-record](../ARCHITECTURE.md)) captures the signal's output stream alongside the raw events. Cross-venue feeds are **external inputs** the recorder and sim must also capture, or parity breaks ([ADR-0006](../DECISIONS.md#adr-0006) consequences). See [../RECORDING.md](../RESEARCH.md).

## 3. The `Strategy` trait

A `Strategy` is a first-class, self-contained, pure implementor of one trait. It maps `(FeatureSnapshot, InventoryView, Params)` to a set of `QuoteIntent`s and a desired exposure. It is the unit you write, test, calibrate, and toggle independently.

### 3.1 The trait (SKETCH)

```rust
// SKETCH — shape and intent only, not binding (ADR-0004).

/// A strategy's desired exposure + quotes, expressed around fair value. NOT an order.
pub struct QuoteIntent {
    pub asset:       AssetId,
    pub side:        Side,
    pub price:       Price,        // tick-valid newtype; centered on FeatureSnapshot fair value
    pub qty:         Qty,          // lot-valid newtype; ≥ $10 notional enforced downstream
    pub maker_only:  bool,         // MM/CARRY: true (Alo). PREDICTION may set false for a take.
    pub reduce_only: bool,
    pub urgency:     Urgency,      // hint for the Allocator/OMS: how hard to chase this level
    pub source:      StrategyId,   // provenance tag for netting, attribution, conflict policy
}

/// Strategies append into a reused buffer — no per-tick allocation.
pub struct IntentBuf { /* pre-sized; cleared, not freed, each tick */ }
impl IntentBuf { pub fn push(&mut self, intent: QuoteIntent); }

pub trait Strategy {
    type Params: Clone;                       // hot-reloadable; see §6

    fn id(&self) -> StrategyId;
    fn enabled(&self) -> bool;                // per-strategy, per-instrument toggle

    /// THE local rule. Pure in (snap, inv, self.params). No I/O, no alloc, no clock
    /// except via snap.t_engine. Writes desired quotes into `out`.
    fn on_features(&mut self, snap: &FeatureSnapshot<'_>, inv: &InventoryView, out: &mut IntentBuf);

    /// Desired signed exposure this strategy wants for an instrument, independent of its
    /// quote ladder. The Allocator sums these into a net target inventory. (e.g. CARRY tilts
    /// toward the side that collects funding; MM targets ~0 or a carry-biased anchor.)
    fn target_inventory(&self, snap: &FeatureSnapshot<'_>, a: AssetId) -> SignedQty;

    /// Optional: reload params atomically between ticks (§6). Default: swap self.params.
    fn reload(&mut self, params: Self::Params);
}
```

`&mut self` exists only so a strategy may carry **internal accumulator state** (e.g. its own EWMA of a private feature, or a hysteresis latch); it must remain deterministic in the event stream, never reach outward, and never allocate in `on_features`. Where a strategy needs no state it is effectively `fn(snap, inv, params) -> intents` — the cleanest case, and the one the parity harness loves.

### 3.2 What "around fair value" means per thesis

The three concrete strategies (full specs: [../MARKET_MAKING.md](./MARKET_MAKING.md), [../CARRY.md](./FUNDING_CARRY.md), [../PREDICTION.md](./PREDICTION.md)) differ only in _how_ they shape intents around the shared `P^micro`:

- **MM** ([../MARKET_MAKING.md](./MARKET_MAKING.md)) emits a quote ladder centered on the inventory-adjusted **reservation price**. Always-on, so the GLFT infinite-horizon law is preferred over finite-horizon AS:

  ```
  AS (finite horizon, reference):  r = P^micro − q·γ·σ²·(T−t)
  GLFT (infinite horizon, used):   half-spread = c1 + ½·σ·c2 ;   skew per unit q = σ·c2
      c1 = (1/γ)·ln(1 + γ/k)
      c2 = sqrt( (γ / (2·A·k)) · (1 + γ/k)^(k/γ + 1) )            # cross-checked vs hftbacktest
      bid depth δ_b(q) = c1 + ½·σ·c2 + q·σ·c2
      ask depth δ_a(q) = c1 + ½·σ·c2 − q·σ·c2
  ```

  with Glosten–Milgrom adverse-selection widening and a VPIN/OFI pull trigger. Quotes `Alo` (`maker_only = true`).

- **CARRY** ([../CARRY.md](./FUNDING_CARRY.md)) primarily tilts `target_inventory` toward the side that collects HL funding when the rate justifies the inventory risk, and folds expected funding into the reservation price so MM holds carry-positive inventory longer and sheds carry-negative inventory faster. HL funding is **hourly on the oracle price**: `payment = size · oracle_px · rate`, `F = avg_premium + clamp(interest − premium, ±0.0005)`, capped 4%/hr — _not_ Binance's 8h/mark convention. CARRY composes with MM rather than running its own orders.
- **PREDICTION** ([../PREDICTION.md](./PREDICTION.md)) skews and sizes the composed quotes from multi-level OFI, signed CVD, and cross-venue lead-lag (the leading venue's microprice as an exogenous nudge; lagging stale quotes are toxic exposure per Glosten–Milgrom). It may emit a tightly-budgeted **taking** intent (`maker_only = false`) only when conviction × expected edge exceeds taker fee + adverse-selection cost.

Note the composition wiring the canon calls out: prediction _skews MM's_ quotes; carry _biases the inventory target_ MM mean-reverts toward. Those interactions are not coded into MM — they emerge in the Allocator from netting `target_inventory` and merging intents around the shared anchor ([§4](#4-composition-the-allocator)).

## 4. Composition: the Allocator

The Allocator (a.k.a. Portfolio) is a first-class, documented, deterministic component in [navier-strategy](../ARCHITECTURE.md). It is the **only** place strategies are combined. It turns N strategies' intents into exactly one venue-facing **target book** per instrument, then hands that to risk → OMS. The detailed policy and edge cases live in [../ALLOCATOR.md](./ALLOCATOR.md); this section specifies the contract and the algorithm shape.

### 4.1 The fold (deterministic, four stages)

```
compose( intents: &IntentBuf, inv: &InventoryView, budgets: &Budgets ) -> TargetBook[per instrument]

  (1) NET INVENTORY
      net_target_q[a] = Σ_s  strategy[s].target_inventory(snap, a)        # signed sum
      reconcile net_target_q[a] against inv.actual_q[a] → desired drift   # what to lean toward

  (2) MERGE QUOTES
      group intents by (asset, side, price-bucket)
      same-side, same-level  → aggregate size (dedupe)
      opposing intents        → NET, do not cross                          # consistent w/ STP "expire maker"
      genuine conflict (same level, incompatible) → resolve by priority/weight policy (§4.2)

  (3) SIZE UNDER SHARED BUDGET
      clamp aggregate size to per-instrument allocation of:
        shared capital, leverage, rate-limit weight, open-order cap        # ONE budget across the universe
      apply desired-drift lean from (1) to the bid/ask size split

  (4) EMIT TARGET BOOK
      one set of maker-only (Alo) quotes per instrument,
      tick/lot-rounded, ≥ $10 notional                                     # navier-core newtypes enforce
```

The defining property: **one shared set of resting orders per instrument regardless of how many strategies contributed.** This is what conserves the rate-limit and open-order budget (HL: IP weight 1200/min; `batchModify` weight `1 + floor(n/40)`), and it is why the OMS later produces a _minimal_ diff rather than three strategies' worth of competing orders. See [../HYPERLIQUID.md](../venue/HYPERLIQUID.md#rate-limits) and [../OMS.md](../OMS.md).

### 4.2 Conflict resolution and where it lives

Two distinct kinds of "conflict," resolved in two distinct places:

- **Intent-level composition conflicts** (two strategies want incompatible things at the same level, or opposing directions) are resolved **in the Allocator** by an explicit, documented priority/weighting policy keyed by `StrategyId` and `Urgency` — deterministic, same inputs → same target book. Opposing intents _net_ (HL STP "expire maker" means an aggressor against our own resting order cancels the resting maker, no fill, no fee — so we never want to place crossing orders against ourselves; netting at compose time is the clean prevention). The policy is a first-class spec artifact, not a heuristic buried in code — see [../ALLOCATOR.md](./ALLOCATOR.md#conflict-policy).
- **Target-vs-reality conflicts** (the composed target violates a position/notional/leverage/drawdown limit, or connectivity is degraded) are resolved **in [navier-risk](../ARCHITECTURE.md)**, which runs _after_ composition and _before_ OMS diffing, and may clamp, scale, or veto the whole target book or trigger emergency shutdown. The Allocator proposes; risk disposes. See [../RISK.md](../RISK.md).

The OMS does **not** resolve strategy conflicts — by the time the [OMS](../ARCHITECTURE.md) sees a risk-approved target book, all composition is already done. The OMS only diffs that single target book against believed resting state to emit the minimal `OrderPlan`. Keeping conflict resolution out of the OMS is deliberate: the OMS is about _order lifecycle correctness_, not _strategy arbitration_.

### 4.3 The shared `InventoryView`

All strategies and the Allocator read one `InventoryView` per instrument, updated each tick from own fills looped back through the ingress ring (the OMS is the source of truth; see [../OMS.md](../OMS.md) and [../RUNTIME.md](../RUNTIME.md#own-fill-loopback)). It carries actual signed position, average entry, realized/unrealized PnL inputs (mark-priced), and accrued funding (oracle-priced). It is **read-only to strategies**: a strategy expresses _desired_ exposure via `target_inventory`; only fills (via the OMS loopback) move _actual_ inventory. This single shared view is what lets MM and CARRY agree on "how long are we, net, across everything we're running" without either one owning inventory.

## 5. Lifecycle

A strategy's lifecycle is owned by [navier-engine](../ARCHITECTURE.md) (live) or [navier-sim](../ARCHITECTURE.md) (replay); the strategy itself is just the pure rule. States:

- **Constructed** — instantiated with validated `Params` at composition root ([navier-app](../ARCHITECTURE.md)), registered with a `StrategyId`, slotted into the per-instrument enable matrix.
- **Enabled** — `on_features` is called each tick the strategy is active for an instrument. Enablement is per `(StrategyId, AssetId)` and config-driven ([ADR-0005](../DECISIONS.md#adr-0005)): a strategy can be on for BTC/ETH and off for an alt.
- **Quiescing** — toggled off but inventory ≠ 0: it stops emitting _new_ exposure (`target_inventory → 0`) and emits only reduce-only / inventory-shedding intents until flat, so toggling a strategy off never strands a position. The Almgren–Chriss hyperbolic-sine schedule governs an active unwind (`x_j = X·sinh(κ(T−t_j))/sinh(κT)`); see [../MARKET_MAKING.md](./MARKET_MAKING.md#inventory-unwind).
- **Disabled** — flat and off; contributes nothing to composition. Re-enabling is a clean toggle.
- **Reloading** — params swap atomically between ticks ([§6](#6-parameterization-and-hot-reload)).

Strategy enablement, instrument universe, and per-instrument params are loaded/validated at startup against the HL `meta` universe ([ADR-0005](../DECISIONS.md#adr-0005)) and are config, not code — adding/dropping a strategy on an instrument is a config change, not a recompile. See [../MARKETS.md](../RISK.md).

## 6. Parameterization and hot-reload

Each strategy carries an associated `Params` type (`gamma`, `sigma` source/horizon, `A`, `kappa`, the AS/GLFT calibration for MM; funding horizon and carry weighting for CARRY; OFI/lead-lag betas and horizons for PREDICTION). Params are **calibrated in research** (Python/Polars walk-forward, [../RESEARCH.md](../RESEARCH.md)) and **injected** — never hard-coded in the strategy.

**Hot-reload contract (no restart, no missed ticks):**

- Params live behind an `arc-swap`-style atomic pointer per strategy. The control plane validates a new `Params` set (range/sanity checks, e.g. `gamma > 0`, horizons sane), then publishes the swap as a control message onto the **ingress ring** like any other event.
- The engine applies the swap **at a tick boundary**, between `on_features` calls — never mid-tick. Within a tick every strategy sees one immutable `Params`. This preserves the per-tick determinism the parity harness depends on.
- A swap is **logged and recorded** (param version + wall + engine timestamp) so a replay reproduces _which params were live at each tick_. Parity is meaningless if the backtest can't reconstruct the param timeline — so the recorded param-change events are part of the [recording format](../RESEARCH.md) ([ADR-0003](../DECISIONS.md#adr-0003)).
- Reload **cannot** change a strategy's _shape_ (its identity, its instrument set semantics) at runtime — only its tunable parameters. Structural changes are a config reload + clean re-instantiation through the lifecycle ([§5](#5-lifecycle)).

The reload path is control-plane work; the engine only does an atomic pointer read at the tick boundary — no allocation, no lock, no syscall in-loop ([conventions](../DECISIONS.md#conventions)).

## 7. Testing & parity (the reason for the purity)

Because a `Strategy` is a pure function and a signal is a deterministic accumulator, three levels of test fall out for free, mirroring how a CFR update is tested in isolation, in a sampled rollout, and in the full solve:

1. **Unit** — each signal and each strategy tested as a pure function: hand-built `FeatureSnapshot` + `InventoryView` + `Params` → assert exact `QuoteIntent`s. No engine, no venue.
2. **Composition** — feed crafted multi-strategy intents to the Allocator → assert the exact net target book (netting, dedupe, conflict policy, budget clamps, tick/lot/min-notional). The Allocator is itself a unit-testable pure fold.
3. **Replay-parity** — the first-class CI artifact ([ADR-0003](../DECISIONS.md#adr-0003)): [navier-sim](../ARCHITECTURE.md) replays a recorded session through the **same** [navier-signal](../ARCHITECTURE.md)/[navier-strategy](../ARCHITECTURE.md)/[navier-risk](../ARCHITECTURE.md)/[navier-oms](../ARCHITECTURE.md) code paths, driven by a virtual `Clock`, and asserts that signals and intents match what was emitted live, tick-for-tick. A Python/Polars recomputation of a signal must equal the Rust live value within a documented tolerance. Drift here is a build failure, not a footnote. See [../SIM.md](../RESEARCH.md).

The injectable `Clock` ([../RUNTIME.md](../RUNTIME.md#5-time-and-clocks)) is what makes (3) reproducible: prod reads the TSC, sim drives a virtual clock, tests mock it, and the strategy code is none the wiser.

## Open questions

Deliberately deferred; resolve before or during implementation of the named crate/doc.

- **Allocator conflict policy specifics.** The exact priority/weighting scheme for genuine same-level conflicts (strict `StrategyId` priority? `Urgency`-weighted blend? per-instrument override?) is specified in [../ALLOCATOR.md](./ALLOCATOR.md), not here. Open: whether the policy is global or per-instrument, and whether PREDICTION's skew is applied as a _modifier_ to MM's ladder vs. as independent intents that net.
- **`target_inventory` reconciliation cadence.** How aggressively the Allocator leans the quote-size split toward `net_target_q − actual_q` (instant vs. Almgren–Chriss-paced) for _desired_ drift, distinct from the _forced_ unwind in §5 quiescing. Resolve with [../MARKET_MAKING.md](./MARKET_MAKING.md) and [../RISK.md](../RISK.md).
- **Per-instrument budget split.** The Allocator clamps under a shared capital / leverage / rate-limit / open-order budget; the _allocation rule_ across the universe (static weights? liquidity-proportional? dynamic by realized edge?) is a [../RISK.md](../RISK.md)/[../MARKETS.md](../RISK.md) decision.
- **Multi-engine sharding by `AssetId`.** When the engine shards across ≥1 pinned cores ([../RUNTIME.md](../RUNTIME.md#2-threads-and-what-is-pinned)), the `InventoryView` and budget become cross-shard shared state. Open: whether the Allocator runs per-shard with a reconciliation pass, or a single Allocator owns all instruments. Affects shared-inventory netting across strategies on different shards.
- **Hot-reload param validation surface.** The exact range/sanity checks per `Params` type and where they live (control plane vs. a shared validator). Tied to the calibration pipeline in [../RESEARCH.md](../RESEARCH.md).
- **TODO-VERIFY (external facts):**
  - **Microprice `g(I,S)`** is _not_ a closed form — Stoikov estimates it from a discrete Markov chain on `(imbalance, spread)` states. Only the `wmid = M + (I−½)·S` identity and the martingale/limit-of-expected-mid definition are exact. The precise estimator must be confirmed against Stoikov (2018), _Quantitative Finance_ 18(12):1959–1966, before encoding the live anchor. ([../SIGNALS.md](../SIGNALS.md), [../RESEARCH.md](../RESEARCH.md))
  - **GLFT `c2` coefficient** is cross-checked against the hftbacktest tutorial, not extracted from arXiv:1105.3115 directly (PDF unparseable in research). Verify the asymptotic constant against the paper before MM calibration. ([../MARKET_MAKING.md](./MARKET_MAKING.md))
  - **HL funding mechanics** (hourly, on **oracle** price, `F = avg_premium + clamp(interest − premium, ±0.0005)`, 4%/hr cap) are HL-specific and must be confirmed against the live venue/SDK before CARRY folds them into the reservation price — _not_ the Binance 8h/mark convention. ([../CARRY.md](./FUNDING_CARRY.md), [../HYPERLIQUID.md](../venue/HYPERLIQUID.md#funding))
  - **OFI price-impact slope** `β ≈ 1/(2·depth)` and the reported R² are equity-sample estimates (Cont–Kukanov–Stoikov); recalibrate on HL crypto LOBs in research before PREDICTION relies on the magnitude. ([../PREDICTION.md](./PREDICTION.md))
  - **Cross-venue lead-lag leadership** (which venue leads price discovery) is regime- and instrument-dependent and evolves; re-validate on current data per traded instrument rather than assuming a fixed leader. ([../PREDICTION.md](./PREDICTION.md))
