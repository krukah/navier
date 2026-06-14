# Short-Horizon Prediction

> Status: design pass (docs-first, per [ADR-0004](../DECISIONS.md#adr-0004)). Rust shown here is **SKETCH** only — trait/type shapes, illustrative, not compiled, not binding at field level.
> Canon: see the design canon and [../GLOSSARY.md](../GLOSSARY.md). Siblings: [../RUNTIME.md](../RUNTIME.md), [../HYPERLIQUID.md](../venue/HYPERLIQUID.md), [../FRAMEWORK.md](./FRAMEWORK.md), [./MARKET_MAKING.md](./MARKET_MAKING.md), [./CARRY.md](./FUNDING_CARRY.md), [../SIGNALS.md](../SIGNALS.md), [../RISK.md](../RISK.md), [../OMS.md](../OMS.md), [../RESEARCH.md](../RESEARCH.md).

## 0. Thesis

PREDICTION is the third edge thesis ([ADR-0006](../DECISIONS.md#adr-0006)) and a first-class peer of MM and CARRY. Its job is **short-horizon directional inference** — sub-second to a few seconds — from microstructure: where is the fair value about to go, and is the flow hitting our quotes toxic? It does not invent a separate price feed or a separate book; it consumes the same `FeatureSnapshot` every strategy sees and produces `QuoteIntent`s like any other strategy, composed by the Allocator (see [../FRAMEWORK.md](./FRAMEWORK.md)).

The thesis decomposes into two distinct uses of the same signals, and the doc keeps them distinct throughout:

1. **Skew/size the composed quotes (primary, maker-only).** PREDICTION's dominant value is _defensive_: it reduces the [adverse selection](../GLOSSARY.md#adverse-selection) the MM eats. The Glosten–Milgrom loss a maker suffers is precisely the loss to flow that knew where the price was going; if PREDICTION sees that move coming half a beat early, it shades the microprice-centered ladder away from the toxic side and pulls/widens the side about to be picked off. This composes _inside_ the MM's quoting — it nudges the [reservation price](../GLOSSARY.md#reservation-price) and asymmetrically sizes the ladder, it does not open new orders. No taker fee, no new inventory mandate.
2. **Drive standalone taker entries (secondary, tightly budgeted, distinct strategy).** When conviction × expected edge exceeds [taker fee](../GLOSSARY.md#maker--taker) + expected adverse-selection cost + expected slippage, PREDICTION may emit a tightly-budgeted [IOC](../GLOSSARY.md#ioc-immediate-or-cancel) taking intent to capture the predicted move directly. This is a separate, independently toggle-able strategy instance (a distinct `StrategyId`) that happens to share the same signal substrate — it is not the MM crossing its own spread.

Both uses are _the same researched function of the same features_; only the consumption differs. That is the whole point of the intent-level composition model: PREDICTION expresses a desired exposure tilt and a desired skew, and the Allocator decides whether that materializes as a shaded maker ladder, a netting against MM/CARRY inventory, or (for the taking instance) an aggressive IOC.

### Latency reality

The canon framing is load-bearing here more than anywhere else. The venue is reached over WebSocket/REST across the public internet; RTT to the matching engine dominates the wire (tens of ms), and we are _not_ colocated in the matching engine. This bounds what "prediction" can mean for navier:

- **We cannot win a latency race against a colocated picker-off.** A directional signal whose entire edge decays inside one RTT is unharvestable for us — by the time our IOC lands, the move is gone and we are the toxic flow's counterparty. PREDICTION's tradable horizon must be **long enough to survive a round trip to HL with headroom**, and the research evaluation must measure edge _net of a realistic RTT-shifted entry_, not at the signal timestamp.
- **The cross-venue lead-lag edge is therefore mostly defensive, not offensive.** When Binance/Coinbase jump and HL has not yet, a colocated arber will lift HL's stale quotes faster than we can. We cannot reliably _take_ that gap; we _can_ avoid being the stale quote that gets lifted. So lead-lag's first-class use is widening/pulling the lagging-side quote (a Glosten–Milgrom defense), and only its slower, higher-conviction component is a candidate for taking.
- **Determinism over speed.** navier's edge is determinism, low jitter, reliability, and headroom ([RUNTIME](../RUNTIME.md) [jitter budget](../GLOSSARY.md#jitter-budget)) — never being our own bottleneck. PREDICTION's signal computation runs allocation-free in the engine spin loop so that during a volatility burst (exactly when these signals fire) we do not stall. A prediction signal that adds tail latency to the hot loop is self-defeating.

Write everything below to this frame: PREDICTION harvests the part of short-horizon structure that _survives our RTT_, and spends most of its value reducing adverse selection rather than chasing alpha.

---

## 1. The four feature families

All four are computed once per affected event in `navier-signal` into the shared `FeatureSnapshot` (see [../SIGNALS.md](../SIGNALS.md)); every strategy reads the same values, so MM, CARRY, and PREDICTION see one consistent fair value. Definitions here are the **parity contract** ([ADR-0003](../DECISIONS.md#adr-0003)): the live Rust signal must equal the Python/Polars research definition within a documented tolerance, or read the recorded Rust output (see [../RESEARCH.md](../RESEARCH.md) §4.3). Formulas restate the canon; full derivations and citations live in [../SIGNALS.md](../SIGNALS.md) and [../RESEARCH.md](../RESEARCH.md).

### 1.1 Order-Flow Imbalance (Cont–Kukanov–Stoikov)

[OFI](../GLOSSARY.md#ofi-order-flow-imbalance) measures net flow at the _limit-order queues_ (not executions). Per-event contribution `e_n` from changes in the best bid/ask: an increase in best-bid size or an up-move of the best bid adds `+size`; a decrease or down-move subtracts; symmetric with opposite sign on the ask. `OFI_k = Σ e_n` over interval `k`. Contemporaneous mid change is linear in OFI:

```
ΔP_k = β · OFI_k + ε_k,    β ≈ 1/(2·D)
```

`D` = order-book depth (avg queue size). The `β ≈ 1/(2D)` slope and the reported R² (~65–70%) are **equity-sample** estimates — recalibrate for crypto LOBs (**TODO-VERIFY**, flagged in canon). For PREDICTION we use the **multi-level** extension: OFI accumulated across the top `L` levels (depth-weighted), because crypto books are thin and best-level-only OFI is noisy. The multi-level definition (level weighting, how price moves reallocate queue across levels) is a spec'd parity surface — pin it in [../SIGNALS.md](../SIGNALS.md) before it goes live.

OFI is the _most_ tradable PREDICTION feature for us because it is endogenous to HL's own book: it does not require a cross-venue feed and its contemporaneous-impact relationship gives a short forward-predictive tail that can survive an RTT when the imbalance is large and persistent. It is also the cleanest input to MM skew.

### 1.2 Trade-flow / CVD

[CVD](../GLOSSARY.md#cvd-cumulative-volume-delta--trade-flow) is signed cumulative _executed_ volume: buy-initiated minus sell-initiated, from the public `trades` stream's aggressor flag. Distinct from OFI (queue events) and VPIN (normalized toxicity). PREDICTION uses CVD and its short-window derivative as a realized-aggressor-pressure signal: sustained one-sided lifting/hitting precedes continuation more often than not at sub-second horizons, and a CVD/OFI _divergence_ (price not moving despite one-sided trades, or vice versa) is itself informative.

```
CVD_t = Σ_{trades ≤ t} side · size      (side = +1 buy-initiated, −1 sell-initiated)
flow_w = CVD_t − CVD_{t−w}              (signed flow over window w)
```

Aggressor classification: HL prints carry a `side` field denoting the aggressor per the WS schema; use it directly rather than tick-rule inference where its reliability for CVD signing holds (**TODO-VERIFY** exact HL trade-side semantics and aggressor reliability against the live feed — see [../venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)). Where the venue field is ambiguous, the research definition and the Rust definition must use the _identical_ fallback classifier (tick-rule / bulk-volume), pinned in [../SIGNALS.md](../SIGNALS.md), before go-live — or parity breaks.

### 1.3 Book-pressure / microprice drift

The [microprice](../GLOSSARY.md#microprice) `P_micro = M + g(I,S)` is the canonical quote-centering anchor and a _martingale_ — by construction it does not predict its own future. PREDICTION does not re-predict the microprice level; it uses the **drift and the imbalance state** as conditioning information:

- **Microprice − mid divergence** (`P_micro − M = g(I,S)`): how far the imbalance-adjusted fair value has pulled off the naive mid. A large, persistent divergence is book pressure the mid has not yet absorbed.
- **Short-horizon microprice drift** (`P_micro,t − P_micro,t−w`): a smoothed momentum term over the same fair value the MM quotes around, so PREDICTION's skew is expressed in the same units as the reservation price it nudges.
- **Imbalance `I` and its rate of change**: the raw book-pressure input feeding `g`.

These are deliberately the _same_ quantities the MM uses; PREDICTION adds the temporal-derivative view that a single-tick snapshot does not expose. Keeping the fair value shared (not a parallel PREDICTION-only microprice) is what lets the Allocator compose a single coherent skew.

### 1.4 Cross-market / spot lead-lag

The [lead-lag](../GLOSSARY.md#lead-lag) signal: the leading venue's microprice as an _exogenous_ fair-value nudge for HL, and lagging HL quotes treated as toxic exposure (the Glosten–Milgrom channel). In BTC/ETH/SOL, the deepest CEX spot/perp books (e.g. Binance, Coinbase, OKX, Bybit) and CME futures lead price discovery; HL, as a comparatively younger perp venue, frequently lags on fast moves. **TODO-VERIFY:** which venue leads is regime- and instrument-dependent and evolves over time — the 2021-era "CME leads BTC" finding (canon RESEARCH) must be re-validated on current data per traded instrument before any lead-lag beta is trusted live (flagged in canon open items and [../GLOSSARY.md](../GLOSSARY.md)).

```
exogenous fair value nudge:  Δ_lead = P_micro^lead − P_micro^HL   (contemporaneous basis)
lead-lag skew:               proportional to β_LL · Δ_lead, with horizon-decayed weight
```

Critical mechanics:

- **Async ticks ⇒ Hayashi–Yoshida.** Cross-venue ticks are asynchronous and sparse; estimating the lead-lag relationship by naive resampling biases the covariance. Research uses the **Hayashi–Yoshida** estimator (async-tick-correct) to fit `β_LL` and the lead time; this is a research-layer computation, not a hot-path one (see [../RESEARCH.md](../RESEARCH.md)).
- **External feed = recorder/sim obligation.** The leading-venue microprice is an external input. Per the recorder contract ([../RESEARCH.md](../RESEARCH.md) §1.1, `cross_venue/`), if it is not recorded it cannot be replayed and _any_ backtest of lead-lag is fiction. The recorder must subscribe to and capture these feeds with the same three-clock discipline (monotonic + wall + venue) so cross-venue alignment is reconstructable.
- **Live ingestion is a control-plane concern.** Cross-venue WS feeds ingress on the tokio control plane like HL feeds, normalize to `navier-core` types, and cross the ingress ring as `MarketEvent`s; PREDICTION sees them in the same `FeatureSnapshot`. They are an _additional external dependency_ — their disconnection is a [connectivity-state](../GLOSSARY.md#kill-switch--connectivity-state) input to [../RISK.md](../RISK.md): if the lead feed is stale, the lead-lag signal must decay to zero (a stale lead is worse than no lead — it is a confident wrong answer).

---

## 2. From features to a signal: the PREDICTION model

PREDICTION combines the four families into a single per-instrument **directional signal** `s ∈ ℝ` (sign = direction, magnitude = conviction) plus a **confidence/horizon** estimate. The combination is a _researched function_, fit in Python and mirrored in Rust for parity — not hand-tuned constants in the live code.

The default form is deliberately simple and linear, because (a) linear-in-OFI impact is the literature-grounded relationship, (b) microstructure signal is dominated by feature/input quality over model complexity (canon RESEARCH: recent crypto-LOB work finds inputs dominate added network depth), and (c) a linear blend is trivially parity-checkable and interpretable under walk-forward scrutiny:

```
s_t = β_OFI · OFI_t^{(L)}        // multi-level OFI, depth-normalized
    + β_CVD · flow_{w}           // signed trade-flow over window w
    + β_MD  · drift(P_micro)_w   // microprice drift over window w
    + β_LL  · Δ_lead_t           // lead-lag basis, weighted by lead-feed freshness
```

with all features standardized (rolling z-score) so the betas are comparable and the blend is scale-free across instruments of different tick/volatility. A nonlinear head (gradient-boosted trees, a small temporal CNN à la DeepLOB) is a _research_ option evaluated against the linear baseline; it is promoted to live only if it beats the linear blend _out-of-sample, net of RTT and fees, by a margin that survives the significance tests in §5_ — and only if it can be expressed as a fixed, allocation-free forward pass on the hot path. The bar to add model complexity is deliberately high.

Conviction and horizon are first-class outputs, not afterthoughts:

- **Conviction** `|s_t|` (calibrated to an expected forward return, not a raw score) gates the taking instance (§3.2) and scales the skew magnitude (§3.1).
- **Horizon** `h` (the lag at which the predicted edge is expected to realize) must exceed our RTT with headroom for a _taking_ decision; for _skewing_ there is no RTT gate (we are already resting), only the requirement that `h` outlast the requote cadence so the skew is not stale before it acts.

> **SKETCH** — PREDICTION's signal output in the `FeatureSnapshot` (illustrative, not binding):
>
> ```rust
> // navier-signal — written into FeatureSnapshot per tick, no allocation
> pub struct PredictionSignal {
>     pub asset: AssetId,
>     pub score: f64,          // s_t, signed; standardized blend
>     pub expected_ret: f64,   // calibrated forward return at horizon h (for edge gating)
>     pub conviction: f64,     // |score| mapped to a calibrated confidence in [0,1]
>     pub horizon_ms: u32,     // h: expected realization lag
>     pub lead_fresh: bool,    // false ⇒ β_LL contribution decayed to 0 (stale lead feed)
> }
> // Floats live only inside signal math (canon convention); strategies convert to
> // tick/lot-valid Price/Qty newtypes before any QuoteIntent leaves the strategy.
> ```

The betas, windows `w`, level count `L`, z-score lookbacks, conviction calibration, and horizon `h` are all **calibrated in research** ([../RESEARCH.md](../RESEARCH.md)), committed as versioned config, and injected as `Strategy::Params`. **No fitted parameters appear in this doc or in the live source** — only the shapes.

---

## 3. From signal to intents: the two consumption paths

PREDICTION implements the `Strategy` trait like any other strategy: pure function of `(FeatureSnapshot, inventory view, params) → QuoteIntents`, never touching the venue/OMS/risk or other strategies (see [../FRAMEWORK.md](./FRAMEWORK.md)). The two uses from §0 are two strategy instances with different `StrategyId`s and different `Params`, sharing the same signal.

### 3.1 Skew/size path (maker, primary)

The skewing instance emits **no new orders of its own**. It expresses its view as:

1. A **reservation-price nudge** the Allocator folds into the MM's microprice-centered ladder: shade the fair value the MM quotes around by an amount proportional to `s_t` (capped). Mechanically identical to how CARRY folds funding into the reservation price ([./CARRY.md](./FUNDING_CARRY.md)) — PREDICTION and CARRY both bias the same anchor, MM quotes around the composed result.
2. An **asymmetric size/width tilt**: on the side the signal says is about to be picked off, _widen and/or shrink_; on the favorable side, optionally tighten/grow within MM's risk envelope. This is the direct Glosten–Milgrom defense — make the toxic side expensive to hit and the benign side attractive.
3. A small **`target_inventory` tilt** (signed) toward the predicted direction, so the Allocator nets PREDICTION's desired exposure against MM/CARRY rather than running it as separate orders.

Expressed as `QuoteIntent`s with `maker_only = true` and an [`Urgency`](../GLOSSARY.md#urgency) that tells the Allocator/OMS this is a skew to prioritize and the OMS how eagerly to requote. The composition is the canon's headline correlation benefit: _prediction skews MM quotes_; the result is one shared maker ladder per instrument, not three.

### 3.2 Taker path (IOC, secondary, tightly budgeted)

The taking instance emits an [IOC](../GLOSSARY.md#ioc-immediate-or-cancel) `QuoteIntent` (`maker_only = false`) only when the **expected-edge inequality** clears, evaluated on the _RTT-shifted_ signal:

```
take iff   conviction · E[move over h | s_t]   >   taker_fee
                                               + E[adverse_selection]
                                               + E[slippage / walk-the-book impact]
                                               + RTT_decay(h)
```

`RTT_decay(h)` is the expected erosion of edge over one round trip — the term that makes most "signals" untradeable for us and that the research evaluation must include (§5). Every term on the right is a real cost; navier is structurally a maker (it quotes [Alo](../GLOSSARY.md#alo-add-liquidity-only--maker-only--post-only) and takes only here), so a taker entry must out-earn the spread it gives up plus the fee it pays.

Hard constraints on the taking instance, enforced downstream by [../RISK.md](../RISK.md) and the [Allocator](../GLOSSARY.md#allocator--portfolio):

- **Tight per-instrument and aggregate taker budget**: max taker notional per interval, max concurrent prediction-driven exposure, separate from MM/CARRY budget. Taker flow burns the spread and rate-limit/IP weight; it is rationed.
- **Reduce-only awareness**: a taking entry that would _increase_ gross exposure beyond the predicted-direction budget is clamped; one that reduces unwanted inventory in the predicted direction is favored (it composes with the MM's own inventory mean-reversion).
- **No taking during degraded connectivity or stale lead feed**: if HL or any contributing external feed is stale/disconnected, conviction collapses and the inequality cannot clear (see [../RISK.md](../RISK.md) connectivity state). A stale signal must never authorize crossing the spread.
- **Composability, not contradiction**: the Allocator nets the taking instance's intent against resting MM/CARRY intents (opposing same-address orders resolve via [STP expire-maker](../GLOSSARY.md#stp-self-trade-prevention--expire-maker), never wash). PREDICTION cannot fight the rest of the book; composition is deterministic and documented in [../FRAMEWORK.md](./FRAMEWORK.md).

### 3.3 Strategy surface

> **SKETCH** — PREDICTION as two instances over one signal (illustrative, not binding):
>
> ```rust
> // navier-strategy::prediction
> pub struct PredictionParams {
>     pub betas: Betas,            // β_OFI, β_CVD, β_MD, β_LL (from research config)
>     pub windows: Windows,        // w per feature, z-score lookbacks, level count L
>     pub skew_cap: Bps,           // max reservation-price nudge from this strategy
>     pub mode: PredMode,          // Skew { .. } | Take { budget, edge_floor }
>     pub conviction_to_ret: Calibration,  // |s| → E[forward return]
> }
> pub enum PredMode { Skew, Take }
>
> pub struct Prediction { id: StrategyId, params: PredictionParams }
>
> impl Strategy for Prediction {
>     type Params = PredictionParams;
>     fn id(&self) -> StrategyId { self.id }
>     fn on_features(&mut self, snap: &FeatureSnapshot<'_>, inv: &InventoryView, out: &mut IntentBuf) {
>         let sig = snap.prediction(self.id_asset());   // shared PredictionSignal, no recompute
>         match self.params.mode {
>             PredMode::Skew => { /* emit maker_only skew + target_inventory tilt */ }
>             PredMode::Take => { /* emit IOC iff edge inequality clears on RTT-shifted sig */ }
>         }
>     }
>     fn target_inventory(&self, snap: &FeatureSnapshot<'_>) -> SignedQty { /* directional tilt */ }
> }
> ```

The same `Prediction` type is instantiated twice (a `Skew` instance and an optional `Take` instance) with distinct `StrategyId`s; both consume the _same_ `PredictionSignal` from the `FeatureSnapshot` — the signal is computed once in `navier-signal`, never per strategy.

---

## 4. Research methodology: horizon, labeling, evaluation

Per [ADR-0003](../DECISIONS.md#adr-0003), the predictive _content_ is discovered, labeled, and evaluated entirely in the Python/Polars research layer ([../RESEARCH.md](../RESEARCH.md)); the live Rust signal merely _mirrors the researched feature definition_ for parity. This section specifies the methodology — not fitted numbers.

### 4.1 Horizon

Horizon selection is the first decision and is constrained by latency reality (§0):

- Evaluate edge across a grid of horizons (e.g. 100ms → 5s). For each, measure predictive content _net of an RTT-shifted entry_: the realized forward return from `t + RTT` to `t + RTT + h`, not from `t`. A signal that only predicts the `[t, t+RTT]` window is unharvestable and must be reported as such.
- The **skew** use can exploit shorter horizons than the **take** use, because a resting quote is already in the book — skew only needs `h` to outlast the requote cadence. The **take** use needs `h ≫ RTT` with margin. Report the two horizon regimes separately.
- Horizon is a _fit_ parameter, not a constant — chosen per instrument and per feature in walk-forward (§5), committed as config.

### 4.2 Labeling

Labels are forward-looking returns of the **microprice** (the fair value we actually quote around), not last-trade or mid, to avoid bid-ask-bounce contamination:

```
label_t^{(h)} = ( P_micro,{t+h} − P_micro,{t} ) / P_micro,{t}        // regression target
sign label    = sign(label_t^{(h)})                                  // classification target
```

Methodology guards:

- **Triple-barrier / horizon-barrier labeling** for the take use: a label resolves at whichever comes first — a profit barrier, a stop barrier, or the horizon `h` — so the label reflects what a real bounded-risk taker would capture, not an unrealizable peak-to-trough move.
- **Cost-aware labels** for the take use: subtract fees, expected adverse selection, and slippage from the label so the model is trained to predict _net tradable_ edge, not gross price change. A model trained on gross returns will systematically over-trade.
- **No look-ahead.** Labels and features are strictly separated in time; the microprice at `t+h` never leaks into features at `t`. Cross-venue features at `t` use only lead-venue data with venue/wall timestamps `≤ t` after the recorded feed delay — reconstructed from the recorder's three clocks, not from idealized synchronous ticks.

### 4.3 Evaluation

Evaluation is **walk-forward, out-of-sample, cost-and-latency-aware**, and reports trading-relevant metrics, not just statistical fit:

- **Walk-forward only.** Strict train → validate → test separation, rolling forward in time; never report in-sample fit as expected live edge. This mirrors the calibration discipline already stated in [../RESEARCH.md](../RESEARCH.md) §2 for the AS/GLFT params.
- **Net-of-cost, net-of-RTT.** Every reported edge passes through the §3.2 cost stack: taker fee (**TODO-VERIFY** sign/value of HL maker, taker ≈ 4.5bps per glossary), expected adverse selection, slippage, and RTT decay. Gross IC/R² is diagnostic only.
- **Realistic fills.** For the take use, simulate entries/exits through `navier-sim`'s conservative fill model (latency injection, queue-position lower bound, endogenous adverse selection — [../RESEARCH.md](../RESEARCH.md) §3.1) so reported PnL is not the backtest lie of free instant fills.
- **Metrics.** Information coefficient and directional accuracy _by horizon_; net Sharpe / hit-rate / average net edge per signal after costs; turnover and capacity (does the edge survive the size we would actually trade?); decay curve of edge vs. lag (the empirical RTT-headroom check).

---

## 5. Overfitting defenses and significance testing

Short-horizon microstructure prediction is the single easiest place in this system to fool oneself: thousands of features, millions of events, and a backtester that pays you for hindsight. The defenses are first-class, not optional, and a signal does not earn the hot path without clearing them (the §6 promotion gate enforces it).

- **Walk-forward / purged CV with embargo.** Out-of-sample by construction; purge overlapping label windows and embargo a gap around each split so a label at the train/test boundary cannot leak via its forward horizon. (Standard López de Prado discipline — the same author whose VPIN navier uses for toxicity.)
- **Deflated / multiple-testing-aware significance.** When `N` feature/horizon/parameter combinations are searched, the best in-sample Sharpe is upward-biased; report a **deflated Sharpe ratio** (or equivalently a multiple-testing-corrected p-value / Bonferroni-style haircut) that accounts for `N`. A nominally "significant" signal found after a 500-config sweep is usually noise.
- **Combinatorial purged CV** to estimate the _distribution_ of out-of-sample performance, not a single path, and to compute the probability of backtest overfitting (PBO). A signal whose PBO is high is rejected regardless of its headline Sharpe.
- **Block bootstrap / stationary bootstrap** of net-PnL to put confidence intervals on the edge that respect autocorrelation (i.i.d. bootstrap overstates significance for serially correlated microstructure returns).
- **Regime robustness.** Report edge separately across volatility regimes, sessions (Asia/EU/US), and per instrument. A signal that only works in one regime or one instrument is a regime bet, labeled as such, sized accordingly — not a general edge.
- **Feature parsimony bias.** Prefer the linear blend (§2) and the smallest feature set that clears significance. Each added feature/parameter raises the multiple-testing haircut it must overcome. Model complexity must _beat the deflated baseline_, not the raw baseline.
- **Lead-lag-specific guard.** Cross-venue leadership is regime-dependent and decays as venues mature (**TODO-VERIFY**, canon). Re-fit `β_LL` on a rolling window, monitor live for leadership flips, and decay the lead-lag contribution if the recently-realized lead-lag relationship degrades. A frozen lead-lag beta is a latent liability.
- **Live-vs-research drift monitor.** After promotion, continuously compare live realized edge against the research-expected edge (the recorder makes this measurable). Persistent shortfall trips a review and can auto-disable the strategy instance via [../RISK.md](../RISK.md). The fill model is conservative precisely so live should not _under_-perform a faithful backtest; if it does, the signal or the model is wrong.

These tests are computed in the research layer and their pass/fail status is a recorded artifact attached to each candidate signal version.

---

## 6. Parity and promotion

PREDICTION rides the exact promotion lifecycle in [../RESEARCH.md](../RESEARCH.md) §5 — there is no special path. Summarized against this strategy's specifics:

1. **Discover in Python** on `lake/` data (including `cross_venue/` for lead-lag). Measure OFI→Δmicroprice, CVD/divergence, microprice drift, and Hayashi–Yoshida lead-lag with the §4–§5 methodology.
2. **Specify** the feature definitions precisely enough to implement identically in Rust — windows, level count `L`, z-score lookbacks, the exact OFI multi-level reallocation rule, aggressor classification fallback, and the lead-feed freshness/decay rule. This spec is the parity contract; it belongs in [../SIGNALS.md](../SIGNALS.md).
3. **Implement in `navier-signal`** — allocation-free, in the spin loop, writing `PredictionSignal` into the `FeatureSnapshot`. Same windows, same tie-breaks, same gap/resync handling as the spec.
4. **Record the Rust output** to `lake/signals/sig=prediction/` via the transcode, so Python consumes the authoritative Rust-computed series for the hot-path-only stateful accumulators (OFI over exact event ordering) rather than reimplementing them ([../RESEARCH.md](../RESEARCH.md) §4.3).
5. **Validate parity** — Rust-computed = Python-computed within `ε_sig`; exact equality for any `navier-core` fixed-point quantity that reaches an intent.
6. **Calibrate, significance-test, and gate** — fit betas/windows/horizons/conviction calibration, clear §5, commit as versioned config, and let the replay-parity harness ([../RESEARCH.md](../RESEARCH.md) §4.2) guard against future drift. Both PREDICTION instances (Skew, Take) and the Allocator composition run under replay parity, so the _composed_ behavior (prediction skewing MM, netting against CARRY) is itself regression-gated.

Cross-venue lead-lag has one extra obligation already stated: the external feeds **must be recorded** or its backtest is fiction ([../RESEARCH.md](../RESEARCH.md) §1.1, §6). No lead-lag edge is reported, and no lead-lag taking is enabled, on un-recorded feeds.

---

## 7. How PREDICTION composes with MM and CARRY

The three theses are distinct in objective but compose cleanly at the intent level (ADR-0002/0006), and PREDICTION is the connective tissue:

- **PREDICTION → MM**: the canonical correlation benefit. PREDICTION's skew nudges the same reservation price MM quotes around and asymmetrically sizes the ladder; the result is one shaded maker book per instrument, with PREDICTION reducing the adverse selection MM would otherwise eat. See [./MARKET_MAKING.md](./MARKET_MAKING.md) (adverse-selection widening and microprice anchor).
- **PREDICTION ↔ CARRY**: both bias the shared reservation price and `target_inventory`. CARRY tilts toward the funding-collecting side; PREDICTION tilts toward the predicted direction; the Allocator nets the two desired exposures into one target. When they agree, the tilt reinforces; when they conflict, the Allocator's explicit priority/weighting policy resolves it deterministically. See [./CARRY.md](./FUNDING_CARRY.md).
- **All three → Allocator → Risk → OMS**: composition happens once, deterministically, in the [Allocator](../GLOSSARY.md#allocator--portfolio); the composed target passes through [../RISK.md](../RISK.md) (which can clamp/scale/veto PREDICTION's taking budget and force defensive widening on toxicity/connectivity) before the [OMS](../OMS.md) diffs it into a minimal `OrderPlan`. PREDICTION never reaches the wire itself.

VPIN/toxicity ([../GLOSSARY.md](../GLOSSARY.md#vpin--toxicity)) sits adjacent: it is computed in the same `navier-signal` substrate and is primarily a _defensive_ trigger owned by MM/RISK (widen/pull on one-sided informed flow). PREDICTION and VPIN are complementary — PREDICTION says _which way_, VPIN says _how toxic_ — but they are distinct signals (VPIN is a normalized toxicity gauge, not a directional predictor) and must not be conflated.

---

## Open questions

- **Tradable horizon vs. RTT (the core uncertainty).** Whether any cross-venue lead-lag edge survives our public-internet RTT to HL with enough headroom to _take_ (vs. only to defend) is an empirical question to settle on recorded data per instrument. Default posture until proven: lead-lag is defensive (skew/pull), not offensive. Deferred to research bring-up.
- **Cross-venue feed set and ingestion.** Exactly which leading venues to subscribe to (Binance/Coinbase/OKX/Bybit/CME), via which connectivity, with what normalization, and how their disconnection feeds RISK connectivity state — deferred. The recorder obligation (`cross_venue/`) is settled; the operational feed list is not.
- **TODO-VERIFY: HL trade-side / aggressor semantics.** Exact meaning and reliability of the trade-side field on HL public prints, and the parity-identical fallback classifier where it is ambiguous — confirm against the live feed/SDK ([../HYPERLIQUID.md](../venue/HYPERLIQUID.md)).
- **TODO-VERIFY: cross-venue leadership.** Which venue leads BTC/ETH/SOL price discovery is regime-dependent and evolves; re-validate on current (2025–2026) data per instrument before trusting any `β_LL` (canon open item, [../GLOSSARY.md](../GLOSSARY.md) lead-lag).
- **TODO-VERIFY: OFI slope and crypto recalibration.** `β ≈ 1/(2D)` and the ~65–70% R² are equity-sample estimates; recalibrate the multi-level OFI impact on HL crypto LOBs (canon open item).
- **TODO-VERIFY: maker fee sign / full fee schedule.** The §3.2 take-edge inequality and any net-of-cost evaluation depend on it; confirm against the live HL fee schedule (taker ≈ 4.5bps per glossary; maker sign **TODO-VERIFY**).
- **Multi-level OFI definition.** Level count `L`, depth-weighting, and the exact rule for reallocating queue across levels on a price move — a parity-critical spec deferred to [../SIGNALS.md](../SIGNALS.md) bring-up.
- **Model class.** Linear blend (default) vs. a nonlinear head (GBT / temporal CNN). The bar for promotion is a deflated, net-of-cost, out-of-sample improvement that is also expressible as a fixed allocation-free hot-path forward pass; whether any nonlinear model clears it is deferred to research.
- **Significance thresholds.** Concrete deflated-Sharpe / PBO / minimum-net-edge cutoffs for promotion are deferred to research bring-up; the _methodology_ (§5) is settled, the _numbers_ are not (consistent with no fitted params in this pass).
- **Taker budget sizing.** Per-instrument and aggregate taker-notional caps, edge-floor, and how taker rate-limit/IP-weight budget is partitioned from MM/CARRY — deferred to [../RISK.md](../RISK.md) and the Allocator budget policy.
- **Conviction calibration.** Mapping `|s_t| →` expected forward return (so the take inequality is in real units) — method (isotonic / binned / parametric) deferred to research.
