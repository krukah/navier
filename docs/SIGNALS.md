# Signal & Feature Substrate

> Status: design pass (docs-first, per [ADR-0004](./DECISIONS.md#adr-0004)). Every Rust block here is a **SKETCH** — illustrative trait/type shape, not compiled, not binding at field level.
> Canon: terminology is defined once in [./GLOSSARY.md](./GLOSSARY.md) and used verbatim. This document is the **single source of truth for signal/feature math** — the definitions every other doc defers to. It is **parity-critical** ([ADR-0003](./DECISIONS.md#adr-0003)): each definition below is the one Rust contract that the live signal (`signal`), the [sim](./RESEARCH.md) replay, and the `research` crate all share.
> Siblings: [./ARCHITECTURE.md](./ARCHITECTURE.md) (crate DAG), [./RUNTIME.md](./RUNTIME.md) (hot-path contract), [./CONVENTIONS.md](./CONVENTIONS.md) (fixed-point / float discipline), [./RISK.md](./RISK.md) (vol/toxicity consumer), [./RESEARCH.md](./RESEARCH.md) (recorder + parity harness), [./DECISIONS.md](./DECISIONS.md) (ADRs), [./OMS.md](./OMS.md), [strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md) (how strategies consume the snapshot), [strategy/MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [strategy/FUNDING_CARRY.md](./strategy/FUNDING_CARRY.md), [strategy/PREDICTION.md](./strategy/PREDICTION.md), [strategy/ALLOCATOR.md](./strategy/ALLOCATOR.md), [venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md).

## 0. Frame

`signal` ([ARCHITECTURE](./ARCHITECTURE.md)) computes every feature **once per affected event** over the book / trade / funding / cross-venue streams and writes the result into an immutable, read-only [`FeatureSnapshot`](./GLOSSARY.md#featuresnapshot) ([ADR-0002](./DECISIONS.md#adr-0002)). It depends only on [base](./GLOSSARY.md#base) and [book](./GLOSSARY.md#book); it computes in the engine spin loop, allocation-free and syscall-free in steady state ([RUNTIME](./RUNTIME.md), [CONVENTIONS](./CONVENTIONS.md)).

The framing from the canon is load-bearing here. The venue is reached over WebSocket/REST across the public internet; RTT to the matching engine dominates the wire (tens of ms). navier's edge is **determinism, low jitter, reliability, and headroom** — never tick-to-trade speed. So this doc is not about computing features _faster_ than anyone; it is about computing them **identically everywhere** and **without perturbing the hot loop**, so that a feature researched in a notebook equals the feature computed live, bit-for-bit where the type system allows and within a documented tolerance `ε_sig` ([RESEARCH §4.3](./RESEARCH.md)) where floating-point reduction order differs.

Two invariants govern everything below:

1. **One definition per signal.** A signal is defined _once_ here. Either Rust computes it live and Python mirrors the same definition (parity-checkable), or — for hot-path-only stateful accumulators — Rust computes it and Python reads the **recorded Rust output** rather than reimplementing it ([§9](#9-the-parity-contract), [RESEARCH §4.3, §5](./RESEARCH.md)). There are never two implementations of one signal.
2. **Float in, newtype out.** Signal math is `f64` internally; the moment a value leaves a strategy on a [`QuoteIntent`](./GLOSSARY.md#quoteintent) it is a tick/lot-valid [`Price`/`Qty`/`Notional`](./GLOSSARY.md#price--qty--notional) newtype ([CONVENTIONS](./CONVENTIONS.md)). The substrate itself exposes `f64` feature values plus the fixed-point `Price` for the [microprice](#2-mid-weighted-mid-microprice) anchor; the boundary discipline is the strategy's, but the parity contract for the `f64` values is _here_.

### 0.1 Notation (used verbatim throughout)

| Symbol                      | Meaning                                                                                              |
| --------------------------- | ---------------------------------------------------------------------------------------------------- |
| `P_bid`, `P_ask`            | best bid / best ask price                                                                            |
| `V_bid`, `V_ask`            | best-level resting size (bid / ask)                                                                  |
| `M = (P_bid + P_ask)/2`     | [mid](./GLOSSARY.md#mid-price)                                                                       |
| `S = P_ask − P_bid`         | spread                                                                                               |
| `I = V_bid/(V_bid + V_ask)` | **best-level** order-book [imbalance](./GLOSSARY.md#microprice), in `[0,1]`                          |
| `P_wmid`                    | naive weighted mid (best-level identity, [§2](#2-mid-weighted-mid-microprice))                       |
| `P_micro`                   | [microprice](./GLOSSARY.md#microprice), the quote-centering anchor                                   |
| `g(I,S)`                    | empirical microprice adjustment, `P_micro = M + g(I,S)`                                              |
| `OFI_k`                     | [Order-Flow Imbalance](./GLOSSARY.md#ofi-order-flow-imbalance) over interval `k`                     |
| `D`                         | average queue depth (the OFI impact-slope denominator)                                               |
| `CVD_t`                     | [cumulative volume delta](./GLOSSARY.md#cvd-cumulative-volume-delta--trade-flow) / signed trade-flow |
| `VPIN`                      | [volume-clock toxicity](./GLOSSARY.md#vpin--toxicity) gauge                                          |
| `σ(a,h)`                    | realized [volatility](#6-volatility-σ) of asset `a` at horizon `h`                                   |
| `F`                         | HL hourly [funding](./GLOSSARY.md#funding-hyperliquid) rate (on the **oracle** price)                |
| `ε_sig`                     | per-signal float parity tolerance ([RESEARCH §4.3](./RESEARCH.md))                                   |
| `L`                         | number of book levels in a multi-level feature                                                       |

All sizes/prices in the _definitions_ are the venue-normalized [base](./GLOSSARY.md#base) quantities; level prices are tick-valid `Price`, level sizes lot-valid `Qty`. Where a formula divides or accumulates, [§9.1](#91-determinism-rules) pins the reduction so the `f64` result is reproducible.

---

## 1. The `FeatureSnapshot` as the shared substrate

The `FeatureSnapshot` is the immutable, per-engine-tick, read-only view of all computed signals and fair value that [strategies](./GLOSSARY.md#strategy) and [risk](./GLOSSARY.md#risk) consume. It is the [signal substrate](./GLOSSARY.md#signal-substrate): every strategy reads the _same_ fair value and feature set, so no strategy recomputes [microprice](#2-mid-weighted-mid-microprice)/OFI/funding and no two strategies disagree about fair value. This reconciles directly with the [ADR-0002](./DECISIONS.md#adr-0002) sketch — this section pins the _behavioral_ contract that sketch implies.

Contract:

- **Immutable / read-only per tick.** Constructed once at tick entry; strategies receive `&FeatureSnapshot`. There is no `&mut` path and no interior mutability a strategy can reach. Two reads of the same field in the same tick return the same value. Strategies cannot perturb it ([FRAMEWORK §2.1](./strategy/FRAMEWORK.md)).
- **Borrows engine buffers — no allocation.** The snapshot holds references into the substrate's owned, pre-sized accumulator buffers (book ladders, signal state). Constructing it is a pointer-assembly, not a copy or an allocation ([CONVENTIONS §1](./CONVENTIONS.md), [RUNTIME](./RUNTIME.md)). It is therefore lifetime-bound to the tick.
- **Keyed by [`AssetId`](./GLOSSARY.md#assetid--instrument).** Every accessor takes an `AssetId`; the substrate maintains per-instrument state for the config-driven universe ([ADR-0005](./DECISIONS.md#adr-0005)). A multi-instrument tick exposes one coherent view across all assets that changed.
- **One consistent fair value per tick.** The microprice and all derived features reflect the book _after_ the tick's [`MarketEvent`s](./GLOSSARY.md#marketevent) are applied. This is what lets the [Allocator](./GLOSSARY.md#allocator--portfolio) compose strategies coherently: MM, CARRY, and PREDICTION are quoting around the same anchor.
- **Carries the engine clock.** `t_engine` is the monotonic TSC read at tick entry via the injectable [`Clock`](./GLOSSARY.md#clock). It is the _only_ time source a signal or strategy may read; no wall-clock inside the loop ([RUNTIME](./RUNTIME.md), [§9.1](#91-determinism-rules)).

### 1.1 Signals as cacheable, pure-ish accumulators

A signal is conceptually `fn(stream state) → value`, realized as an **incrementally-updated accumulator** with a pure read and a local, deterministic update (the same shape [FRAMEWORK §2.1](./strategy/FRAMEWORK.md) describes):

- **Local update.** `update(&mut self, event, t_engine)` folds one `MarketEvent` into the accumulator: deterministic in `(prior state, event)`, no I/O, no allocation, no clock except `t_engine`. Given the same event stream from the same seed state it produces the same trajectory — the property the [parity harness](#9-the-parity-contract) asserts.
- **Pure read.** Reading a value out of the snapshot is a pure projection of accumulator state.
- **Cacheable within a tick.** A derived signal (e.g. microprice) is computed once when its inputs change and cached for the rest of the tick; all strategies that want it pay once.
- **Composable (a small DAG).** `imbalance` + `spread` feed `microprice`; per-level OFI feeds aggregate OFI; trades feed CVD and VPIN; funding/asset-ctx feeds the funding context. The substrate recomputes only the sub-DAG the current event batch dirtied (dirty-flag propagation), never the whole set.

### 1.2 The feature set (canonical, shared)

| Signal                                                       | Section                              | Primary consumer(s)                                                             |
| ------------------------------------------------------------ | ------------------------------------ | ------------------------------------------------------------------------------- |
| **Mid / weighted-mid / microprice** `M`, `P_wmid`, `P_micro` | [§2](#2-mid-weighted-mid-microprice) | all (quote-centering anchor)                                                    |
| **Best-level imbalance** `I`                                 | [§2](#2-mid-weighted-mid-microprice) | MM, PREDICTION                                                                  |
| **Multi-level depth-weighted imbalance** `I^(L)`             | [§3](#3-multi-level-imbalance)       | PREDICTION, MM (context)                                                        |
| **Multi-level OFI** `OFI^(L)`                                | [§4](#4-order-flow-imbalance-ofi)    | PREDICTION (skew), MM (defense)                                                 |
| **CVD / signed trade-flow** `CVD`, `flow_w`                  | [§5](#5-trade-flow-cvd-vpin)         | PREDICTION                                                                      |
| **VPIN-style toxicity**                                      | [§5](#5-trade-flow-cvd-vpin)         | MM, [risk](./GLOSSARY.md#risk)                                    |
| **Volatility** `σ(a,h)`                                      | [§6](#6-volatility-σ)                | MM (GLFT), CARRY (variance), [risk](./GLOSSARY.md#risk) (scaling) |
| **Funding context**                                          | [§7](#7-funding-feature)             | CARRY, MM (reservation hygiene)                                                 |
| **Cross-venue lead-lag**                                     | [§8](#8-cross-marketspot-lead-lag)   | PREDICTION                                                                      |

### 1.3 The `FeatureSnapshot` (SKETCH)

```rust
// SKETCH — illustrative shape, not binding (ADR-0004). Consistent with the ADR-0002 sketch.
// Read-only fair-value/feature view shared by all strategies & risk for ONE engine tick.
// Borrows engine buffers; constructed once per tick; no per-strategy allocation.
pub struct FeatureSnapshot<'a> {
    fair: &'a [FairValue],      // microprice (anchor), mid, spread — indexed by AssetId
    book: &'a [BookFeatures],   // best-level I, multi-level I^(L), depth ladders
    flow: &'a [FlowFeatures],   // multi-level OFI, signed CVD/trade-flow over windows
    tox:  &'a [Toxicity],       // VPIN-style gauge + recent-burst flags
    vol:  &'a [Volatility],     // σ at each configured horizon (per asset)
    fund: &'a [FundingCtx],     // HL hourly rate on ORACLE px, next-funding ts, oracle vs mark
    lead: &'a [LeadLag],        // leading-venue microprice + freshness; exogenous nudge
    t_engine: EngineInstant,    // monotonic TSC read at tick entry (injectable Clock)
}

impl<'a> FeatureSnapshot<'a> {
    pub fn mid(&self, a: AssetId) -> Price;
    pub fn spread(&self, a: AssetId) -> Price;
    pub fn imbalance(&self, a: AssetId) -> f64;                 // best-level I ∈ [0,1]
    pub fn imbalance_multi(&self, a: AssetId, levels: u8) -> f64; // I^(L), §3
    pub fn microprice(&self, a: AssetId) -> Price;             // the quote-centering anchor
    pub fn ofi(&self, a: AssetId, levels: u8) -> f64;          // multi-level OFI, §4
    pub fn cvd(&self, a: AssetId) -> f64;
    pub fn flow(&self, a: AssetId, window: Window) -> f64;     // signed flow over w
    pub fn vpin(&self, a: AssetId) -> f64;
    pub fn sigma(&self, a: AssetId, h: Horizon) -> f64;        // §6 — horizon explicit, never defaulted
    pub fn funding(&self, a: AssetId) -> FundingCtx;           // §7
    pub fn lead_microprice(&self, a: AssetId) -> Option<Price>;// §8; None ⇒ feed stale
    // ... pure projections only; no &mut self, no strategy-reachable interior mutability.
}
```

The snapshot exposes both the analytic `P_wmid` and the estimated `P_micro` ([§2](#2-mid-weighted-mid-microprice)) so research can compare; live quoting centers on `P_micro`.

---

## 2. Mid, weighted-mid / microprice

The [microprice](./GLOSSARY.md#microprice) is navier's canonical **quote-centering anchor** — used instead of raw [mid](./GLOSSARY.md#mid-price) everywhere the MM/CARRY/PREDICTION literature writes `s` ([MARKET_MAKING §1.1](./strategy/MARKET_MAKING.md), [ADR-0006](./DECISIONS.md#adr-0006)). This section pins three _distinct_ objects that the consuming docs must not conflate: the weighted-mid identity, the empirical Stoikov microprice estimator `g(I,S)`, and (in [§3](#3-multi-level-imbalance)) multi-level imbalance.

### 2.1 Mid, spread, best-level imbalance

```
M = (P_bid + P_ask) / 2
S = P_ask − P_bid
I = V_bid / (V_bid + V_ask)            # best-level sizes only; I ∈ [0,1]
```

`I` here is **best-level** imbalance: it uses only `V_bid`, `V_ask` at the touch. When `V_bid + V_ask = 0` (an empty/locked book) `I` is undefined; the substrate emits the asset's `degraded` flag and strategies fall back to `M` ([§9.1](#91-determinism-rules) pins the degenerate-case handling so live and research agree).

### 2.2 The best-level weighted-mid identity

```
P_wmid = I·P_ask + (1−I)·P_bid = M + (I − ½)·S
```

This is an **exact algebraic identity** — a size-weighted average of the two touch prices, tilting toward the heavier side. **It holds ONLY for best-level `I`.** The equivalence `I·P_ask + (1−I)·P_bid = M + (I−½)·S` is a two-point identity in the single pair `(P_bid, P_ask)`; it does _not_ generalize to a depth-weighted imbalance over multiple levels (see [§3](#3-multi-level-imbalance)). `P_wmid` is the analytic first cut at fair value: cheap, closed-form, no estimation. It is exposed for research comparison and as a sanity baseline, **not** as the live anchor.

### 2.3 The empirical Stoikov microprice `g(I,S)` (a SEPARATE estimator)

The microprice is a **separate object** from `P_wmid`:

```
P_micro = lim_{i→∞} E[ M_{t+i} | I_t, S_t ] = M + g(I, S)
```

`P_micro` is the expected future mid conditioned on the current imbalance and spread state — Stoikov's imbalance/spread-adjusted **martingale** fair value: by construction it does not predict its own future drift, yet it empirically beats both `M` and `P_wmid` as a short-horizon predictor of future mid. The adjustment `g(I,S)` is **not closed-form**; it is _not_ `(I−½)·S`. `P_wmid` is the naive linear tilt; `g(I,S)` is the data-estimated nonlinear conditional-expectation correction, and the two coincide only in the trivial limit where the conditional expectation is exactly the size-weighted mid (which empirically it is not).

**Estimation procedure (the parity surface — definition pinned here, numbers deferred to research):**

1. **Discretize the state.** Partition imbalance `I` into `n_I` buckets over `[0,1]` and spread `S` into `n_S` buckets (e.g. integer-tick buckets `1,2,3,…,≥k` ticks). The state is `(i,j)` = (imbalance bucket, spread bucket). The bucket edges are a fixed, versioned part of the definition — the _same_ edges in Rust and Python, or the discretization itself becomes a parity gap.
2. **Estimate the conditional drift via the symmetric Markov chain.** On recorded data ([RESEARCH](./RESEARCH.md)), estimate `g(i,j) = E[ future mid-change | state (i,j) ]` as Stoikov's absorbing-state Markov-chain limit over `(I,S)` transitions (the iterated expectation of mid moves until the next spread/imbalance regime change), not a naive one-step average. The output is a small lookup table `g[(i,j)]` (or a smooth parametric fit to it).
3. **Enforce the symmetry constraint.** The map is antisymmetric under bid/ask reflection: `g(I, S) = −g(1−I, S)`. In particular `g(½, S) = 0` for all `S` (a balanced book has microprice = mid). Estimation must impose this (fit on the folded statistic `½[g(I,S) − g(1−I,S)]`), both to halve the data requirement and to guarantee the live anchor is unbiased.
4. **Materialize for live.** The fitted `g` table/params are committed as versioned config and read by the substrate; live computes `P_micro = M + g(bucket(I), bucket(S))` by table lookup — allocation-free, deterministic, and identical to the research definition.

Until calibrated, the substrate may serve `P_micro := P_wmid` as a documented stand-in (the `g ≡ (I−½)·S` approximation); MM consumes `P_micro` as an opaque `Price` field either way ([MARKET_MAKING §1.1](./strategy/MARKET_MAKING.md)). The exact discretization (`n_I`, `n_S`, bucket edges) and the table-vs-parametric choice are deferred to research ([Open questions](#open-questions)).

![Microprice − mid vs imbalance](../figures/micro.svg)

_The lean `g = P_micro − M` tracking imbalance `I` off ½ on recorded BTC — bid-heavy ⇒ lean up. This is the `P_wmid` stand-in above, not yet the calibrated `g` table. Via [`navier-research viz`](../crates/research/src/viz)._

---

## 3. Multi-level imbalance

Best-level `I` ([§2](#2-mid-weighted-mid-microprice)) uses only the touch. Crypto books are thin and best-level-only state is noisy, so the substrate also exposes an **`L`-level depth-weighted imbalance** `I^(L)` as a _distinct_ feature (and a distinct parity surface):

```
Let V_bid,ℓ , V_ask,ℓ  be resting size at the ℓ-th level from the touch (ℓ = 1..L).
Let w_ℓ ≥ 0 be a fixed level weight (Σ_ℓ w_ℓ = 1), monotone non-increasing in ℓ.

W_bid = Σ_{ℓ=1..L} w_ℓ · V_bid,ℓ
W_ask = Σ_{ℓ=1..L} w_ℓ · V_ask,ℓ
I^(L) = W_bid / (W_bid + W_ask)            # ∈ [0,1]; reduces to best-level I when L=1
```

The weighting `w_ℓ` is the parity-critical knob. The default family is exponential decay `w_ℓ ∝ ρ^(ℓ−1)` for some `ρ ∈ (0,1]` (with `ρ = 0` ⇒ best-level only), but the exact `L`, `ρ`, and whether to weight by **price distance from mid** instead of level index are calibrated in research and committed as config ([Open questions](#open-questions)). The accumulation order over `ℓ` is fixed ascending from the touch ([§9.1](#91-determinism-rules)).

**`I^(L)` does NOT carry the weighted-mid identity.** The clean `P_wmid = M + (I−½)·S` relationship of [§2](#2-mid-weighted-mid-microprice) is a best-level, two-price identity; there is no general closed-form `P_wmid`-style fair value from `I^(L)` because the deeper levels sit at prices other than `P_bid`/`P_ask`. `I^(L)` is therefore a _book-pressure feature_ (a PREDICTION input and an MM context input, [§3 of PREDICTION](./strategy/PREDICTION.md)), **not** an alternate microprice. Any fair-value use of multi-level book state goes through the estimated `g(I,S)` of [§2](#2-mid-weighted-mid-microprice) (which may itself condition on `I^(L)` as a research extension), never through a naive multi-level weighted mid.

---

## 4. Order-Flow Imbalance (OFI)

[OFI](./GLOSSARY.md#ofi-order-flow-imbalance) (Cont–Kukanov–Stoikov) measures net flow at the **limit-order queues** (not executions — that is CVD, [§5](#5-trade-flow-cvd-vpin)). It is event-by-event over book updates.

### 4.1 Best-level event contribution

For each book update `n` that changes the best bid and/or best ask, the per-event OFI contribution `e_n` is, with `(P_bid, V_bid)` the best bid before→after as `(b⁻,q^b⁻)→(b,q^b)` and `(P_ask, V_ask)` similarly `(a⁻,q^a⁻)→(a,q^a)`:

```
bid side:   e_n^bid =  + q^b        if  b  >  b⁻        (best bid moved UP   → new demand)
                       + (q^b − q^b⁻) if  b == b⁻       (size change at same level)
                       − q^b⁻       if  b  <  b⁻        (best bid moved DOWN → demand pulled)

ask side:   e_n^ask =  − q^a        if  a  <  a⁻        (best ask moved DOWN → new supply)
                       − (q^a − q^a⁻) if  a == a⁻       (size change at same level)
                       + q^a⁻       if  a  >  a⁻        (best ask moved UP   → supply pulled)

e_n = e_n^bid + e_n^ask
OFI_k = Σ_{n in interval k} e_n
```

Bid-queue increments add, decrements subtract; the ask is symmetric with opposite sign. This is the canonical CKS construction restated from [GLOSSARY](./GLOSSARY.md#ofi-order-flow-imbalance): increments to the bid queue add, decrements subtract, opposite sign on the ask.

### 4.2 Queue-reallocation handling (price moves across levels)

When the best price _moves_ (a level is consumed or a new inside level appears), naive differencing double-counts. The pinned rule: a best-price move is decomposed into **(a)** removal of the old touch queue (`−q^b⁻` on a bid down-move / `+q^a⁻` on an ask up-move) and **(b)** introduction of the new touch queue (`+q^b` on a bid up-move / `−q^a` on an ask down-move), as written in [§4.1](#41-best-level-event-contribution). The size that _reallocated_ from a deeper level to the new touch (or vice versa) is attributed at the level where it now rests; queue that merely shifted level index without a price change contributes only the size delta at that price. This decomposition is the multi-level reallocation rule and **must be byte-identical between the live `book`/`signal` fold and the Python research fold** — it is the exact parity surface [PREDICTION §1.1, §6](./strategy/PREDICTION.md) defers here.

### 4.3 Multi-level aggregation

For PREDICTION (and MM defense) the substrate accumulates OFI across the top `L` levels, depth-weighted:

```
OFI^(L)_k = Σ_{ℓ=1..L} u_ℓ · e_n,ℓ        accumulated over events n in interval k
```

where `e_n,ℓ` is the [§4.1](#41-best-level-event-contribution) contribution computed at level `ℓ` (each level treated as its own queue, with the same up/down/same-level decomposition relative to that level's prior price), and `u_ℓ ≥ 0` is a fixed level weight (default exponential decay, same family as `I^(L)` in [§3](#3-multi-level-imbalance); `L`, `u_ℓ` calibrated in research). Best-level OFI is `L = 1`. The interval `k` is a configured window (event-count or time); the substrate exposes `OFI^(L)` over the current window via `snap.ofi(a, levels)`.

### 4.4 Price-impact relation

Contemporaneous mid change is linear in OFI:

```
ΔP_k = β · OFI_k + ε_k,    β ≈ 1/(2·D)
```

`D` = **average queue depth**, defined here as the time-weighted mean resting size at the best level (per side, then averaged) over a configured trailing window — the substrate maintains it as `D(a) = ⟨ ½(V_bid + V_ask) ⟩_window`. So impact per unit imbalance is inversely proportional to depth: thicker book ⇒ smaller `β` ⇒ each unit of net queue flow moves price less. The `β ≈ 1/(2D)` slope and the reported R² (~65–70%) are **equity-sample** estimates from CKS; the magnitude must be **recalibrated on HL crypto LOBs** before any consumer trusts it (**TODO-VERIFY**, [GLOSSARY](./GLOSSARY.md#ofi-order-flow-imbalance), [Open questions](#open-questions)). The estimator for `D` (window length, time- vs event-weighting) is part of the pinned definition so `β`'s denominator is reproducible.

![OFI vs contemporaneous mid change](../figures/ofi.svg)

_`ΔP_k` vs `OFI_k` at the recorded cadence; single-interval `ΔP` is mostly zero (grey band), so the gold per-bin means recover the linear slope `β`. Single-interval R² is low by nature — binning is what surfaces it. Recorded BTC (1h), via [`navier-research viz`](../crates/research/src/viz)._

---

## 5. Trade-flow / CVD / VPIN

These three are **distinct** ([GLOSSARY](./GLOSSARY.md#cvd-cumulative-volume-delta--trade-flow)): CVD is signed _executed_ volume, VPIN is a normalized _toxicity_ gauge, both sourced from the public [`trades`](./venue/HYPERLIQUID.md) stream — separate from OFI ([§4](#4-order-flow-imbalance-ofi), queue events).

### 5.1 Signed trade-flow / CVD

```
CVD_t  = Σ_{trades ≤ t}  aggressor(trade) · size(trade)     # aggressor = +1 buy-initiated, −1 sell-initiated
flow_w = CVD_t − CVD_{t−w}                                   # signed flow over window w
```

`CVD` is cumulative; `flow_w` (its windowed first difference) is the tradable feature PREDICTION consumes ([PREDICTION §1.2](./strategy/PREDICTION.md)). The sum runs in event order ([§9.1](#91-determinism-rules)).

![CVD vs price](../figures/cvd.svg)

_`CVD_t` under mid on recorded BTC; a falling CVD beneath a held price is the order-flow divergence PREDICTION reads. Via [`navier-research viz`](../crates/research/src/viz)._

### 5.2 Aggressor-side sourcing (the parity-critical classifier)

CVD signing requires knowing each trade's **aggressor side**. Hyperliquid `WsTrade` carries a `side` field — **TODO-VERIFY** that it reliably denotes the _aggressor_ (the side that crossed the spread / removed liquidity), and not, e.g., the maker side or an ambiguous per-fill convention. Confirm against the live feed/SDK before trusting it ([venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md), [PREDICTION §1.2, Open questions](./strategy/PREDICTION.md)).

Because that fact is unverified, the definition **requires a parity-identical fallback classifier** specified here, so that live Rust and Python research sign trades **identically** whether they use the venue field or the fallback (drift here silently corrupts every CVD/VPIN backtest):

- **Primary:** if the venue `side` is confirmed to denote the aggressor, use it directly.
- **Fallback (tick rule), used verbatim in both live and research when the venue field is absent or unconfirmed:**

  ```
  classify(trade at price p, prev_trade_price p_prev):
      if p > p_prev:  aggressor = +1   (uptick → buy-initiated)
      if p < p_prev:  aggressor = −1   (downtick → sell-initiated)
      if p == p_prev: aggressor = sign of the last non-zero tick   (zero-tick rule; carry forward)
      seed: first trade of a session/segment → classify against the prevailing mid
            (p vs M at trade time: p ≥ M ⇒ +1, else −1), pinned so the seed is reproducible
  ```

- **Alternative fallback (bulk-volume classification)** is the same rule VPIN uses at the bucket level ([§5.3](#53-vpin)); for per-trade CVD the tick rule is the default fallback. Whichever fallback is chosen, it is committed as a single versioned definition and shared bit-for-bit between live and research. The seed convention is part of the definition — an unseeded tick rule is nondeterministic at segment boundaries and breaks parity on resync.

### 5.3 VPIN

[VPIN](./GLOSSARY.md#vpin--toxicity) (Easley–López de Prado–O'Hara) is the volume-clock toxicity gauge, computed on a **volume clock**, not a time clock:

```
Partition the trade tape into n equal-volume buckets, each of size V (notional or base units — pinned).
For bucket τ, split its volume into buy/sell parts by BULK VOLUME CLASSIFICATION:
    V_τ^B = V · Z( (P_τ^close − P_τ^open) / σ_ΔP )       # Z = standard-normal CDF
    V_τ^S = V − V_τ^B
VPIN = Σ_{τ=1..n} | V_τ^S − V_τ^B | / (n · V)
```

`Z` is the normal CDF; `σ_ΔP` is the standard deviation of bucket price changes over the estimation window. VPIN rises on one-sided/informed flow; it is a **defensive trigger** ([RISK §4.2](./RISK.md)) — high VPIN widens or pulls quotes, it is not a directional predictor (contrast PREDICTION, [§8](#8-cross-marketspot-lead-lag) and [PREDICTION §7](./strategy/PREDICTION.md)).

**Explicit bucket sizing is part of the parity contract** and must match between live `signal` and Python research ([RISK Open questions](./RISK.md)): the **volume bucket size `V`** (and its unit — notional USDC vs base units), the **number of buckets `n`** in the rolling VPIN window, and the bulk-classification `σ_ΔP` window. The bulk-classification normal-CDF constant is canon-stated (**TODO-VERIFY**, [GLOSSARY](./GLOSSARY.md#vpin--toxicity)); `V`, `n`, `σ_ΔP` are calibrated in research ([Open questions](#open-questions)). Note the volume clock makes VPIN insensitive to wall-time gaps, which is desirable, but the bucket boundaries must be reproduced exactly on replay — a partially-filled trailing bucket is excluded from VPIN until it closes ([§9.1](#91-determinism-rules)).

![VPIN over the volume clock](../figures/vpin.svg)

_VPIN over equal-volume buckets on recorded BTC (mid faint behind); the lead-in is the first buckets filling, threshold crossings are the defensive widen/pull trigger. Via [`navier-research viz`](../crates/research/src/viz)._

---

## 6. Volatility σ

`σ` drives the AS/GLFT spread and skew (MM), the variance penalty (CARRY), and vol scaling (RISK). The estimator and — critically — the **horizon** are pinned here, resolving the cross-doc ambiguity flagged in review (MM, CARRY, and RISK each say "σ" without agreeing on which σ).

### 6.1 Estimator

The default is an **EWMA of mid log-returns** on a fixed sampling grid:

```
sample mid M at a fixed cadence Δt  (e.g. on each BBO change, or a fixed Δt grid — pinned per horizon)
r_t = ln(M_t / M_{t−Δt})                                   # log-return over one sample step
v_t = λ_h · v_{t−1} + (1 − λ_h) · r_t²                     # EWMA of squared returns; λ_h per horizon
σ(a,h) = sqrt(v_t) · scale(h)                              # scaled to the horizon's units
```

`λ_h` is set from a horizon half-life (`λ_h = 2^(−Δt / halflife_h)`). The estimator family (EWMA / realized-vol / range-based à la Garman–Klass) and the `Δt`/half-life per horizon are calibrated in research and committed as config ([MARKET_MAKING §5.1](./strategy/MARKET_MAKING.md), [Open questions](#open-questions)). The substrate exposes `σ` in **price units** (so it composes directly with GLFT's `½·σ·c2`); a returns-space `σ` is a derived view. Sampling on mid (not microprice) is pinned to avoid feeding the microprice's imbalance adjustment back into its own vol estimate; the choice is part of the definition.

### 6.2 `σ(AssetId, Horizon)` — explicit horizons (the coherence contract)

`σ` is **always** a function of `(AssetId, Horizon)` — `snap.sigma(a, h)`. There is no default, horizonless `σ`; a call site must name its horizon. The substrate maintains a small fixed set of horizons per asset (each its own EWMA accumulator):

| Horizon `h` | Rough timescale             | Consumer                                                   | Use                                                                                                                          |
| ----------- | --------------------------- | ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------------------------------------------------- |
| `Quote`     | seconds (sub-minute)        | **MM (GLFT)**                                              | `c2`, base half-spread `c1 + ½·σ·c2`, inventory skew `σ·c2` per unit `q` ([MARKET_MAKING §1.3](./strategy/MARKET_MAKING.md)) |
| `Risk`      | tens of seconds to minutes  | **[risk](./GLOSSARY.md#risk) (vol scaling)** | `sigma_hi`/`sigma_kill` size/half-spread scaling and the hard vol ceiling ([RISK §4.1](./RISK.md))                           |
| `Carry`     | minutes to the funding hour | **CARRY (variance penalty)**                               | `inventory_risk_cost ≈ ½·γ_carry·σ²·q²·H` and `q_carry\* ∝                                                                   | F   | ·oracle/(γ_carry·σ²·H)` ([FUNDING_CARRY §2](./strategy/FUNDING_CARRY.md)) |

**The coherence requirement (parity + correctness):**

- **AS ≡ GLFT must use one horizon.** The MM's AS reference (`r = P_micro − q·γ·σ²·(T−t)`) and the GLFT law it actually runs (`c2`, skew `σ·c2`) must read the **same** `σ(a, Quote)` — mixing horizons between the pedagogical anchor and the live law makes the "AS skew intuition → GLFT quotes" identity ([MARKET_MAKING §1.2–1.3](./strategy/MARKET_MAKING.md)) numerically incoherent.
- **Carry-vs-risk must be a documented, consistent tradeoff.** CARRY's variance penalty (`Carry` horizon) and the RISK vol scaling / liquidation-buffer reasoning (`Risk` horizon) price the _same_ inventory's volatility for two different purposes. They may use different horizons **by design** (carry reasons over the holding horizon `H`; risk reasons over a shorter defensive window), but the horizons each consumes are **named, documented, and fixed** so that a carry tilt sized under `σ(Carry)` and a risk clamp applied under `σ(Risk)` do not silently fight. The mapping above is that documentation; any change to it is a cross-doc change touching [MARKET_MAKING](./strategy/MARKET_MAKING.md), [FUNDING_CARRY](./strategy/FUNDING_CARRY.md), and [RISK](./RISK.md).
- **Parity.** Because each horizon is a separate, deterministic EWMA accumulator with a pinned `Δt`/`λ_h`, every `σ(a,h)` is reproduced exactly (within `ε_sig`) in sim and research. A strategy that read an unnamed σ would be a parity hazard — hence the API forces `Horizon`.

The concrete horizon timescales (the `Δt`/half-life behind `Quote`/`Risk`/`Carry`) are calibration items ([Open questions](#open-questions)); the _contract that each consumer names a fixed horizon and that AS≡GLFT share one_ is settled here.

---

## 7. Funding feature

The substrate exposes the HL [funding](./GLOSSARY.md#funding-hyperliquid) context as a read-only feature; the **carry math itself is deferred to [FUNDING_CARRY.md](./strategy/FUNDING_CARRY.md)** — this section pins only what the snapshot _carries_.

```
FundingCtx (per AssetId):
    F_now        : current hourly rate, on the ORACLE price        # F > 0 ⇒ longs pay shorts
    F_realized   : running avg_premium since the hour boundary     # what THIS hour's payment is based on
    F_pred       : predicted next-interval rate (forecast feature)  # see below
    oracle_px    : oracle price (weighted CEX-spot median)         # funding basis; NOT mark
    mark_px      : mark price                                       # margin/liquidation; carried for hygiene
    next_funding : ms to the next UTC hour boundary
```

Pinned facts (canon, [GLOSSARY](./GLOSSARY.md#funding-hyperliquid), [ADR-0006](./DECISIONS.md#adr-0006)): funding is **hourly** (not Binance's 8h) on the **oracle** price (not mark), `F = avg_premium + clamp(interest − premium, ±0.0005)`, capped ±4%/hr, `F > 0 ⇒ longs pay shorts`. The substrate carries **both** `oracle_px` and `mark_px` separately and never conflates them — CARRY uses oracle for the carry cashflow, RISK uses mark for margin/liquidation ([RISK](./RISK.md), [FUNDING_CARRY §1, §6](./strategy/FUNDING_CARRY.md)).

The funding **forecast** `F_pred` is itself a signal (owned by `signal`, recorded for parity): the highest-confidence input near the hour boundary is the realized-so-far `F_realized`; a persistence-with-mean-reversion baseline and the HL `predictedFundings` / `fundingHistory` info queries feed it ([FUNDING_CARRY §3](./strategy/FUNDING_CARRY.md)). The exact forecast model is a CARRY/research deliverable; the _feature surface_ (these fields, oracle-priced, recorded) is pinned here. Source streams: HL `activeAssetCtx` / `metaAndAssetCtxs` (rate, oracle px, mark px, premium, `impactPxs`) — recorded as `asset_ctx` ([RESEARCH §1.1](./RESEARCH.md), [venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md)).

---

## 8. Cross-market/spot lead-lag features

The [lead-lag](./GLOSSARY.md#lead-lag) feature is the **leading venue's microprice** as an _exogenous_ fair-value input for HL; the **trading use is deferred to [PREDICTION.md](./strategy/PREDICTION.md)** — this section pins the feature and the recording obligation.

```
lead_microprice(a)  : leading venue's microprice (same g(I,S) definition, §2, on that venue's book)
Δ_lead = P_micro^lead − P_micro^HL    : contemporaneous cross-venue basis (the exogenous nudge)
lead_fresh          : false ⇒ the lead feed is stale; the contribution MUST decay to zero
```

Pinned mechanics:

- **The leading-venue microprice uses the same `g(I,S)` definition as [§2](#2-mid-weighted-mid-microprice)**, computed on that venue's book — so "microprice" means one thing across venues and the cross-venue basis is apples-to-apples.
- **These external feeds MUST be recorded for parity ([ADR-0003](./DECISIONS.md#adr-0003)).** The cross-venue feed is an external input; if it is not recorded it cannot be replayed, and _any_ backtest of lead-lag is fiction. The recorder captures lead-venue microprice/BBO/trades under `cross_venue/` with the same three-clock discipline (monotonic + wall + venue) so cross-venue alignment is reconstructable ([RESEARCH §1.1](./RESEARCH.md)).
- **Stale-feed safety.** A stale lead is worse than no lead (a confident wrong answer). When the feed is stale the substrate sets `lead_fresh = false` / returns `None` from `lead_microprice`, and the lead-lag contribution decays to zero. Feed disconnection is a [connectivity-state](./GLOSSARY.md#kill-switch--connectivity-state) input to [RISK](./RISK.md).
- **Async ticks ⇒ Hayashi–Yoshida in research.** Cross-venue ticks are asynchronous and sparse; the lead-lag relationship (`β_LL`, lead time) is fit in research with the async-tick-correct Hayashi–Yoshida estimator, **not** the hot path ([PREDICTION §1.4](./strategy/PREDICTION.md), [RESEARCH §2](./RESEARCH.md)). Live ingestion is a control-plane concern: cross-venue WS feeds ingress on tokio, normalize to `base` types, cross the ingress ring as `MarketEvent`s, and appear in the same `FeatureSnapshot`.

Which venue leads is regime- and instrument-dependent and evolves (**TODO-VERIFY**, [GLOSSARY](./GLOSSARY.md#lead-lag), [PREDICTION Open questions](./strategy/PREDICTION.md)); re-validate per traded instrument before any `β_LL` is trusted live.

---

## 9. The parity contract

This is the heart of the substrate. **Every signal has ONE definition** ([ADR-0003](./DECISIONS.md#adr-0003)). The split:

- **Rust (`signal`) computes it live**, allocation-free in the spin loop, into the `FeatureSnapshot`.
- **Python research mirrors the same definition** on recorded `lake/market_data` (parity-checkable signals), **OR** Python reads the **recorded Rust output** (`lake/signals/sig=*/`) for hot-path-only stateful accumulators it cannot faithfully reimplement ([RESEARCH §4.3, §5](./RESEARCH.md)).

There are never two implementations of one signal. Drift is a build failure, not a footnote.

### 9.1 Determinism rules

Same inputs → same features, live == sim == research ([CONVENTIONS §4](./CONVENTIONS.md)):

- **Float accumulation order is fixed and documented per signal.** OFI sums in strict event order; CVD sums in strict trade order; multi-level `I^(L)`/`OFI^(L)` sum ascending from the touch (`ℓ = 1..L`); EWMA folds in sample order. Where live batches events and replay feeds them singly, the _order_ must still match — the parity tolerance `ε_sig` exists only to absorb the residual reduction-order difference, not to paper over a different summation order ([RESEARCH §4.2–4.3](./RESEARCH.md)).
- **Fixed-point where it matters.** Anything that reaches an intent — prices, sizes, the microprice `Price` anchor — is a `base` fixed-point newtype and parity is **exact** (`Δ = 0`). The `ε_sig` tolerance applies _only_ to intermediate `f64` feature values (σ, OFI, VPIN, raw `g` before rounding to a `Price`) ([CONVENTIONS](./CONVENTIONS.md), [RESEARCH §4.3](./RESEARCH.md)).
- **No look-ahead.** A feature at time `t` reads only events with ordering key `≤ t`. The microprice at `t+h` never leaks into features at `t`; cross-venue features at `t` use only lead-venue data timestamped `≤ t` after the recorded feed delay (reconstructed from the three clocks, never idealized synchronous ticks) ([PREDICTION §4.2](./strategy/PREDICTION.md)).
- **Timestamp / event-ordering discipline.** The **monotonic** engine clock is the intra-box ordering authority; **wall** aligns cross-source/cross-restart; **venue** time decomposes feed latency. Every recorded event carries all three ([RESEARCH §1.2](./RESEARCH.md)). Replay drives the virtual `Clock` from the recorded monotonic stream so tick boundaries match live exactly. Within-tick ties break by a documented, stable order (e.g. ingress arrival index) — never by hash-map iteration order or wall-clock.
- **Degenerate / boundary cases are pinned.** Empty/locked book (`V_bid+V_ask = 0` ⇒ `I` undefined ⇒ fall back to `M`, set `degraded`), resync after a gap (re-seed accumulators from the next L2 snapshot; tick-rule seed re-anchored, [§5.2](#52-aggressor-side-sourcing-the-parity-critical-classifier)), partial trailing VPIN bucket (excluded until closed, [§5.3](#53-vpin)) — all handled identically in live and research, because the _fold logic must match `book`'s reconstruction exactly_, itself a parity surface ([RESEARCH §2](./RESEARCH.md)).

### 9.2 Golden-vector tests as a CI gate

Beyond the replay-parity harness ([RESEARCH §4.2](./RESEARCH.md), [CONVENTIONS §6](./CONVENTIONS.md)), each signal ships a **golden-vector test**: a small, committed input event sequence with hand-checked expected feature outputs. The Rust unit test and the Python research implementation both run the golden vector and must produce the pinned outputs (exact for fixed-point, within `ε_sig` for `f64`). This catches a definition change at the unit level _before_ the heavier session-replay parity test runs, and it is the executable form of "the definition is the contract." Golden vectors are part of CI's required gate set ([CONVENTIONS §6](./CONVENTIONS.md): `cargo test` includes golden, then parity replay).

### 9.3 Recording a Rust-only hot-path signal

A signal too hot-path-coupled to reimplement faithfully in Python (the stateful OFI accumulator over exact event ordering; the microprice over the exact in-place book; CVD/VPIN over the exact trade tape and aggressor classification) is **recorded** so Python consumes its output rather than forking the definition:

- The transcode step ([RESEARCH §1.3, §4.3](./RESEARCH.md)) materializes the Rust-computed series into `lake/signals/sig=<name>/asset=<a>/dt=…/part-*.parquet`, timestamped with the same three clocks.
- **Realized:** `navier signals <journal> <out.csv>` is the Rust producer — it folds a recorded session through the shared `signal::Substrate` (`sim::Replay`, the same code live uses) and emits the per-event `FeatureRow` trajectory (microprice/`I^(L)`/OFI/CVD/VPIN/σ). That CSV **is** the authoritative recorded series; `navier-research calibrate` reads it directly to fit the OFI impact slope `β`/R² ([§4.4](#44-price-impact-relation)). The `lake/signals/` Parquet partition is the optional heavier columnar path for multi-day scans.
- Python research reads that authoritative series for the hot-path-only signals; it never reimplements them. This sidesteps reduction-order drift entirely for those signals and is the only sanctioned way a Rust-only signal becomes research-usable.
- The recorder runs **off the hot path** (control plane / dedicated low-priority thread); the engine's only cost is a non-blocking push of an already-normalized event ([RESEARCH §1](./RESEARCH.md), [ADR-0003](./DECISIONS.md#adr-0003)).
- The promotion lifecycle (discover in Python → specify here → implement in `signal` → record output → validate parity within `ε_sig` → calibrate & gate) is owned by [RESEARCH §5](./RESEARCH.md); this doc is step 2's destination — the precise, parity-binding spec.

### 9.4 Signal trait (SKETCH)

```rust
// SKETCH — shape and intent only, not binding (ADR-0004).

/// A feature accumulator: deterministic local update, pure read into the FeatureSnapshot.
pub trait Signal {
    type Output;                          // f64 feature, or a fixed-point Price for the anchor

    fn id(&self) -> SignalId;

    /// Fold one MarketEvent. Deterministic in (prior state, event); no I/O, no alloc,
    /// no clock except `t`. Same event stream from same seed ⇒ same trajectory (the parity property).
    fn update(&mut self, event: &MarketEvent, t: EngineInstant);

    /// Pure projection of current accumulator state. Cached within a tick.
    fn read(&self, a: AssetId) -> Self::Output;

    /// Re-seed after a gap/resync (e.g. from an L2 snapshot). Pinned so live == replay.
    fn reseed(&mut self, snap: &BookSnapshot);
}
```

Multi-output and parameterized signals (`σ(a,h)`, `OFI^(L)`, the `g` table) carry their config (`Horizon` set, `L`/weights, bucket edges) as versioned, injected params — never hard-coded — so the same definition runs in live, sim, and research ([CONVENTIONS](./CONVENTIONS.md), [RESEARCH §5](./RESEARCH.md)).

---

## Open questions

Deliberately deferred — calibrated in [research](./RESEARCH.md) with walk-forward validation, or unverified HL facts to confirm against the live SDK/feed before implementation (per [ADR-0004](./DECISIONS.md#adr-0004)). Cross-referenced from the consuming docs.

**Calibration / definition specifics (research deliverables):**

- **Microprice `g(I,S)` discretization.** `n_I`, `n_S`, the imbalance/spread bucket edges, the Markov-chain estimation details, and table-vs-parametric materialization ([§2.3](#23-the-empirical-stoikov-microprice-gis-a-separate-estimator)). Only the `P_wmid = M + (I−½)·S` identity and the martingale/symmetry definition are settled. Confirm against Stoikov (2018), _Quantitative Finance_ 18(12):1959–1966.
- **Multi-level weights.** `L`, the `w_ℓ` (imbalance) and `u_ℓ` (OFI) weight family and decay `ρ`, and whether to weight by price-distance vs level index ([§3](#3-multi-level-imbalance), [§4.3](#43-multi-level-aggregation)).
- **OFI queue-reallocation rule.** The exact multi-level reallocation decomposition ([§4.2](#42-queue-reallocation-handling-price-moves-across-levels)) is pinned in shape but its edge cases (simultaneous multi-level moves, level insert/delete) need a precise reference implementation shared by `book` and the Python fold before going live.
- **VPIN `V`, `n`, `σ_ΔP`.** Volume bucket size `V` (and unit: notional vs base), bucket count `n`, and the `σ_ΔP` window ([§5.3](#53-vpin); also [RISK Open questions](./RISK.md)).
- **σ horizons.** The concrete `Δt`/half-life behind `Quote`/`Risk`/`Carry`, the estimator family (EWMA / realized / range-based), and per-instrument values ([§6](#6-volatility-σ)). The _contract_ — `σ(AssetId, Horizon)` is always horizon-explicit, AS≡GLFT share one horizon, carry-vs-risk horizons are named and consistent — is settled.
- **Funding forecast model `F_pred`.** Persistence-with-mean-reversion vs a richer within-hour premium-trajectory model ([§7](#7-funding-feature), [FUNDING_CARRY Open questions](./strategy/FUNDING_CARRY.md)).
- **Per-signal `ε_sig`.** The float parity tolerance per signal, set empirically at bring-up ([§9.1](#91-determinism-rules), [RESEARCH §4.3](./RESEARCH.md)). Exact equality remains mandatory for all `base` fixed-point quantities.

**TODO-VERIFY (external HL facts):**

- **HL `WsTrade.side` aggressor semantics ([§5.2](#52-aggressor-side-sourcing-the-parity-critical-classifier)).** Confirm the `side` field reliably denotes the _aggressor_ for CVD/VPIN signing; the parity-identical tick-rule fallback is specified here regardless, with its seed convention pinned. ([venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md))
- **OFI slope `β ≈ 1/(2D)` and R² ([§4.4](#44-price-impact-relation)).** Equity-sample CKS estimates; recalibrate magnitude (and the `D` estimator window) on HL crypto LOBs.
- **VPIN bulk-classification constant ([§5.3](#53-vpin)).** The normal-CDF bulk-volume-classification constant is canon-stated; confirm during calibration.
- **Cross-venue lead-lag leadership ([§8](#8-cross-marketspot-lead-lag)).** Which venue leads BTC/ETH/SOL price discovery is regime-dependent and evolves; re-validate on current data per instrument before trusting any `β_LL`.
- **L4 / queue-position features.** Not in the first-party HL API (L2 + own `orderUpdates` only); queue-position-aware signals stay deferred behind an optional third-party/self-run-node feed ([GLOSSARY](./GLOSSARY.md#l2--l4), [venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md), [DECISIONS Open questions](./DECISIONS.md)).
- **Funding constants ([§7](#7-funding-feature)).** The `±0.0005` clamp, 4%/hr cap, hourly cadence, oracle-price basis, and the `interest` constant — confirm against live HL docs ([FUNDING_CARRY Open questions](./strategy/FUNDING_CARRY.md)).

---

## 10. Decided defaults (dev/paper v1)

These resolve the open items above enough to **build** the substrate. Spec/definition decisions are binding; numeric **priors** are dev/paper values (calibrated later on recorded sessions via the parity harness, then committed as config), not tuned production numbers.

- **Multi-level OFI ([§4.2–4.3](#42-queue-reallocation-handling-price-moves-across-levels)) — DECIDED (spec, v1).** `OFI^(L) = Σ_{ℓ=1..L} w_ℓ · e_ℓ`, where `e_ℓ` applies the best-level event rule ([§4.1](#41-best-level-event-contribution)) to level `ℓ` **by index** (the `ℓ`-th price/size before→after); a level appearing/disappearing at index `ℓ` (book grew/shrank) contributes `+`/`−` its size. This is the Cont et al. multi-level OFI, and it reduces **exactly** to [§4.1](#41-best-level-event-contribution) at `L = 1` — the canonical anchor, verified against the best-level rule in the golden vector. The §4.2 reallocation concern (a mid-book insert/delete shifts indices and can transiently double-count a deeper level) is **accepted for v1**: it touches only deeper levels, is bounded by the decaying weight `w_ℓ`, and the `β`/R² that consumes OFI is calibrated on data regardless. A fully book-aware, price-keyed reference that satisfies §4.2 exactly needs `> L` book state and is a deferred refinement (the earlier windowed price-keyed sketch was dropped — it mishandles the touch boundary and does not reduce to §4.1). Hot-path-only accumulator → Python reads the **recorded output** ([§9.3](#93-recording-a-rust-only-hot-path-signal)), never reimplemented. Reference: CKS (2014); multi-level per Cont et al. (2023). The `β ≈ 1/(2D)` impact slope remains calibration.
- **Multi-level weights `w_ℓ`, `u_ℓ` ([§3](#3-multi-level-imbalance), [§4.3](#43-multi-level-aggregation)) — DECIDED (prior).** Exponential decay `w_ℓ ∝ ρ^(ℓ−1)`, **`ρ = 0.5`, `L = 5`**, by level index (not price-distance) for v1. Same family for `I^(L)` and `OFI^(L)`.
- **VPIN `V` / `n` / `σ_ΔP` ([§5.3](#53-vpin)) — DECIDED (prior).** Bucket unit = **notional USDC** (cross-asset comparable); `V = trailing-day notional / 50` (≈50 buckets/day, ELO convention), per-asset, dev placeholder until a session is recorded; **`n = 50`** buckets in the rolling window; `σ_ΔP` = stdev of bucket close-to-close `ΔP` over those `n` buckets.
- **VPIN BVC constant ([§5.3](#53-vpin)) — DECIDED (resolves TODO-VERIFY).** The bulk-volume classifier uses the **standard-normal CDF** `Z` (Easley–López de Prado–O'Hara 2012), **behind a `Cdf` (sampling) trait** so the distribution is a swappable seam — a Student-`t(df)` impl is a drop-in future tunable, not a code change to VPIN.
- **Trait seams (design) — DECIDED.** Each pluggable policy/decision in the substrate is a trait with a single default impl, not a hard-coded constant: the BVC distribution (`Cdf`), the multi-level weight family (`LevelWeights`, default `ExpDecay`), and the σ estimator family (`VolEstimator`, default `EwmaVol`). Reduces each to its essence and keeps the deferred/calibration choice behind an interface rather than a TODO.
- **Shared accumulator trait (`Reseed`/`Accumulator`) — EVALUATED, deliberately NOT introduced.** A trait unifying `Cvd`/`Ofi`/`MultiOfi`/`Vpin`/`Sigma` was considered (SIGNALS §9.4 sketch) and skipped: their `update` inputs are heterogeneous (signed trade vs book touch vs top-`L` levels vs mid), `reseed` takes different args (or none, or does not exist for σ), and — decisively — **nothing consumes them polymorphically**: the `Substrate` holds each concretely with a distinct role. A unifying trait would be an abstraction with no caller (trait-for-trait's-sake), which the "be judicious" rule guards against. The genuine *policy* seams inside the accumulators (`Cdf`, `LevelWeights`, `VolEstimator`) are where traits earn their keep; the accumulators themselves stay concrete. Revisit only if a dynamic signal registry / hot-reloadable signal set appears.
- **σ estimator + horizons ([§6](#6-volatility-σ)) — DECIDED (estimator binding, half-lives prior).** **EWMA** of mid log-returns, sampled on each BBO/touch change, with time-aware decay `λ = 2^(−Δt/halflife_h)` (per §6; true half-life — `λ = ½` at `Δt = halflife`; deterministic under irregular spacing). Half-lives **`Quote = 10s`, `Risk = 60s`, `Carry = 1800s`**; σ exposed in price units (`√v · mid`). Behind a `VolEstimator` seam (`EwmaVol` default) so realized-vol / range-based estimators are drop-ins. AS≡GLFT share `Quote` (settled).
- **Cross-venue lead-lag ([§8](#8-cross-marketspot-lead-lag)) — DECIDED: deferred (scope).** Not built in this pass: it feeds only PREDICTION (out of scope), needs net-new external WS ingestion + a `cross_venue/` recording schema, and the leading venue is regime-dependent (TODO-VERIFY). Revisit with PREDICTION; if pursued, ingest Binance + OKX + Coinbase, record under `cross_venue/`, fit `β_LL` with Hayashi–Yoshida.

Still genuinely open (need recorded data or a venue confirmation, not a v1 default): the `β`/R² impact magnitude, the exact per-asset `V`, HL `WsTrade.side` aggressor semantics, funding constants, and L4/queue-position features.
