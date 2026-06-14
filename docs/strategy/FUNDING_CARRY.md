# Funding-Rate Carry Strategy

CARRY is strategy thesis (b) of three ([ADR-0006](../DECISIONS.md#adr-0006)): it monetizes the Hyperliquid funding basis. It is a first-class, self-contained implementor of the `Strategy` trait, distinct from MM ([./MARKET_MAKING.md](./MARKET_MAKING.md)) and PREDICTION ([./PREDICTION.md](./PREDICTION.md)) but composable with both through the Allocator ([./ALLOCATOR.md](./ALLOCATOR.md)). Per the composable framework ([ADR-0002](../DECISIONS.md#adr-0002), [./FRAMEWORK.md](./FRAMEWORK.md)), CARRY does not run a separate book of orders against the venue; in steady state it expresses itself as a **tilt on the per-instrument inventory target** and a **funding term folded into the reservation price** the MM quotes around. This document specifies the funding mechanism on HL, the carry math, when CARRY wants inventory, how it composes rather than competes with MM, the hedging options and their costs, and the risk of regime flips and liquidation. Shared vocabulary is in [../GLOSSARY.md](../GLOSSARY.md); the venue mechanics are in [./HYPERLIQUID.md](../venue/HYPERLIQUID.md); the signal substrate it reads is in [./SIGNALS.md](../SIGNALS.md); the gate it passes through is in [../RISK.md](../RISK.md); the runtime it executes in is in [../RUNTIME.md](../RUNTIME.md).

Latency framing ([cross-cutting principle 1](../../README.md)): CARRY is the **least** latency-sensitive of the three theses. Its decision horizon is the hourly funding interval, not the sub-second quote tick. RTT to the venue is irrelevant to whether a 30 bps/hr rate is worth holding inventory; what matters is that the inventory target CARRY produces is correct, deterministic, and reproduced bit-for-bit in sim and research ([ADR-0003](../DECISIONS.md#adr-0003)). CARRY runs in the same engine spin loop as everything else, but its `target_inventory` changes slowly and is driven by funding context that updates on the order of seconds (oracle ~3s, premium sampled every 5s), not by book events.

## 1. The Hyperliquid funding mechanism

These are HL specifics and must not be conflated with Binance's 8h convention ([../GLOSSARY.md](../GLOSSARY.md), [./HYPERLIQUID.md](../venue/HYPERLIQUID.md)). CARRY's entire economic model is keyed off them.

**Interval.** Funding is paid **hourly**, at the UTC hour boundary. Not 8-hourly.

**Price.** Funding is computed and paid on the **oracle** price — the weighted median of CEX spot mids (Binance, OKX, Bybit, Kraken, Kucoin, Gate, MEXC, HL spot; weights 3,2,2,1,1,1,1,1), published by validators ~every 3s. The oracle deliberately excludes HL's own perp book, so it is manipulation-resistant. **Funding never uses mark.** Mark (the median-of-three formula) drives margin, liquidation, TP/SL, and unrealized PnL — see Section 6 and [./HYPERLIQUID.md](../venue/HYPERLIQUID.md). CARRY must use oracle for the carry cashflow and mark for the liquidation-distance / margin reasoning, and never cross the two.

**Rate.**

```
F = avg_premium + clamp(interest − premium, −0.0005, +0.0005)        # per hour
    interest = 0.01% per 8h = 0.00125%/hr  (TODO-VERIFY exact HL interest constant)
    premium  = (max(impact_bid − oracle, 0) − max(oracle − impact_ask, 0)) / oracle
    avg_premium = mean of premium sampled every 5s over the funding hour
F is capped at ±4%/hr.
```

`impact_bid`/`impact_ask` are the average execution prices to trade `impact_notional_usd` into the book (the HL `impactPxs` in `activeAssetCtx`/`metaAndAssetCtxs`). The clamp band `±0.0005` is per-hour. For HIP-3 perps the premium uses `0.5·(impact_bid + impact_ask)/oracle − 1` ([./HYPERLIQUID.md](../venue/HYPERLIQUID.md)).

**Sign and direction.** `F > 0` ⟹ **longs pay shorts**. `F < 0` ⟹ **shorts pay longs**. So:

- `F > 0` (perp trading rich to spot): being **short** the perp **collects** funding.
- `F < 0` (perp trading cheap to spot): being **long** the perp **collects** funding.

CARRY wants inventory on the **funding-receiving** side when the rate justifies the inventory and liquidation risk of holding it.

**Payment.**

```
funding_payment = position_size · oracle_px · F           # signed; per hourly tick
                  > 0 means we RECEIVE, < 0 means we PAY
                  position_size is signed (long +, short −) in base units
```

A long position (`size > 0`) with `F > 0` yields `funding_payment < 0` (we pay). A short position (`size < 0`) with `F > 0` yields `funding_payment > 0` (we collect). This sign bookkeeping is the carry P&L; the Allocator and `navier-risk` treat it as a slow, deterministic cashflow on resting inventory.

## 2. Carry math

CARRY decides whether holding `q` units of signed inventory over a forecast horizon collects enough funding to compensate the inventory risk and the cost of acquiring/unwinding the position.

**Expected carry over horizon.** Funding accrues hourly. Over a horizon of `H` hours with a forecast funding path `F_h`:

```
carry_pnl(q, H) = − q · Σ_{h=1..H} (oracle_px_h · F_h)      # signed: collect when q and F have opposite sign
```

The leading minus is the sign convention from Section 1 (`funding_payment = size·oracle·F`, and `size = q`, but we _want_ the cashflow we _receive_; collecting requires `sign(q) = −sign(F)`). Concretely:

```
per_hour_carry(q) = − q · oracle_px · F
    F > 0, q < 0 (short)  → per_hour_carry > 0  (collect)
    F < 0, q > 0 (long)   → per_hour_carry > 0  (collect)
```

**Carry in bps/hr.** It is cleaner to reason in rate space. The carry yield on notional `|q|·oracle_px` is simply `|F|` per hour when positioned on the receiving side, `−|F|` when on the paying side. So a `+30 bps/hr` favorable funding rate held for an hour returns 30 bps on notional, _before_ the cost of inventory risk and unwind.

**Net expected edge.** CARRY only wants the position if expected carry beats expected costs over the horizon:

```
edge(q, H) = carry_pnl(q, H)                              # funding collected
           − inventory_risk_cost(q, H)                    # variance penalty on holding q
           − acquisition_cost(q)                          # spread/fees to build the position
           − unwind_cost(q)                               # spread/fees/impact to exit
           − expected_basis_pnl(q, H)                      # mark-to-market drift over horizon (Section 3)
```

- `inventory_risk_cost(q, H) ≈ ½ · γ_carry · σ² · q² · H` — a CARA-style variance penalty (same shape as the AS/GLFT inventory term, [./MARKET_MAKING.md](./MARKET_MAKING.md)), with `γ_carry` CARRY's own risk aversion. This is why CARRY size is _bounded by volatility_, not by the funding rate alone: a juicy rate on a high-σ alt may not clear the variance cost.
- `acquisition_cost(q)` is, in the composed design, **near-zero** when MM builds the inventory passively as maker (Alo, earning rebate) rather than CARRY taking it (Section 5). This is the central reason CARRY composes with MM rather than running its own orders.
- `unwind_cost(q)` uses the Almgren–Chriss schedule when active unwinding is required ([./MARKET_MAKING.md](./MARKET_MAKING.md), [./GLOSSARY.md](../GLOSSARY.md)); passively, MM's inventory skew sheds it for free.

**Carry-justified inventory.** Set `∂ edge / ∂ q = 0` (ignoring acquisition/unwind, which the composed path drives toward zero) to get the carry-optimal target magnitude:

```
q_carry* ≈ − sign(F) · |F| · oracle_px / (γ_carry · σ²)        # capped by Section 6 limits
```

The target inventory is **proportional to the funding rate** and **inversely proportional to `γ_carry·σ²`**. The holding horizon `H` **cancels**: the funding collected (`carry_pnl ∝ q·F·H`) and the variance penalty (`inventory_risk_cost ∝ q²·H`) both scale linearly in `H`, so the optimal inventory _tilt_ is horizon-independent even though the total expected edge is not. This is the quantity CARRY emits via `target_inventory` (Section 4). It is a _desired exposure_, not a quote.

## 3. Basis and expected convergence

Funding is the mechanism that tethers the perp to spot; collecting it is not free money because the **basis** (`perp − oracle`, or equivalently the premium) can move against the position over the holding horizon.

- A persistently positive `F` reflects a perp trading rich (positive premium). Collecting it by being short the perp earns funding but carries the risk the premium _widens_ further (perp richer still) before it converges — a mark-to-market loss on the short while it is held.
- The carry trade's clean form is **delta-hedged**: the funding is collected with the directional perp exposure neutralized (Section 7). Then `expected_basis_pnl` is the convergence of the basis itself, which over long horizons trends to zero (that is what funding enforces) but over the holding horizon is a real risk term.
- Undhedged (the composed default — CARRY tilts MM inventory, it does not open a hedged spread), `expected_basis_pnl(q, H)` is just the expected oracle/mark drift over `H` applied to `q`. CARRY does **not** forecast direction — that is PREDICTION's job ([./PREDICTION.md](./PREDICTION.md)). CARRY treats expected drift as zero-mean and prices only its _variance_ (the `inventory_risk_cost` term). When PREDICTION has a directional view it composes in at the Allocator: a carry tilt aligned with a predicted move is reinforced; opposed, it is netted down. CARRY itself stays direction-agnostic.

**Funding forecast.** CARRY needs a forecast `F_h` over the horizon, not just the instantaneous rate, because (a) the rate it will _actually_ collect at the next hour boundary is the hour's `avg_premium`, partially realized and partially still to be sampled, and (b) holding past one hour exposes it to the next hour's rate. The forecast is a signal owned by `navier-signal` and recorded for parity ([./SIGNALS.md](../SIGNALS.md), [ADR-0003](../DECISIONS.md#adr-0003)):

- **Realized-so-far this hour**: the running `avg_premium` from 5s premium samples since the hour boundary, which the current-hour payment will be based on. This is the highest-confidence input as the boundary nears.
- **HL `predictedFundings`** info query: cross-venue predicted rates + `nextFundingTime` ([./HYPERLIQUID.md](../venue/HYPERLIQUID.md)). TODO-VERIFY exact payload shape and whether it predicts HL's own next-hour rate or only constituent venues.
- **`fundingHistory`**: realized hourly rates for mean-reversion / persistence estimation of `F`.
- Simple persistence baseline: `F_{h+1} ≈ F_h` decayed toward the asset's funding mean. Funding is empirically autocorrelated at the hourly scale, so persistence is a reasonable starting forecast; the calibration of the decay/mean-reversion is a research task ([./RESEARCH.md](../RESEARCH.md)).

## 4. Strategy logic and the `Strategy` contract

CARRY is a pure function of `(FeatureSnapshot, InventoryView, params)` emitting intents and a target-inventory tilt, never orders ([ADR-0002](../DECISIONS.md#adr-0002)). Its dominant output is `target_inventory`; it may additionally emit `QuoteIntent`s only in the active-acquisition/active-unwind cases (Section 5), and those are always maker-only `Alo` ([./GLOSSARY.md](../GLOSSARY.md)).

SKETCH (illustrative, not binding — field-level detail per [ADR-0004](../DECISIONS.md#adr-0004)):

```rust
// SKETCH. Not compiled, not binding.
pub struct CarryParams {
    gamma_carry: f64,          // CARRY risk aversion in the variance penalty
    horizon_hours: f64,        // H over which carry is evaluated
    enter_bps_per_hr: f64,     // |F| threshold to start wanting carry inventory (MARK OPEN)
    exit_bps_per_hr: f64,      // |F| threshold to release the tilt (hysteresis < enter)
    flip_guard_bps: f64,       // forecast-flip margin before reversing the tilt
    max_carry_notional: f64,   // per-asset cap on carry-driven exposure
    boundary_window_s: f64,    // seconds before the hour boundary to freeze tilt changes
}

pub trait Strategy {
    type Params;
    fn id(&self) -> StrategyId;                                  // StrategyId::Carry
    fn on_features(&mut self, snap: &FeatureSnapshot<'_>, inv: &InventoryView, out: &mut IntentBuf);
    fn target_inventory(&self, snap: &FeatureSnapshot<'_>) -> SignedQty;   // CARRY's primary output
}
```

`target_inventory` computes, per `AssetId`:

```
let fc = snap.funding_ctx(asset);          // rate F (realized-so-far + forecast), oracle_px, next_funding_ms
let sigma = snap.sigma(asset);
if |fc.F| < params.exit_bps_per_hr { return 0 }            // released → no carry tilt
if currently_flat && |fc.F| < params.enter_bps_per_hr { return 0 }   // hysteresis: don't enter weak rates
let q_star = − sign(fc.F) · min(|fc.F|·fc.oracle_px / (gamma_carry·sigma²), max_q);
// near the boundary, freeze: don't chase a rate we can no longer earn this hour
if time_to_boundary(snap) < params.boundary_window_s { return last_tilt }
q_star
```

The Allocator sums CARRY's `target_inventory` with the other strategies' targets into the net per-instrument desired exposure, reconciles against actual inventory, and the MM's quote ladder is what _moves_ inventory toward that net target via its skew ([./ALLOCATOR.md](./ALLOCATOR.md), [./MARKET_MAKING.md](./MARKET_MAKING.md)). CARRY thereby gets its inventory built and shed by MM's resting maker quotes — earning spread and rebate on the way in and out — without placing a single order itself in the common case.

## 5. Interaction with MM: tilt, don't compete

This is the load-bearing design choice and follows directly from the composable framework ([ADR-0002](../DECISIONS.md#adr-0002), [ADR-0006](../DECISIONS.md#adr-0006), [./FRAMEWORK.md](./FRAMEWORK.md)). CARRY composes with MM in two channels:

**Channel A — inventory-target tilt (primary).** CARRY's `target_inventory(q_carry*)` biases the net desired exposure the MM mean-reverts toward. MM's reservation-price skew normally pulls inventory toward zero (or toward the Allocator's net target). With a carry tilt of `q_carry* = −2 BTC` (short, collecting positive funding), MM mean-reverts toward `−2 BTC` instead of `0`: it quotes slightly more aggressively on the ask, slightly wider on the bid, accumulating the short passively as maker. Acquisition cost ≈ rebate-positive. This is the default and preferred mode.

**Channel B — reservation-price funding term (secondary).** Expected funding over the next interval is folded directly into the MM reservation price so MM **holds carry-positive inventory slightly longer and sheds carry-negative inventory faster** ([./GLOSSARY.md](../GLOSSARY.md) "Reservation price", [./MARKET_MAKING.md](./MARKET_MAKING.md)). Extending the AS/GLFT reservation with a carry term:

```
r = microprice − q·γ·σ²·(T−t) + carry_adjust
carry_adjust = expected_funding_per_unit_over_dt · w_carry
             = (− sign(F)·|F|·oracle_px) · w_carry        # shifts r toward the carry-favored side
```

A positive `F` (short collects) nudges `r` down, so MM is marginally more eager to sell and more reluctant to buy back a profitable short — it holds the carry-positive short a beat longer. The weight `w_carry` is bounded so the carry term never dominates the inventory-risk term during a volatility spike (Section 6). This is a _bias_, not a mandate: a toxic-flow / VPIN defensive widening ([../RISK.md](../RISK.md) §4.2) always overrides a carry incentive to hold.

**Active modes (rare).** When the carry-justified target is large relative to what MM's passive skew can build before the funding opportunity decays — e.g. a sudden rate spike with a near boundary — CARRY may emit `QuoteIntent`s for **additional maker-only `Alo` levels** biased to the carry side, still composed and deduped by the Allocator into the single shared resting book per instrument. CARRY does **not** emit taking intents; crossing the spread to chase funding is almost never justified once acquisition cost is counted, and taking is PREDICTION's tightly-budgeted province ([./PREDICTION.md](./PREDICTION.md), [../RISK.md](../RISK.md) §4.4). If inventory must be actively _reduced_ against a flipped rate, the Allocator/MM unwinds on an Almgren–Chriss schedule ([./MARKET_MAKING.md](./MARKET_MAKING.md)); the funding-spike risk path ([../RISK.md](../RISK.md) §7.4) can force this.

**Why not a separate order book.** Running CARRY as its own resting orders would (a) double-spend the per-instrument open-order cap and IP-weight budget (1 + floor(n/40) per `batchModify`, 1000+ open-order cap — [./HYPERLIQUID.md](../venue/HYPERLIQUID.md), [../RISK.md](../RISK.md) §8), (b) risk self-crossing against MM's own quotes (mitigated but not free even with STP "expire maker"), and (c) forfeit the rebate by competing for the same fills. Composition at the intent level conserves all shared budgets and nets opposing inventory across strategies — exactly the benefit [ADR-0002](../DECISIONS.md#adr-0002) is designed to capture.

## 6. Risk

CARRY's risks are dominated by funding-regime instability and the leverage required to make hourly carry yields material. These are gated by `navier-risk` ([../RISK.md](../RISK.md)) — CARRY emits intents/targets; the gate is the chokepoint.

**Funding-regime flips.** The acute hazard. A favorable rate can flip sign or collapse toward zero between hours, leaving CARRY holding a directional position that now _pays_ funding and may have moved against it on the basis. Defenses:

- **Hysteresis** (`enter_bps_per_hr` > `exit_bps_per_hr`): enter on a strong rate, hold through minor weakening, release before it can flip. Avoids whipsawing inventory on noise.
- **Forecast-flip guard** (`flip_guard_bps`): the tilt does not _reverse_ until the forecast crosses zero by a margin, so a brief sign flip near zero does not trigger a costly inventory reversal.
- **Boundary freeze** (`boundary_window_s`): in the last seconds before the hour boundary, the tilt is frozen — the hour's `avg_premium` is largely determined, so chasing a last-minute rate move cannot change what is collected this hour and only adds adverse-selection risk into the boundary.
- **Risk-side complement** ([../RISK.md](../RISK.md) §7.4): independent of CARRY's economic tilt, the gate _forces out_ carry-negative inventory when `F` approaches the 4%/hr cap. CARRY _wants_ carry-positive inventory; the gate is the backstop that _sheds_ carry-negative inventory regardless of what any strategy wants.

**Liquidation distance.** Carry inventory is, by construction, directional perp exposure held _to collect funding_, so it carries liquidation risk on the **mark** price (not oracle — Section 1). Margin and liquidation use mark; funding uses oracle; they diverge precisely during the stress events when a carry position is most exposed. Constraints:

- `max_carry_notional` per asset, and the carry tilt is included in the aggregate gross/net exposure and margin-headroom checks ([../RISK.md](../RISK.md) §3.2–3.3). Carry exposure is **not** privileged: it consumes the same capital and leverage budget as MM inventory.
- Liquidation-distance floor: the gate requires the position's mark-to-liquidation buffer exceed a multiple of σ before allowing the carry tilt to grow. Initial margin = notional/leverage; maintenance ≈ half initial at max leverage (liquidation leverage ≈ 2× max) — margin tiers reduce max leverage for large positions ([./HYPERLIQUID.md](../venue/HYPERLIQUID.md)). CARRY must respect the per-asset margin table.
- An oracle/mark divergence flag ([../RISK.md](../RISK.md) §7.4) tightens the carry tilt: a large `|oracle − mark|` means the funding signal and the liquidation reference have decoupled, which is exactly when an unhedged carry position is dangerous.

**Capital usage.** Hourly carry yields are small in absolute bps; making them material tempts leverage, which is the trap. The honest accounting:

```
annualized_carry ≈ F_bps_per_hr · 24 · 365 / 100   (% per year, ignoring compounding/rate decay)
    e.g. 1 bp/hr ≈ 0.01% · 8760 ≈ 87.6%/yr notional   — but only if the rate persists, which it does not.
```

The headline annualization is misleading because rates mean-revert and flip; the realized yield is far lower and the variance/liquidation cost is real. CARRY's `gamma_carry` and `max_carry_notional` must be set so the strategy is a _modest tilt_ on MM inventory, sized to the funding edge net of risk — not a leveraged directional book. Capital is shared across the whole universe and allocated per instrument ([ADR-0005](../DECISIONS.md#adr-0005), [./ALLOCATOR.md](./ALLOCATOR.md)); a carry tilt on one alt competes with majors' MM inventory for the same margin.

## 7. Hedging options and their costs

The composed default (Channel A/B, Section 5) is **unhedged**: CARRY tilts MM inventory and accepts the directional/basis risk, priced via the variance term. For a cleaner, lower-variance carry, the position can be delta-hedged. Options, with costs, in increasing complexity:

| Hedge                           | Mechanism                                                                                                       | Cost / drawback                                                                                                                                                                                                                                                                                            |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Unhedged tilt (default)**     | CARRY biases MM inventory target; basis/direction risk priced as variance                                       | Simplest; full directional + basis risk; bounded by `gamma_carry`/`max_carry_notional`. The composable design's natural mode.                                                                                                                                                                              |
| **HL spot hedge**               | Short perp + long the same asset's HL spot (or vice versa) to neutralize delta; collect funding on the perp leg | Spot leg pays HL spot fees (taker 0.070%/maker 0.040%, ~2× perp — [./HYPERLIQUID.md](../venue/HYPERLIQUID.md)); ties up additional capital in spot; spot/perp basis still moves; only majors with deep HL spot books are viable. Spot asset index = `10000 + spot_index`.                                  |
| **Cross-venue spot hedge**      | Hedge delta on an external CEX spot (Binance/OKX)                                                               | Lowest perp-leg basis noise but adds an external venue dependency the recorder/sim must also capture for parity ([ADR-0003](../DECISIONS.md#adr-0003), [./SIGNALS.md](../SIGNALS.md)); cross-venue execution + transfer/withdrawal latency and fees; out of scope for the first pass — flagged, not built. |
| **Cross-perp / funding-spread** | Long the cheap-funding perp, short the rich-funding perp on a correlated pair                                   | Two directional legs, two funding streams, two liquidation surfaces; correlation risk; only sensible across highly correlated majors; deferred.                                                                                                                                                            |

For the first pass the **unhedged tilt is the only mode implemented**; spot and cross-venue hedges are documented here so the carry math (Section 2's `expected_basis_pnl`) is honest about what the default does and does not neutralize. Adding a hedge leg is a future Allocator/`navier-venue` concern: a hedge is just another `QuoteIntent`/exposure target on a second `AssetId`, composed by the same machinery.

## 8. Entry/exit thresholds vs forecast and convergence

CARRY's enter/exit/flip logic is threshold-on-forecast with hysteresis, evaluated against the funding forecast (Section 3), not the instantaneous rate:

```
ENTER  carry tilt on side s = −sign(F̂)   when  |F̂_horizon| ≥ enter_bps_per_hr
        AND  liquidation buffer ≥ buffer_min·σ   (gate, §6)
        AND  expected edge(q_carry*, H) > 0       (Section 2, net of variance + unwind)
HOLD   while |F̂| ≥ exit_bps_per_hr  AND  no flip-guard breach
SCALE  q_carry* tracks |F̂| / (γ_carry·σ²), re-clamped each tick to max_carry_notional
EXIT   release tilt toward 0 when |F̂| < exit_bps_per_hr   (MM sheds it passively)
FLIP   reverse only when F̂ crosses zero by flip_guard_bps  (avoid noise-driven reversals)
FREEZE no tilt change within boundary_window_s of the hour boundary
```

The thresholds are **mark-open** (Section 9). Their calibration is a research task: fit `enter`/`exit`/`flip_guard` from `fundingHistory` against the realized carry-vs-cost distribution, walk-forward validated in sim ([./RESEARCH.md](../RESEARCH.md), [./SIM.md](../RESEARCH.md)), with parity asserted between the Python/Polars forecast and the Rust `navier-signal` funding context ([ADR-0003](../DECISIONS.md#adr-0003)).

## 9. Parameters and starting ranges

**Starting ranges are engineering placeholders to bound the design, not tuned values.** Exact numbers — especially every threshold marked here — are open and will be calibrated in research and walk-forward sim ([./RESEARCH.md](../RESEARCH.md), [./SIM.md](../RESEARCH.md)). Per-instrument params are keyed by `AssetId` and validated at startup against the HL `meta` universe ([ADR-0005](../DECISIONS.md#adr-0005)).

| Parameter                       | Scope     | Meaning                                        | Starting range (placeholder)                     | Status        |
| ------------------------------- | --------- | ---------------------------------------------- | ------------------------------------------------ | ------------- |
| `gamma_carry`                   | per-asset | CARRY risk aversion in variance penalty        | 0.01–1.0 (relative to MM γ)                      | calibrate     |
| `horizon_hours` (`H`)           | per-asset | carry evaluation horizon                       | 1–8 hr                                           | calibrate     |
| `enter_bps_per_hr`              | per-asset | \|F̂\| to start wanting carry inventory         | 3–15 bps/hr                                      | **MARK OPEN** |
| `exit_bps_per_hr`               | per-asset | \|F̂\| to release tilt (< enter, hysteresis)    | 1–8 bps/hr                                       | **MARK OPEN** |
| `flip_guard_bps`                | per-asset | forecast margin past zero before reversing     | 2–10 bps/hr                                      | **MARK OPEN** |
| `boundary_window_s`             | global    | freeze tilt this long before hour boundary     | 5–60 s                                           | calibrate     |
| `max_carry_notional`            | per-asset | cap on carry-driven exposure                   | majors wide, alts tight; fraction of `gross_max` | calibrate     |
| `w_carry`                       | per-asset | weight of funding term in MM reservation price | small; capped < inventory-risk term              | calibrate     |
| `buffer_min` (σ-multiple)       | per-asset | min mark-to-liquidation buffer to grow tilt    | ≥ 5σ (placeholder)                               | calibrate     |
| forecast decay / mean-reversion | per-asset | funding persistence model (Section 3)          | from `fundingHistory` fit                        | calibrate     |

These compose with, and are subordinate to, the `navier-risk` limit categories ([../RISK.md](../RISK.md) §9): `max_carry_notional` is bounded by the per-asset `q_max` and the universe `gross_max`/`net_max`; a carry tilt never exceeds what the gate admits.

## Open questions

- **Enter/exit/flip thresholds** (`enter_bps_per_hr`, `exit_bps_per_hr`, `flip_guard_bps`) are deliberately **mark-open**. They depend on the realized funding-vs-cost distribution per asset, which must be fit from `fundingHistory` and walk-forward validated. Placeholders above bound the design only.
- **Funding forecast model.** Whether persistence-with-mean-reversion suffices, or a richer model (cross-venue `predictedFundings`, premium-trajectory regression within the hour) earns its complexity, is a research question. The forecast definition must be parity-identical in Rust and Python ([ADR-0003](../DECISIONS.md#adr-0003)).
- **HL interest-rate constant** in `F = avg_premium + clamp(interest − premium, ±0.0005)`: TODO-VERIFY the exact HL `interest` value (assumed 0.01%/8h ≈ 0.00125%/hr from Binance convention) against the live HL funding docs — HL may differ.
- **`predictedFundings` payload**: TODO-VERIFY exact shape and whether it forecasts HL's own next-hour rate or only constituent CEX venues, and whether `nextFundingTime` is reliably the next UTC hour boundary ([./HYPERLIQUID.md](../venue/HYPERLIQUID.md)).
- **`w_carry` ceiling vs inventory-risk term.** The cap that guarantees the funding term in the reservation price never dominates the AS/GLFT inventory-risk term during a volatility spike must be derived/measured, not guessed.
- **Hedging beyond unhedged tilt.** HL-spot, cross-venue spot, and cross-perp funding-spread hedges are documented (Section 7) but **not** in the first pass. Cross-venue legs add external market-data dependencies the recorder/sim must capture for parity before they can be trusted — deferred.
- **Boundary-freeze semantics.** Whether `boundary_window_s` should also widen MM quotes near the boundary (to avoid being picked off as the rate/oracle settles) is a coordination question with [./MARKET_MAKING.md](./MARKET_MAKING.md) and [../RISK.md](../RISK.md) §7.4, not yet decided.
- **Carry P&L attribution.** How funding cashflow is attributed to CARRY vs MM in the composed book (both contributed to the inventory that collected it) is a telemetry/accounting question for [../RESEARCH.md](../RESEARCH.md) parity reporting.
