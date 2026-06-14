# Market Making Strategy (Strategy #1)

> Status: design pass (docs-first, per [ADR-0004](../DECISIONS.md#adr-0004)). Every Rust block here is a **SKETCH** — illustrative trait/type shape, not compiled, not binding at field level.
> Canon: terminology is defined once in [../GLOSSARY.md](../GLOSSARY.md) and used verbatim. Siblings: [../FRAMEWORK.md](./FRAMEWORK.md) (Strategy trait + Allocator), [../SIGNALS.md](../SIGNALS.md) (`navier-signal` / `FeatureSnapshot`), [../RISK.md](../RISK.md) (`navier-risk` gate), [../OMS.md](../OMS.md) (diffing/requote), [../HYPERLIQUID.md](../venue/HYPERLIQUID.md) (wire correctness), [../RUNTIME.md](../RUNTIME.md) (hot-path contract), and the peer strategies [./CARRY.md](./FUNDING_CARRY.md) and [./PREDICTION.md](./PREDICTION.md).

This is the spec for `mm`, the spread-capture + inventory-management strategy: the first concrete implementor of the `Strategy` trait in `navier-strategy` ([ADR-0002](../DECISIONS.md#adr-0002), [ADR-0006](../DECISIONS.md#adr-0006)). It is a pure function of `(FeatureSnapshot, InventoryView, params) → QuoteIntents`. It never touches the venue, the OMS, `navier-risk`, or the other strategies; composition with `carry` and `prediction` happens once, downstream, in the Allocator ([../FRAMEWORK.md](./FRAMEWORK.md)).

## 0. Frame

The win available to `navier` is not tick-to-trade speed — venue RTT over the public internet dominates the wire ([../RUNTIME.md](../RUNTIME.md) §0). The MM's job is therefore to quote a fair value it actually believes, skew that quote to mean-revert inventory, widen _correctly_ against adverse selection, and requote with low jitter so it is never the stale quote that gets picked off because _we_ stalled. Every formula below serves that: a defensible reservation price, a spread that prices in both inventory risk and toxic flow, and requote logic cheap enough to fire on every meaningful book change without exhausting the rate-limit budget.

The MM is always-on. That single fact selects the math: the finite-horizon Avellaneda–Stoikov terminal-time term is the wrong default, and the Guéant–Lehalle–Fernández-Tapia (GLFT) stationary limit is the right one. AS is the pedagogical anchor and the source of the inventory-skew intuition; GLFT is what we run.

---

## 1. Theory

### 1.1 Fair value: microprice, not mid

The MM centers quotes on the **microprice** (`P^micro`), not the raw mid. The microprice is `navier`'s canonical quote-centering anchor (see [../GLOSSARY.md](../GLOSSARY.md#microprice) and [../SIGNALS.md](../SIGNALS.md)). It is computed once per affected event in `navier-signal` and read from the `FeatureSnapshot`; the MM never recomputes it.

Definitions (best-level imbalance `I`, mid `M`, spread `S`):

```
I      = V_bid / (V_bid + V_ask)              # top-of-book queue imbalance, in [0,1]
M      = (P_bid + P_ask) / 2
S      = P_ask - P_bid
P_wmid = I*P_ask + (1-I)*P_bid = M + (I - 1/2)*S      # weighted/micro mid, tilts to heavy side
P^micro = M + g(I, S)                          # Stoikov: limit of E[M_{t+i} | I_t, S_t]
```

`g(I,S)` is **not** closed-form: Stoikov estimates it from a discrete Markov chain on `(imbalance, spread)` states and shows `P^micro` is a martingale (it does not predict its own drift) yet beats both `M` and `P_wmid` as a short-horizon predictor of future mid. For `navier`, `g` is fit offline in research and either tabulated or approximated; the _definition_ is the live/sim/research parity contract ([ADR-0003](../DECISIONS.md#adr-0003)). The MM consumes `P^micro` as an opaque field of the `FeatureSnapshot`. The multi-level extension and the exact estimator live in [../SIGNALS.md](../SIGNALS.md).

> Use `P^micro` everywhere the literature writes `s` (mid). It is the better martingale fair value and folds book imbalance into the anchor, so a tilted book already skews quotes before the inventory term acts.

### 1.2 Avellaneda–Stoikov (the anchor)

AS (2008) models a finite-horizon CARA market maker. The **reservation (indifference) price** skews fair value by inventory:

```
r(s, q, t) = s - q * gamma * sigma^2 * (T - t)
```

- `s` = fair value (we substitute `P^micro`)
- `q` = signed inventory in units (long > 0)
- `gamma` = CARA risk aversion
- `sigma` = volatility (price units, per the same clock as `T-t`)
- `(T - t)` = time to horizon

Long inventory (`q>0`) pushes `r` below `s`, so the MM quotes more eagerly to sell — this _is_ the inventory-skew mechanism. The optimal **total spread** placed symmetrically around `r` (not around `s`):

```
delta_a + delta_b = gamma * sigma^2 * (T - t) + (2/gamma) * ln(1 + gamma/kappa)
```

with order-arrival intensity `lambda(delta) = A * exp(-kappa * delta)`. `kappa` is the exponential decay of fill probability with quote distance (high `kappa` → fills die off fast as you widen → quote tighter); `A` is base intensity; `gamma` trades expected spread capture against inventory variance.

**Why we don't run AS directly:** the `gamma*sigma^2*(T-t)` term collapses to 0 as `t→T`. For a continuously-running MM there is no terminal time, so naive AS either needs an artificial rolling horizon or degenerates. We take the skew _intuition_ from AS and the _quotes_ from GLFT.

### 1.3 Guéant–Lehalle–Fernández-Tapia (what we run)

GLFT (2013) solves the same problem in the stationary / infinite-horizon regime. With `lambda = A*exp(-k*delta)`, the asymptotic optimal quote **depths** (distance from fair value) are:

```
delta_bid*(q) = c1 + (1/2)*sigma*c2 + q*sigma*c2
delta_ask*(q) = c1 + (1/2)*sigma*c2 - q*sigma*c2

c1 = (1/gamma) * ln(1 + gamma/k)
c2 = sqrt( (gamma / (2*A*k)) * (1 + gamma/k)^(k/gamma + 1) )
```

Reading it:

- **Base half-spread** = `c1 + (1/2)*sigma*c2`, independent of inventory. Note `c1 = (1/gamma)ln(1+gamma/k)` is exactly AS's inventory-free **half**-spread: AS's _total_ inventory-free spread is `(2/gamma)ln(1+gamma/k)`, whose half is `(1/gamma)ln(1+gamma/k) = c1` — the factor-of-two is intentional (guard it against an edit that drops the 2), and the two models agree on the inventory-free piece.
- **Inventory skew** = `sigma*c2` per unit of `q`. Quotes shift _linearly_ in inventory, with **no `T-t` term** — spreads and skew are time-stationary and depend only on `q`, `sigma`, and the calibrated `(A, k, gamma)`. This is the property an always-on MM needs.
- Equivalently, the reservation price the ladder centers on is `r = P^micro - q * sigma * c2`, and the symmetric half-spread around it is `c1 + (1/2)*sigma*c2`. The bid sits at `r - half_spread`, the ask at `r + half_spread`.

`c2` is cross-checked against the `hftbacktest` GLFT tutorial, which mirrors the paper. The precise asymptotic constant in the paper's simpler limit (`delta ~ 1/k + gamma*sigma^2/(2A)`) was **not** extracted from arXiv:1105.3115 directly — see Open questions, marked **TODO-VERIFY**.

### 1.4 Glosten–Milgrom (why the spread must widen, beyond inventory)

AS/GLFT price _inventory_ risk under symmetric, uninformed flow. They do not price _adverse selection_. Glosten–Milgrom (1985) shows that even a risk-neutral, zero-profit MM must post a spread purely to cover losses to informed traders:

```
ask = E[V | a buy arrives]
bid = E[V | a sell arrives]
spread = ask - bid  > 0      # = expected loss to the informed, recovered from the uninformed
```

The MM Bayes-updates its belief about true value `V` after each trade (a buy raises the posterior, a sell lowers it). In crypto the informed trader is concretely the latency arbitrageur picking off our stale quote during a fast move on the leading venue. This is the channel `prediction` ([./PREDICTION.md](./PREDICTION.md)) defends against via cross-venue lead-lag, and the reason the MM must **widen or requote faster** under toxic flow. Operationally we add a Glosten–Milgrom **adverse-selection widening** term on top of the GLFT base half-spread (§4).

### 1.5 Inventory unwind: skew first, Almgren–Chriss when forced

The GLFT skew passively mean-reverts inventory toward target by shading quotes — this is the default and the cheap path. When inventory must be _actively_ reduced (a hard limit breach, a posture downgrade, a forced flatten), passive skew is too slow and we schedule the unwind with Almgren–Chriss (2000):

```
x_j = X * sinh(kappa_ac * (T - t_j)) / sinh(kappa_ac * T)        # shares remaining at step j
kappa_ac^2 ~ lambda_ac * sigma^2 / eta                          # eta = temporary-impact coeff
```

`lambda_ac = 0` → straight line = TWAP (risk-neutral); large `lambda_ac` front-loads the unwind. The intrinsic half-life `t_half ~ 1/kappa_ac = sqrt(eta / (lambda_ac * sigma^2))` is independent of the deadline `T`. Note this `kappa_ac` / `gamma_impact` are _impact_ coefficients, distinct from GLFT's `kappa`/`gamma`. The active-unwind path emits `reduce_only` intents with elevated `urgency`; the schedule and its trigger conditions are owned jointly with [../RISK.md](../RISK.md) (forced-flatten posture). In steady state the MM never enters this path — skew handles it.

---

## 2. How `mm` consumes signals and emits intents

### 2.1 Inputs — read-only `FeatureSnapshot`

The MM reads, never computes, the following fields per `AssetId` from the immutable `FeatureSnapshot` (full definitions in [../SIGNALS.md](../SIGNALS.md)):

| Field                                            | Use in MM                                                                                                                          |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| `microprice` (`P^micro`)                         | fair-value anchor `s`                                                                                                              |
| `mid`, `spread`, `imbalance`                     | sanity, min-spread floor, book-tilt context                                                                                        |
| `sigma` (vol estimate)                           | GLFT `c2`, base half-spread, vol-scaled widening                                                                                   |
| multi-level `OFI`                                | OFI-burst spread widening / quote pull (§4)                                                                                        |
| `cvd` / trade-flow                               | toxic-flow corroboration                                                                                                           |
| `vpin` / toxicity gauge                          | defensive widen/pull trigger (§4)                                                                                                  |
| funding ctx (rate, next-funding, oracle/mark px) | read by `mm` only for mark/oracle hygiene; the _carry tilt_ belongs to [./CARRY.md](./FUNDING_CARRY.md), composed in the Allocator |
| lead-lag signal                                  | the MM does **not** consume directly; `prediction` owns it and skews the composed book ([./PREDICTION.md](./PREDICTION.md))        |

`sigma` is produced by `navier-signal` on a configured estimation window (§3); the MM treats it as a parameter-time input, not something it estimates inline.

### 2.2 Output — `QuoteIntent`s via the `Strategy` trait

The MM writes a quote ladder into the reused `IntentBuf` (no per-tick allocation — hot-path contract, [../RUNTIME.md](../RUNTIME.md)). It emits **intents**, never orders. All MM quotes are `maker_only` (HL `Alo`, post-only) so they never cross and never pay taker; the MM emits no taking intents (that is strictly `prediction`'s budgeted privilege). Self-fill avoidance relies on HL STP "expire maker" ([../GLOSSARY.md](../GLOSSARY.md#stp-self-trade-prevention--expire-maker)).

SKETCH (shape only; see [../FRAMEWORK.md](./FRAMEWORK.md) for the authoritative trait):

```rust
// SKETCH — not compiled, not binding at field level.
impl Strategy for MarketMaker {
    type Params = MmParams;

    fn id(&self) -> StrategyId { StrategyId::Mm }

    /// Pure: (snapshot, this strategy's inventory view, params) -> intents in `out`.
    fn on_features(&mut self, snap: &FeatureSnapshot<'_>, inv: &InventoryView, out: &mut IntentBuf) {
        for asset in self.universe.iter() {
            let s      = snap.microprice(asset);              // fair-value anchor
            let sigma  = snap.sigma(asset);
            let q      = inv.signed_qty(asset);               // units, signed
            let (c1, c2) = self.glft_coeffs(asset, sigma);    // from calibrated (A, k, gamma)

            let half   = c1 + 0.5 * sigma * c2;               // base half-spread
            let skew   = sigma * c2 * q.as_f64();             // GLFT linear inventory skew
            let widen  = self.adverse_selection_widen(snap, asset);   // §4, Glosten–Milgrom
            let r      = s - skew;                            // reservation price

            self.emit_ladder(asset, r, half + widen, snap, out);   // §3.3 layering
        }
    }

    /// Desired exposure this strategy wants; MM mean-reverts toward this (default 0,
    /// unless an operator/inventory-target override is configured). Allocator nets it.
    fn target_inventory(&self, _snap: &FeatureSnapshot<'_>) -> SignedQty { self.target_q }
}
```

`emit_ladder` rounds every price to HL tick rules (≤5 sig figs **and** ≤ `MAX_DECIMALS - szDecimals` decimals; `MAX_DECIMALS = 6` for perps) and every size to lot, enforcing `≥ $10` min-notional, _before_ the intent leaves the strategy — floating-point math stays inside the strategy; only tick/lot-valid `Price`/`Qty` newtypes cross the boundary ([../CONVENTIONS.md](../CONVENTIONS.md)). Final rounding is also re-validated in `navier-hyperliquid`; the MM rounds so its intents are realizable, not as the authority.

### 2.3 What the MM deliberately does not do

- It does not net against other strategies — the Allocator does ([../FRAMEWORK.md](./FRAMEWORK.md)).
- It does not apply position/leverage/drawdown limits — `navier-risk` does, on the _composed_ book ([../RISK.md](../RISK.md)). The MM's own `max_inventory` (§3) is a _soft_ skew-saturation bound, not the hard risk limit.
- It does not take liquidity. Ever.
- It does not read mark for fair value: **mark drives margin/liquidation, oracle drives funding, `P^micro` drives quoting** — never conflate them ([../GLOSSARY.md](../GLOSSARY.md#mark-vs-oracle-price)).

---

## 3. Quote generation

### 3.1 Reservation price and base spread

Per instrument, per tick that touched the relevant book/signal state:

```
s          = P^micro
r          = s - q * sigma * c2                 # GLFT reservation (inventory skew)
half_base  = c1 + 0.5 * sigma * c2
half       = max(half_base + widen_adverse, half_floor)   # §4 widening, then floor
bid_0      = round_tick( r - half )
ask_0      = round_tick( r + half )
```

`half_floor` is a hard minimum half-spread (in ticks) so we never quote inside a spread too tight to cover maker economics + expected adverse selection; it also guards against `sigma→0` collapsing the GLFT spread. Maker fee sign on HL is **TODO-VERIFY** ([../HYPERLIQUID.md](../venue/HYPERLIQUID.md)); the floor is set conservatively until confirmed.

### 3.2 Inventory skew saturation

Raw GLFT skew is linear and unbounded in `q`. We saturate it so a large inventory does not push a quote absurdly far or invert the ladder:

```
skew_units = q * sigma * c2
skew_capped = clamp(skew_units, -skew_max, +skew_max)
```

As `|q| → max_inventory`, the same-side quote (the side that would add to inventory) widens toward pull-out and the opposite side tightens to attract reducing flow. At `|q| = max_inventory` the adding side is pulled entirely (no quote) and only the reducing side rests. This is the soft saturation; the _hard_ clamp is `navier-risk`.

### 3.3 Layering / laddering

The MM quotes a **ladder** of `N` levels per side, not a single touch quote, to capture depth and reduce requote churn:

```
level i (i = 0..N):  delta_i = half + i * step       # step in ticks or in fractions of sigma
                     size_i  = base_size * size_curve(i)
```

- `N` (levels per side), `step`, and `size_curve` are parameters (§4). `size_curve` is typically flat or front-loaded (more size near touch) or back-loaded (more size deeper, to fade moves) — config-driven, calibrated.
- Total resting size per side is bounded by `max_inventory` headroom and the per-instrument share of the open-order / rate-limit budget allocated by the Allocator and enforced by [../RISK.md](../RISK.md) and [../OMS.md](../OMS.md).
- Deeper levels use the same `r` and skew; only `delta_i` grows. Skew shifts the _whole_ ladder, so an inventory-long MM's entire bid ladder is pushed down and ask ladder pulled in.

The ladder is the strategy's _desired_ book. The OMS diffs it against believed resting state and emits the minimal `batchModify`/cancel/place `OrderPlan` ([../OMS.md](../OMS.md)) — the MM does not think about order ids or requote primitives.

### 3.4 Requote triggers

The MM recomputes the ladder every engine tick it is invoked (the engine calls `on_features` per relevant event — [../RUNTIME.md](../RUNTIME.md)). But _emitting a changed ladder_ every tick would churn the OMS and burn rate-limit budget. The MM therefore quantizes its output and lets cheap recomputation + OMS diffing absorb the rest. A new ladder is materially different (and thus worth a requote downstream) when any of:

- **Fair-value move:** `|P^micro_now - P^micro_quoted| ≥ requote_eps` (in ticks, or in fractions of `half`).
- **Inventory change:** a fill moved `q` by ≥ `requote_q_eps`, changing the skew enough to shift a level by ≥1 tick.
- **Spread regime change:** `sigma`, VPIN, or OFI crossed a band that changes `half` by ≥1 tick (§4).
- **Staleness / liveness:** a quote has rested longer than `max_quote_age` without a refresh (defensive re-anchor; also interacts with the `scheduleCancel` heartbeat owned by the control plane — [../RUNTIME.md](../RUNTIME.md), [../RISK.md](../RISK.md)).
- **Connectivity / posture:** a `navier-risk` posture downgrade or connectivity-state change forces widen/pull (handled by risk on the composed book, but the MM also widens proactively when the snapshot carries a degraded flag).

`requote_eps` and friends are hysteresis bands: they trade requote frequency (rate-limit/jitter cost) against quote staleness (adverse-selection cost). The diff/throttle that turns "materially different ladder" into actual wire actions, and the IP-weight accounting (`batchModify` weight = `1 + floor(n/40)`), live in [../OMS.md](../OMS.md) — the MM only decides _what it wants_, deterministically.

---

## 4. Adverse-selection and toxic-flow handling

GLFT gives the inventory-priced spread; Glosten–Milgrom (§1.4) says that is not enough. The MM adds a defensive widening term and, in the limit, a pull. All triggers read the shared `FeatureSnapshot` so live/sim/research agree.

### 4.1 Adverse-selection widening (the `widen_adverse` term)

```
widen_adverse = w_sigma * f_vol(sigma)
              + w_vpin  * f_tox(vpin)
              + w_ofi   * f_ofi(|OFI_burst|)
```

- `f_vol`: monotone in short-horizon volatility — wider when the market is moving, directly pricing the AS/GLFT `sigma` channel beyond the base term.
- `f_tox`: monotone in the VPIN/toxicity gauge — one-sided informed flow ([../GLOSSARY.md](../GLOSSARY.md#vpin--toxicity)) means our resting quote is likely about to be picked off; widen.
- `f_ofi`: monotone in the magnitude of a multi-level OFI burst — `ΔP ≈ beta * OFI` (Cont–Kukanov–Stoikov, `beta ~ 1/(2*depth)`) predicts the imminent mid move, so we widen on the _threatened_ side preferentially.

The weights and the functional forms (`f_*`) are calibrated (§5). The widening is symmetric by default but can be made **asymmetric** when OFI/CVD indicate a directional threat: widen the side about to be run over, hold the other. (Directional skew of the _whole_ book from lead-lag is `prediction`'s job, composed in the Allocator — the MM's asymmetry here is a local defensive reflex, not a directional bet.)

### 4.2 Quote pull (the discrete defense)

Widening is continuous; pulling is the discrete limit. When toxicity/vol/OFI cross hard thresholds, or `navier-risk` signals a posture downgrade or connectivity loss, the MM stops emitting the threatened side (or both sides) entirely — emits an empty ladder for that side. The Allocator/OMS then cancels the resting orders. Pulling is cheaper than being adversely filled. The authoritative pull/halt under risk breach or disconnect is `navier-risk`'s ([../RISK.md](../RISK.md) §4, §7); the MM's in-strategy pull is the fast first line that fires from the same snapshot.

### 4.3 Interaction with requote latency

The defense that matters most is not the widening magnitude — it is _not being the stale quote_. Low requote jitter (the whole point of the hybrid runtime, [../RUNTIME.md](../RUNTIME.md)) means that when `P^micro` moves, our ladder re-anchors before the arbitrageur round-trips the venue. Widening covers the residual; speed covers the bulk. This is why the requote triggers (§3.4) are tuned tight and the hot path is allocation-free.

---

## 5. Parameter set

All parameters are per-`AssetId` (keyed by the config-driven universe, [ADR-0005](../DECISIONS.md#adr-0005)), injected from config, and — where marked **calibrated** — fit in research and validated for live/sim parity ([ADR-0003](../DECISIONS.md#adr-0003)). Starting ranges below are **engineering priors for dev/paper, not tuned production values** — all numeric ranges are **TODO-VERIFY** against recorded HL data per instrument.

### 5.1 GLFT / fair-value core

| Param          | Meaning                           | Source                   | Starting range / note                                                                                     |
| -------------- | --------------------------------- | ------------------------ | --------------------------------------------------------------------------------------------------------- |
| `gamma`        | risk aversion (GLFT)              | calibrated               | `1e-4 .. 1e-1`, instrument- and capital-scaled; higher → wider + more skew. **TODO-VERIFY**               |
| `A`            | base order-arrival intensity      | calibrated from fills/L2 | fit from `lambda(delta)=A*exp(-k*delta)`. **TODO-VERIFY**                                                 |
| `k` (`kappa`)  | fill-prob decay vs depth          | calibrated from fills/L2 | higher → quote tighter. **TODO-VERIFY**                                                                   |
| `sigma`        | volatility estimate               | **`navier-signal`**      | not an MM param; produced on `sigma_window` (below)                                                       |
| `sigma_window` | vol estimation window             | config (signal)          | e.g. EWMA half-life `~5s .. 5min` per horizon; defined in [../SIGNALS.md](../SIGNALS.md). **TODO-VERIFY** |
| `c1`, `c2`     | derived half-spread / skew coeffs | derived                  | computed from `(gamma, A, k, sigma)`; not free params                                                     |

`(gamma, A, k)` are the genuine knobs. `c1`, `c2` follow. `gamma` is the operator's risk-appetite dial; `A`, `k` are empirical and must be re-fit as venue liquidity evolves (alt onboarding, regime shifts).

### 5.2 Spread, ladder, sizing

| Param           | Meaning                                | Source            | Starting range / note                                                                                                            |
| --------------- | -------------------------------------- | ----------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `half_floor`    | min half-spread (ticks)                | config            | `≥` expected maker-economics breakeven; conservative until maker fee sign confirmed. **TODO-VERIFY**                             |
| `N`             | ladder levels per side                 | config            | `1 .. 5` to start                                                                                                                |
| `step`          | inter-level spacing                    | config/calibrated | in ticks or `fraction*sigma`; `0.25 .. 1.0 * half` to start. **TODO-VERIFY**                                                     |
| `base_size`     | size at touch                          | config            | from per-instrument capital share + `≥ $10` min-notional                                                                         |
| `size_curve`    | size vs depth                          | config/calibrated | flat / front- / back-loaded                                                                                                      |
| `max_inventory` | soft skew-saturation bound (units)     | config            | a _fraction_ of the hard `navier-risk` per-instrument limit ([../RISK.md](../RISK.md) §3.1) so skew saturates before risk vetoes |
| `skew_max`      | skew saturation cap (price)            | derived/config    | bounds `q*sigma*c2`                                                                                                              |
| `target_q`      | desired inventory (`target_inventory`) | config            | default `0`; nonzero only via explicit operator/inventory-target override (carry tilt is composed, not set here)                 |

### 5.3 Requote hysteresis

| Param           | Meaning                    | Starting range / note                                     |
| --------------- | -------------------------- | --------------------------------------------------------- |
| `requote_eps`   | fair-value move to requote | `0.5 .. 2` ticks, or fraction of `half`. **TODO-VERIFY**  |
| `requote_q_eps` | inventory move to requote  | smallest `q` that shifts a level ≥1 tick                  |
| `max_quote_age` | staleness re-anchor        | `O(seconds)`; below WS idle/ping cadence. **TODO-VERIFY** |

### 5.4 Adverse-selection / toxicity

| Param                               | Meaning                         | Source     | Note                                                                          |
| ----------------------------------- | ------------------------------- | ---------- | ----------------------------------------------------------------------------- |
| `w_sigma`, `w_vpin`, `w_ofi`        | widening weights                | calibrated | walk-forward validated; **TODO-VERIFY**                                       |
| `f_vol`, `f_tox`, `f_ofi`           | widening response curves        | calibrated | monotone; functional form fit in research                                     |
| `vpin_pull`, `ofi_pull`, `vol_pull` | hard pull thresholds            | calibrated | discrete defense (§4.2); coordinate with [../RISK.md](../RISK.md)             |
| `beta` (OFI impact)                 | `ΔP ≈ beta*OFI`, `~1/(2*depth)` | calibrated | CKS slope is an equities estimate; recalibrate on crypto LOB. **TODO-VERIFY** |

### 5.5 Almgren–Chriss (forced unwind only)

| Param                | Meaning                | Note                                 |
| -------------------- | ---------------------- | ------------------------------------ |
| `lambda_ac`          | AC risk aversion       | `0` = TWAP; larger front-loads       |
| `eta`                | temporary-impact coeff | fit from own-fill slippage           |
| `kappa_ac`, `t_half` | derived schedule shape | `kappa_ac^2 ~ lambda_ac*sigma^2/eta` |

### 5.6 What is calibrated from data vs configured

- **Calibrated (research, parity-validated):** `A`, `k`; the widening weights/curves `w_*`/`f_*` and pull thresholds; OFI `beta`; `eta`; the microprice `g(I,S)` and `sigma` estimator (owned by `navier-signal`).
- **Operator-configured (risk-appetite / capital):** `gamma`, `max_inventory`, `base_size`, `N`, `step`, `size_curve`, `half_floor`, `target_q`, requote hysteresis.
- **Derived:** `c1`, `c2`, `skew_max`, `kappa_ac`, `t_half`.

The calibration pipeline (intensity fitting from recorded fills/L2, walk-forward validation of the widening model, `g`/`sigma` estimation) is specified in [../RESEARCH.md](../RESEARCH.md). Calibrated values must reproduce bit-for-bit between live, `navier-sim`, and Python/Polars research.

---

## 6. Worked tick (illustrative)

Inventory long, market starting to move down — the skew + widening interplay:

```
P^micro = 100.00,  sigma (price) = 0.05,  q = +30 units
GLFT: c1 = 0.010, c2 = 0.120   (illustrative values, NOT back-solved from a specific (gamma, A, k) triple)

half_base = c1 + 0.5*sigma*c2 = 0.010 + 0.5*0.05*0.120 = 0.013
skew      = q*sigma*c2        = 30*0.05*0.120          = 0.180   -> capped at skew_max if smaller
r         = 100.00 - 0.180 = 99.820

VPIN elevated + downward OFI burst:
widen_adverse = w_sigma*f_vol + w_vpin*f_tox + w_ofi*f_ofi(down) = 0.020  (asymmetric, wider on bid)
half_bid = max(0.013 + 0.020, half_floor) = 0.033
half_ask = max(0.013 + 0.005, half_floor) = 0.018   (ask widened less; we want to sell into the move)

bid_0 = round_tick(99.820 - 0.033) = 99.787 -> 99.79
ask_0 = round_tick(99.820 + 0.018) = 99.838 -> 99.84
```

The long inventory has pushed the whole ladder ~18 cents below micro (eager to sell); the downward toxic flow has widened the bid more than the ask, so we are paid to take on more longs but quick to shed them. If VPIN/OFI cross the hard threshold, the bid ladder is pulled entirely (§4.2) and only reducing asks rest.

---

## 7. Testing & parity hooks

- The MM is unit-tested as a **pure function**: fixed `(FeatureSnapshot, InventoryView, params)` → asserted `IntentBuf`. No I/O, no clock, no venue ([../CONVENTIONS.md](../CONVENTIONS.md)).
- The replay-parity harness in `navier-sim` ([../RESEARCH.md](../RESEARCH.md)) replays a recorded session through the _same_ `navier-signal`/`navier-strategy` code paths used live and asserts MM intents match — this is the live/sim/research parity gate ([ADR-0003](../DECISIONS.md#adr-0003)).
- Determinism: same inputs → same intents. No wall-clock and no nondeterministic ordering inside `on_features`; the injectable engine `Clock` is the only time source and it is virtual in sim ([../RUNTIME.md](../RUNTIME.md)).

---

## Open questions

Deliberately deferred; resolve before the listed milestone. External facts unverified this pass are marked **TODO-VERIFY**.

1. **GLFT asymptotic constant — TODO-VERIFY.** The `c2 = sqrt((gamma/(2Ak))(1+gamma/k)^(k/gamma+1))` form is cross-checked against the `hftbacktest` tutorial, not extracted from arXiv:1105.3115 (PDF unparseable in research). Confirm the exact paper coefficient and the simpler `delta ~ 1/k + gamma*sigma^2/(2A)` limit against the primary source before trusting calibrated `(A,k,gamma)`.
2. **Microprice `g(I,S)` estimator — open.** `g` is data-estimated (Markov chain on `(imbalance, spread)`), not closed-form. Whether to tabulate, fit a parametric approximation, or extend multi-level is a `navier-signal` decision ([../SIGNALS.md](../SIGNALS.md)); the MM only requires it be the same in live and research.
3. **`sigma` estimator + window — open.** Estimator family (realized vol / EWMA / range-based) and `sigma_window` are owned by `navier-signal`; GLFT spread is sensitive to both. Needs per-instrument calibration. **TODO-VERIFY** ranges.
4. **HL maker fee sign — TODO-VERIFY.** Whether HL pays a maker rebate or charges a maker fee sets `half_floor` and maker-economics breakeven ([../HYPERLIQUID.md](../venue/HYPERLIQUID.md)). Confirm against the live venue before production sizing.
5. **OFI impact slope `beta` — TODO-VERIFY.** `beta ~ 1/(2*depth)` and the reported `R^2` are equities estimates (Cont–Kukanov–Stoikov). Recalibrate on HL crypto LOB; magnitudes will differ.
6. **Adverse-selection widening model — open.** Functional forms `f_vol/f_tox/f_ofi`, weights, and pull thresholds are unspecified pending recorded-data calibration and walk-forward validation. Coordinate the pull thresholds with [../RISK.md](../RISK.md) so the in-strategy reflex and the risk gate do not fight.
7. **Soft `max_inventory` vs hard risk limit — open.** The exact fraction (MM soft bound as a % of the `navier-risk` per-instrument hard limit) is a policy choice; pick it so skew saturates and the MM self-throttles before risk ever vetoes.
8. **Asymmetric defensive widening vs `prediction` skew — open.** The boundary between the MM's local OFI-driven asymmetric widen (§4.1) and `prediction`'s directional book skew composed in the Allocator needs a written contract to avoid double-counting the same lead-lag/OFI signal. Owned jointly with [./PREDICTION.md](./PREDICTION.md) and [../FRAMEWORK.md](./FRAMEWORK.md).
9. **Forced-unwind ownership — open.** Trigger conditions and parameters for the Almgren–Chriss active unwind (§1.5) are shared between `mm` and `navier-risk` (forced-flatten posture). Specify which component owns the schedule and how the MM's `reduce_only`/`urgency` intents are interpreted downstream.
10. **L4 / queue position — deferred.** Queue-position-aware fill modeling (better `A`/`k` and fill simulation in `navier-sim`) is blocked on L4 availability, which is not in the first-party HL API ([../HYPERLIQUID.md](../venue/HYPERLIQUID.md)); deferred behind an optional third-party/self-run-node feed.
