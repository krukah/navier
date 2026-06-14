# Risk Framework

`navier-risk` is the mandatory pre-trade gate between strategy composition and the OMS. Every order that reaches Hyperliquid passes through it; nothing bypasses it. This document specifies what it checks, how it clamps/scales/vetoes, how it behaves on degraded connectivity and stale data, how it reconciles local against venue state, and the limit categories it exposes as configuration. It is a sibling of [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./OMS.md](./OMS.md), [./SIGNALS.md](./SIGNALS.md), and [./FRAMEWORK.md](./strategy/FRAMEWORK.md); shared vocabulary lives in [../GLOSSARY.md](./GLOSSARY.md). The runtime in which the gate executes is specified in [./RUNTIME.md](./RUNTIME.md); the venue primitives it relies on (`scheduleCancel`, `batchModify`, `cancelByCloid`) are in [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).

## 1. Position in the pipeline

Per [ADR-0002](./DECISIONS.md#adr-0002) strategies emit `QuoteIntent`s, never orders. The Allocator nets those intents and per-strategy `target_inventory` into a single per-instrument **target book** (see [./ALLOCATOR.md](./strategy/ALLOCATOR.md)). The risk gate runs on that composed target — once per instrument per engine tick — and then hands an approved target book to the OMS, which diffs it against believed resting state to produce an `OrderPlan` (see [./OMS.md](./OMS.md)).

```
strategies → Allocator (compose) → navier-risk (gate) → OMS (diff) → egress ring → control plane (sign/send)
                                         ▲
                                  this document
```

The gate sits inside the engine spin loop (step 7 of the hot path in [./RUNTIME.md](./RUNTIME.md)): after composition, before OMS diffing. Consequences:

- **It is allocation-free and syscall-free in steady state.** Limits live in pre-sized, core-local structures. No `.await`, no lock, no heap hit. Volatility-driven recomputation reuses owned buffers.
- **It is deterministic.** Same `(composed target, inventory view, FeatureSnapshot, limit config, risk state)` → same decision. This is the parity invariant ([ADR-0003](./DECISIONS.md#adr-0003)): the gate runs identically in live, [./SIM.md](./RESEARCH.md) replay, and research, because it reads the same `navier-core` types and the same `Clock`.
- **It is the single chokepoint.** There is no "fast path" around risk. A strategy cannot reach the wire ([ADR-0002](./DECISIONS.md#adr-0002) consequence). The gate is the last place exposure is bounded inside our box before the venue-side `scheduleCancel` dead-man's switch becomes the only remaining backstop.

The gate consumes signals (`navier-signal`) for volatility and toxicity, hence `navier-risk` depends on `navier-core` and `navier-signal` only — never on a strategy, never on `navier-hyperliquid`.

### 1.1 Gate verdicts

The gate does not merely accept/reject. For each level in the target book it can:

- **Pass** — level is within all limits, emitted unchanged.
- **Clamp** — level price moved inward (e.g. pulled away from mark band edge) or size reduced to the largest tick/lot-valid, ≥ $10 notional quantity that fits remaining headroom.
- **Scale** — proportional shrink applied across all levels of an instrument (or across the book) when an aggregate limit binds, preserving relative shape.
- **Veto** — level dropped entirely (e.g. would increase inventory past a hard cap; reduce-only violated).
- **Halt** — instrument-level or global quoting suppression: emit only cancels/reduce-only, no new risk-increasing quotes.
- **Kill** — fire the emergency path (Section 6): blanket cancel + `scheduleCancel`, suppress all intent generation.

Clamp/scale are preferred to veto where they preserve a valid maker quote — a clamped quote still earns spread and maker rebate; a vetoed one earns nothing and surrenders queue position. Veto/halt/kill are reserved for breaches that cannot be made safe by shrinking.

SKETCH (illustrative, not binding):

```rust
/// Mandatory pre-trade gate. Runs in the spin loop on the composed target book.
pub trait RiskGate {
    /// Apply all pre-trade checks + aggregate limits to one instrument's
    /// composed target, in place, returning a verdict summary. Allocation-free.
    fn admit(
        &mut self,
        asset: AssetId,
        target: &mut TargetBook,        // composed maker quotes (clamped/scaled/vetoed in place)
        inv: &InventoryView,            // looped-back fills → current position
        snap: &FeatureSnapshot<'_>,     // mark/oracle, sigma, VPIN, OFI, funding ctx
        now: EngineTime,                // injectable Clock (TSC-backed; virtual in sim)
    ) -> Verdict;

    /// Global state machine: connectivity, drawdown, kill switch. Polled each tick.
    fn posture(&self) -> RiskPosture;   // Normal | Defensive | Halt | Killing
}

pub enum Verdict { Passed, Clamped, Scaled, Vetoed, Halted }
pub enum RiskPosture { Normal, Defensive, Halt, Killing }
```

## 2. Pre-trade checks (per order/level)

These run on every level of the composed target before any aggregate check. They are cheap, local, and catch malformed or pathological quotes regardless of which strategy produced them. All price/size math is on `navier-core` fixed-point newtypes; floating point appears only inside signal/volatility math and is converted to tick/lot-valid newtypes before comparison (per conventions).

### 2.1 Price sanity vs mark

Reject or clamp any quote price too far from the venue **mark** price. Mark (not oracle, not our microprice) is the venue's own margin/liquidation reference and is the right anchor for "is this price absurd." Define a per-instrument band:

```
band_bps = price_band_bps[asset]                 # e.g. 50–300 bps, market-dependent
lo = mark * (1 - band_bps/1e4)
hi = mark * (1 + band_bps/1e4)
bid quote px must be ≤ hi and ≥ lo ; ask likewise
```

Action: a maker bid above `hi` or ask below `lo` is pathological (it would post through the band toward a cross) → **clamp** inward to the band edge, or **veto** if clamping would invert the quote relative to its side. A quote outside the band on the safe side (deep bid far below mark) is allowed but flagged — deep quotes are not a price-sanity hazard, they are an inventory/notional question handled in Section 3.

Note the price-purpose discipline from [../GLOSSARY.md](./GLOSSARY.md): **mark** drives margin/liquidation/TP-SL; **oracle** drives funding. The price-sanity check uses mark. The funding-spike defense (Section 7.4) uses oracle. Never conflate them.

### 2.2 Fat-finger size

Reject any single level whose size exceeds a per-instrument absolute cap, expressed two ways and enforced as the min:

```
max_level_qty[asset]            # absolute lot cap, e.g. f(median trade size, top-of-book depth)
max_level_notional[asset]       # px * sz cap in USD, e.g. 5_000–100_000
admit_qty = min(req_qty, max_level_qty, floor(max_level_notional / px to lot))
```

This is a structural guard against a miscalibrated strategy or a unit error in params, independent of inventory limits. A level that exceeds the cap is **clamped** down, not vetoed, unless the clamped size falls below the $10 min-notional, in which case it is **vetoed** (you cannot post a sub-$10 order on HL).

### 2.3 Minimum notional and rounding validity

Every emitted level must satisfy HL's constraints (encoded in `navier-core` newtypes, enforced authoritatively in `navier-hyperliquid`, but re-checked here as defense-in-depth):

- `px * sz ≥ $10` (min notional). A level that cannot be rounded up to ≥ $10 within other caps is **vetoed**.
- Price respects ≤ 5 significant figures **and** ≤ `MAX_DECIMALS − szDecimals` decimals (`MAX_DECIMALS = 6` for perps).
- Size respects `szDecimals` lot.

The gate does not re-derive rounding — that is `navier-core`/`navier-hyperliquid`'s job — but it asserts the invariant and vetoes any level that arrives un-rounded (a sign of an upstream bug). In debug builds this is a hard assert; in release it is a veto + telemetry counter, never a panic in-loop (per error conventions).

### 2.4 Reduce-only enforcement

Two directions of enforcement:

1. **Respect intent flags.** A `QuoteIntent` (or composed level) tagged `reduce_only` that would _increase_ absolute inventory on the current position is **vetoed**. This catches a stale sign in a strategy or Allocator.
2. **Force reduce-only under posture.** When `RiskPosture` is `Defensive` or `Halt` (Section 5/6), the gate **forces** `reduce_only` on all surviving levels and vetoes any risk-increasing level outright. In `Halt`, only inventory-reducing maker quotes survive; the book is one-sided toward flat.

Reduce-only correctness depends on the inventory view being accurate, which depends on reconciliation (Section 8). A divergence between believed and venue position is itself a risk event.

### 2.5 Maker-only / TIF discipline

`navier` quotes are `Alo` (post-only) per [ADR-0006](./DECISIONS.md#adr-0006) and conventions. The gate asserts every quoting level carries maker-only TIF and vetoes any non-`Alo` level that is not an explicit, risk-budgeted taking intent from PREDICTION (see [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md) §prediction). Taking intents are gated separately and far more tightly (Section 4.4): they must clear a hard expected-edge-over-cost check before admission.

## 3. Position & inventory limits

Per-instrument and aggregate. Keyed by `AssetId`; aggregate limits span the configured universe (BTC, ETH, SOL + curated liquid alts, [ADR-0005](./DECISIONS.md#adr-0005)). The gate evaluates the _post-fill_ position the target book would imply at worst case (assume every resting maker quote fills) and clamps so that worst case stays inside limits.

### 3.1 Per-instrument inventory

```
q          = signed position (base units), from InventoryView (looped-back fills)
q_max[asset]   = hard cap on |q|, base units (or notional: |q| * mark)
q_soft[asset]  = soft cap; beyond it, only inventory-reducing levels admitted
```

Behavior:

- `|q| ≥ q_max`: **veto** all risk-increasing levels on the offending side; force reduce-only. The MM's own inventory skew (AS/GLFT reservation price, [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md)) should already be pulling inventory back; the gate is the hard floor under it, not the primary mechanism.
- `q_soft ≤ |q| < q_max`: **clamp** risk-increasing level sizes so the worst-case post-fill `|q|` does not exceed `q_max`. The available headroom on the increasing side is `q_max − |q|`, allocated across that side's levels (proportional scale).
- `|q| < q_soft`: pass to aggregate checks.

The MM reservation-price skew and the gate are layered: skew is continuous and economic (it costs spread to hold inventory), the gate is discrete and hard (it refuses to exceed a cap). The CARRY tilt biases the _target_ inventory the MM mean-reverts toward ([ADR-0006](./DECISIONS.md#adr-0006)); the gate caps the _realized_ inventory regardless of carry attractiveness. A carry-positive position is still vetoed at `q_max`.

### 3.2 Aggregate gross / net exposure

Across the universe, with majors and alts treated distinctly because alts carry fatter tails and thinner books:

```
gross = Σ_i |q_i| * mark_i          # total absolute notional
net   = | Σ_i sign_i * q_i * mark_i |# directional notional (beta-unaware, raw)
net_beta = | Σ_i β_i * q_i * mark_i |# optional: beta-weighted to BTC, β from research
```

Limits:

```
gross_max          # total deployed notional ceiling (function of account equity & leverage)
net_max            # directional exposure ceiling — caps "secretly running a trend book"
net_beta_max       # beta-weighted directional ceiling (preferred if β estimates are trusted)
gross_max_alts     # sub-ceiling on the alt sleeve only (alts ≤ this fraction of gross)
per_asset_notional_max[asset]   # already covered per-instrument; aggregate re-checks
```

When `gross` or `net` would be breached by the composed targets, the gate **scales** all risk-increasing levels across instruments proportionally so worst-case aggregate exposure lands at the ceiling. Scaling preserves the _shape_ the Allocator chose (relative sizes, skews) while shrinking magnitude. Reducing levels are never scaled down — we always want to be able to get flatter.

Alts get a tighter regime: `gross_max_alts` bounds the alt sleeve independently, and per-alt `q_max` is set off thinner liquidity (top-of-book depth, day notional volume) so a single alt cannot dominate. Universe membership and the liquidity/turnover thresholds that admit an alt are config-driven and reviewed on a cadence ([ADR-0005](./DECISIONS.md#adr-0005)); see [./MARKETS.md](./RISK.md) for the universe spec.

### 3.3 Margin / leverage headroom

The gate keeps realized exposure inside a leverage envelope strictly tighter than the venue's liquidation threshold. HL initial margin = `notional / leverage`; maintenance margin = half the initial margin at max leverage (liquidation leverage = 2× max). We never quote into liquidation territory:

```
effective_leverage = gross / account_equity
effective_leverage ≤ max_effective_leverage   # config, well below per-asset maxLeverage
margin_buffer = account_value − maintenance_margin_required ≥ margin_buffer_min
```

If `margin_buffer` falls below `margin_buffer_min`, posture escalates to `Defensive` (Section 5) — force reduce-only, stop adding notional. The margin tier table (lowerBound notional → maxLeverage) is pulled live from the HL `meta` response `marginTables` at startup ([ADR-0005](./DECISIONS.md#adr-0005)); the gate reads per-asset maxLeverage from there, never hard-coded.

## 4. Toxicity, volatility, and predictive widening

The gate is not only a static limiter; it widens/pulls defensively on signal. These hooks read `FeatureSnapshot` (`navier-signal`) and modulate clamps. They overlap with MM's own adverse-selection widening ([./MARKET_MAKING.md](./strategy/MARKET_MAKING.md)) but live in risk as a _floor_: even if a strategy fails to widen, the gate does.

### 4.1 Volatility scaling

```
sigma = realized vol estimate from navier-signal (per asset, short horizon)
if sigma > sigma_hi[asset]: scale level sizes by f(sigma), widen min half-spread
```

High realized vol → smaller sizes, wider mandatory minimum half-spread off mark. This is a size/price clamp, not a veto, until `sigma` crosses a hard ceiling that triggers `Defensive`.

### 4.2 VPIN / toxicity defense

VPIN-style order-flow toxicity (Easley–López de Prado–O'Hara, [../GLOSSARY.md](./GLOSSARY.md)) is a defensive trigger: rising one-sided informed flow means our resting quotes are being adversely selected.

```
if vpin > vpin_hi[asset]: widen mandatory half-spread; cap size; on vpin > vpin_kill: halt instrument quoting
```

### 4.3 OFI-burst pull

A multi-level OFI burst (Cont–Kukanov–Stoikov) predicts imminent price move (`ΔP ≈ β·OFI`). The gate enforces a mandatory pull/widen on the side the burst predicts adverse fills, independent of whether PREDICTION already skewed. This is the Glosten–Milgrom adverse-selection defense as a hard floor.

### 4.4 Taking-intent budget

PREDICTION may emit taking (non-maker) intents under a tight budget ([ADR-0006](./DECISIONS.md#adr-0006)). The gate enforces that budget as a hard, separate limit:

```
taker_notional_budget_per_min     # rolling cap on taker notional
taker_min_edge_bps                # required expected edge over (taker fee + adverse-selection cost)
```

A taking intent is **vetoed** unless `expected_edge_bps ≥ taker_min_edge_bps` and the rolling taker budget has headroom. Taker fees are real cost (base ~4.5 bps, [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)); this prevents PREDICTION from bleeding the maker rebate edge away in taker fees.

## 5. Drawdown limits & posture state machine

`navier-risk` owns a global posture state machine, polled each tick and advanced by drawdown, connectivity (Section 7), margin (3.3), and toxicity (4.2) events.

```
Normal     → quote both sides, all strategies, full size
Defensive  → force reduce-only, widen spreads, shrink size; no new risk-increasing notional
Halt       → cancel all risk-increasing quotes; only inventory-reducing maker quotes; no taking
Killing    → emergency: blanket cancel + scheduleCancel armed; all intent generation suppressed
```

Transitions are sticky with hysteresis to avoid flapping: escalation is immediate on breach; de-escalation requires the triggering condition to clear _and_ a cooldown to elapse.

### 5.1 Drawdown triggers

PnL is mark-based (unrealized tracks mark, realized from fills, funding accrued on oracle — see Section 7.4 and [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)). Three nested drawdown limits:

```
dd_soft     # intraday drawdown from session high → Defensive (e.g. 1–3% of equity)
dd_hard     # larger intraday drawdown → Halt (e.g. 3–6%)
dd_kill     # catastrophic intraday drawdown → Killing (e.g. 6–10%)
dd_window   # the rolling window over which drawdown is measured (intraday / since session start)
loss_rate_kill   # max loss velocity ($/min) → Killing even before dd_kill absolute level
```

`loss_rate_kill` catches a fast bleed (e.g. caught on the wrong side of a spike) before the absolute drawdown limit would, complementing the level-based limits. All thresholds are fractions of a configured equity base, not raw dollars, so they scale with account size.

### 5.2 Manual operator controls

The operator can force any posture transition out-of-band (a control-plane command, not a hot-path decision): force `Halt`, force `Killing`, or clear back to `Normal`. Operator `Killing` is the panic button; it arms the same emergency path as an automatic kill (Section 6). Operator de-escalation overrides hysteresis (you can always re-enable quoting manually after inspecting state).

## 6. Kill switch & emergency shutdown

`Killing` fires on: `dd_kill`/`loss_rate_kill` breach, sustained connectivity loss (Section 7), margin exhaustion, `vpin_kill`, reconciliation divergence beyond tolerance (Section 8), or operator command. On entry:

1. **Suppress intent generation** — strategies stop producing, the gate emits no new quotes. (Engine keeps spinning; it is not killed mid-iteration.)
2. **Blanket cancel** — emit a full cancel `OrderPlan` (batched `cancel` / `cancelByCloid`, [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)) for all believed resting orders, across all instruments, prioritized over any other egress traffic.
3. **Arm/advance `scheduleCancel`** — ensure the venue-side dead-man's switch (Section 7.1) is set to a near-future time so that even if the process dies mid-shutdown, the venue cancels everything within seconds.
4. **Confirm** — wait for `orderUpdates` to confirm cancels (control plane), reconcile to zero resting, flush telemetry and the recorder.

Emergency shutdown is distinct from graceful shutdown (stop intents → cancel → confirm → drain rings → stop engine, per [./RUNTIME.md](./RUNTIME.md)): emergency skips the orderly drain and leans on `scheduleCancel` as the backstop. **Defense-in-depth:** pre-trade checks + position/drawdown limits + connectivity-state widening + kill switch + venue-side `scheduleCancel` are five layers, so worst-case exposure is bounded even if the process dies uncleanly mid-emergency.

The cancel allowance helps here: HL gives cancels a higher rate-limit cap (`min(limit+100000, limit*2)`, [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)), so a blanket cancel is unlikely to be throttled even when quoting requests are exhausted.

## 7. Connectivity, stale data, clock skew, funding spikes

The latency reality ([cross-cutting principles](../README.md)) is that venue RTT over the public internet/AWS dominates and disconnects happen without announcement. The gate's connectivity-state machine is the primary defense; `scheduleCancel` is the backstop that holds even when our process is gone.

### 7.1 The `scheduleCancel` dead-man's switch (venue capability)

HL provides `scheduleCancel` (cancel-on-disconnect): a scheduled time ≥ 5s in the future at which **all** open orders auto-cancel ([./HYPERLIQUID.md](./venue/HYPERLIQUID.md); confirmed venue capability). A liveness task on the control plane pushes this time forward continuously (every few seconds). If our process dies, stalls, or loses connectivity past the schedule, the venue cancels everything within seconds without us. Constraints the liveness task respects: time must be ≥ 5s out, ≥ 5s between operations, max 10 actual fires per UTC day (the cap is on fires, not reschedules). This is `navier`'s worst-case exposure bound and the reason a hard local stall is survivable.

The gate does not _own_ the liveness task (that is control-plane, [./RUNTIME.md](./RUNTIME.md)) but it owns the _policy_: how far ahead to schedule, when to collapse the schedule to "cancel now" (on `Killing`), and the connectivity-state transitions that the liveness task and reconnect supervisor act on.

### 7.2 WS / REST disconnect handling

The engine learns of connectivity state via the ingress ring (the control plane signals disconnect/reconnect as events). On disconnect:

```
on WS market-data disconnect:      posture → Defensive immediately (widen/halt new quotes)
on user-channel disconnect:        posture → Defensive (we are blind to our own fills)
on sustained disconnect > t_halt:  posture → Halt
on sustained disconnect > t_kill:  posture → Killing (rely on scheduleCancel)
```

We cannot place orders while disconnected, but we _can_ be filled on already-resting orders and not know it — hence losing the **user channels** (`orderUpdates`/`userFills`) is as dangerous as losing market data: our inventory view goes stale. The gate treats user-channel loss as a first-class trigger.

On reconnect, the gate does **not** resume `Normal` until the reconnect/resync supervisor ([./RUNTIME.md](./RUNTIME.md)) has re-seeded state from `isSnapshot` acks and info queries (`clearinghouseState`, `openOrders`) and reconciliation (Section 8) confirms believed = venue within tolerance. Quoting resumes only after resync clears.

### 7.3 Stale-data detection & clock skew

Connection "up" is not sufficient; data must be _fresh_. The gate tracks per-feed staleness using the injectable `Clock` (TSC-backed `quanta` in prod, virtual in sim — [./RUNTIME.md](./RUNTIME.md)):

```
age(feed) = now_monotonic − last_event_monotonic[feed]
if age(l2Book/bbo) > stale_book_ms:   posture → Defensive (book may be stale → adverse selection)
if age(trades)     > stale_trade_ms:  toxicity/flow signals degrade → widen
if age(user)       > stale_user_ms:   inventory view suspect → Defensive, force reduce-only
```

Per-feed thresholds because feed cadences differ (`bbo` only fires on BBO change; `l2Book` ~continuously; funding hourly). A feed going quiet during _high_ volatility (when we'd expect frequent updates) is more alarming than during a calm — staleness thresholds may be modulated by `sigma`.

**Clock skew.** Two clocks ([./RUNTIME.md](./RUNTIME.md)): the monotonic engine clock (TSC, in-loop, valid only because engine threads are core-pinned) drives staleness/ordering; wall-clock (unix ms) is used only at edges for nonces, `expiresAfter`, `scheduleCancel` times, and recorded timestamps. The gate cross-checks venue-supplied timestamps on incoming events against wall-clock at ingest (on the control plane) and against the engine clock for ordering:

```
skew = local_wall_ms − venue_event_time_ms
if |skew| > clock_skew_warn_ms:  telemetry warning (NTP drift suspected)
if |skew| > clock_skew_halt_ms:  posture → Defensive (nonces/expiresAfter correctness at risk)
```

Clock skew matters because nonces must be ms timestamps within `(T−2d, T+1d)` of venue block time and strictly increasing within the 100-nonce window ([./HYPERLIQUID.md](./venue/HYPERLIQUID.md)). A drifting local clock can push nonces out of the accepted window or cause `expiresAfter` to reject our actions (a stale `expiresAfter` cancel costs 5× the normal address rate limit — [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)), so detecting skew early is a correctness and a rate-limit concern. NTP discipline on the box is assumed; the gate detects when it has failed.

### 7.4 Funding-spike handling

HL funding is **hourly**, paid on the **oracle** price (not mark, not Binance's 8h convention — [../GLOSSARY.md](./GLOSSARY.md), [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)): `payment = size · oracle_px · rate`, with `F = avg_premium + clamp(interest − premium, ±0.0005)`, capped at 4%/hour. The gate watches the predicted/observed funding context in `FeatureSnapshot`:

```
expected_funding_cost = |q| · oracle_px · F        # per hour, on current inventory
if F approaches the 4%/hr cap, or expected_funding_cost > funding_cost_halt:
    posture → Defensive on the carry-negative side; force shed of carry-negative inventory
```

Two distinct hazards:

1. **Carry-negative inventory through a funding boundary.** If we are holding inventory that pays funding at a spiking rate, the gate forces accelerated shedding (reduce-only on the costly side) so we are not caught paying a near-cap rate at the hourly boundary. This is the risk-side complement to CARRY's economic tilt: CARRY _wants_ carry-positive inventory; the gate _forces out_ carry-negative inventory when the rate spikes.
2. **Oracle/mark divergence.** A funding spike is often accompanied by oracle ≠ mark divergence. The price-sanity check (2.1) stays on mark; the funding check stays on oracle; the gate must use each for its purpose. A large `|oracle − mark|` is itself a flag (dislocation / manipulation pressure on the index) and tightens spreads.

## 8. Local vs venue state reconciliation

The gate's decisions are only as good as the `InventoryView` and the OMS's believed resting state. Reconciliation is split: the **diff/decision** is hot-path (OMS, in-loop), the **authoritative reconcile** is control-plane and loops corrections back through the ingress ring (per [./OMS.md](./OMS.md) and [./RUNTIME.md](./RUNTIME.md)).

What the gate cares about:

- **Inventory truth.** `InventoryView` is built from looped-back `userFills`. On every (re)connect, and periodically, the control plane re-queries `clearinghouseState` and reconciles believed position against venue position per `AssetId`. A divergence beyond `inv_reconcile_tol[asset]` (lot-level tolerance for in-flight fills) is a risk event: posture → `Defensive`, and if the divergence exceeds `inv_reconcile_halt`, → `Halt` until resolved. We do not quote confidently on a position we cannot confirm.
- **Resting truth.** Believed resting orders (keyed by `Cloid`/`Oid`) are reconciled against `openOrders`/`frontendOpenOrders` and the `orderUpdates` stream. Orphan resting orders at the venue that the OMS does not know about are immediately cancelled (`cancelByCloid`/`cancel`); believed-resting orders absent at the venue are treated as filled-or-cancelled and the inventory view corrected. Until resting state is reconciled post-reconnect, the gate withholds `Normal`.
- **Nonce/rate-limit budget.** The gate is aware of (does not own) the rate-limit governor's state ([./RUNTIME.md](./RUNTIME.md)): IP weight (1200/min), per-address request budget (1/USDC traded + 10k buffer; 1/10s when throttled), and the open-order cap (1000 + 1/5M USDC, capped 5000). If budget is near exhaustion, the gate prefers `batchModify` requotes (IP weight `1 + floor(n/40)`) and may suppress marginal quote churn — a quote not worth its rate-limit cost is vetoed. At the open-order cap, new risk-increasing levels are vetoed (the venue would reject them anyway); reduce-only/cancel always allowed.

Reconciliation tolerance accounts for the inherent race: fills in flight between our last view and the venue's authoritative state. The tolerance is lot-scaled, not zero; only divergence beyond the in-flight band is treated as a genuine fault.

## 9. Configuration: limit categories

All limits are configuration, validated at startup against the HL `meta` universe ([ADR-0005](./DECISIONS.md#adr-0005)), keyed by `AssetId` where per-instrument. **Starting ranges below are engineering placeholders to bound the design, not tuned values — exact numbers are open (Section 10) and will be calibrated in research and walk-forward sim ([./SIM.md](./RESEARCH.md), [./RESEARCH.md](./RESEARCH.md)).**

| Category         | Parameter                                            | Scope              | Starting range (placeholder)        |
| ---------------- | ---------------------------------------------------- | ------------------ | ----------------------------------- |
| Price sanity     | `price_band_bps`                                     | per-asset          | 50–300 bps off mark                 |
| Fat-finger       | `max_level_qty`                                      | per-asset          | f(depth, median trade)              |
| Fat-finger       | `max_level_notional`                                 | per-asset          | $5k–$100k                           |
| Min notional     | (HL `$10` enforced)                                  | per-order          | $10 (venue)                         |
| Inventory        | `q_soft` / `q_max`                                   | per-asset          | majors wide, alts tight             |
| Aggregate        | `gross_max`                                          | universe           | f(equity, `max_effective_leverage`) |
| Aggregate        | `net_max` / `net_beta_max`                           | universe           | fraction of `gross_max`             |
| Aggregate        | `gross_max_alts`                                     | alt sleeve         | e.g. ≤ 20–40% of `gross_max`        |
| Leverage         | `max_effective_leverage`                             | universe           | well below per-asset maxLeverage    |
| Margin           | `margin_buffer_min`                                  | account            | f(maintenance margin)               |
| Volatility       | `sigma_hi` / `sigma_kill`                            | per-asset          | research-calibrated                 |
| Toxicity         | `vpin_hi` / `vpin_kill`                              | per-asset          | research-calibrated                 |
| Taker            | `taker_notional_budget_per_min`                      | per-asset/universe | tight                               |
| Taker            | `taker_min_edge_bps`                                 | per-asset          | > taker fee + adverse cost          |
| Drawdown         | `dd_soft` / `dd_hard` / `dd_kill`                    | account            | 1–3% / 3–6% / 6–10% equity          |
| Drawdown         | `loss_rate_kill`                                     | account            | $/min, equity-scaled                |
| Drawdown         | `dd_window`                                          | account            | intraday / session                  |
| Connectivity     | `t_halt` / `t_kill`                                  | global             | seconds → tens of seconds           |
| Staleness        | `stale_book_ms` / `stale_trade_ms` / `stale_user_ms` | per-feed           | f(feed cadence)                     |
| Clock            | `clock_skew_warn_ms` / `clock_skew_halt_ms`          | global             | tens / hundreds of ms               |
| Funding          | `funding_cost_halt`                                  | per-asset          | f(rate cap, inventory)              |
| Reconcile        | `inv_reconcile_tol` / `inv_reconcile_halt`           | per-asset          | lot-scaled tolerance                |
| Posture          | hysteresis cooldowns                                 | global             | seconds                             |
| `scheduleCancel` | schedule lead, fire policy                           | global             | ≥ 5s lead (venue floor)             |

Config is versioned and the same config flows through live and sim for parity. Per-instrument enablement of strategies and the alt-universe membership/turnover thresholds live alongside these in the universe spec ([./MARKETS.md](./RISK.md)).

SKETCH (illustrative, not binding):

```rust
pub struct RiskLimits {
    pub per_asset: HashMap<AssetId, AssetLimits>,   // built/validated from HL meta at startup
    pub aggregate: AggregateLimits,                 // gross/net/leverage/margin
    pub drawdown:  DrawdownLimits,                  // soft/hard/kill + loss_rate + window
    pub connectivity: ConnectivityLimits,           // t_halt/t_kill, staleness per feed, skew
    pub funding:   FundingLimits,                   // funding_cost_halt per asset
    pub reconcile: ReconcileTolerances,             // inv tol/halt per asset
    pub schedule_cancel: ScheduleCancelPolicy,      // lead, fire policy
}
```

## Open questions

- **All numeric limit values are open.** The Section 9 ranges are placeholders to bound the design; every threshold is to be calibrated against recorded data in research and walk-forward sim before live capital. Drawdown/loss-rate/equity-fraction bases especially need real account-size grounding.
- **Beta-weighted net exposure.** Whether `net_beta_max` (beta-to-BTC weighting) is preferred over raw `net_max` depends on having trustworthy, regime-stable per-alt betas from research. Until those exist, raw net is the binding limit. Open: beta estimation method, refresh cadence, regime-conditioning.
- **`max_effective_leverage` vs per-asset margin tiers.** The exact full margin-tier table (lowerBound notionals → maxLeverage per asset) must be pulled live from the HL `meta` `marginTables`; structurally understood but specific tiers not enumerated. TODO-VERIFY against a live `meta` response. The relationship between our `max_effective_leverage` envelope and the per-asset tier-reduced maxLeverage at large position size needs to be made explicit per asset.
- **Mark price exact formula for the price-sanity band.** Mark = median of (oracle + 150s EMA of (HL mid − oracle); median of HL best bid/ask/last; weighted median of CEX perp mids). We consume `markPx` from `activeAssetCtx`; the band logic does not recompute it. Confirm `markPx`/`oraclePx` field set and types from a live `metaAndAssetCtxs`/`activeAssetCtx` response. TODO-VERIFY.
- **Funding spike thresholds.** The 4%/hour cap and hourly-on-oracle mechanics are confirmed; the `funding_cost_halt` trigger and how aggressively to force-shed carry-negative inventory near the boundary are open and interact with CARRY's economic tilt ([./MARKET_MAKING.md](./strategy/MARKET_MAKING.md)) — the netting of "risk forces out / carry wants in" must be specified in the Allocator contract.
- **VPIN bucketing and horizon.** Volume-bucket size and the `vpin_hi`/`vpin_kill` thresholds are research artifacts; the volume-clock parameterization must match between live `navier-signal` and Python research for parity ([./SIGNALS.md](./SIGNALS.md), [ADR-0003](./DECISIONS.md#adr-0003)).
- **Reconciliation cadence vs rate-limit cost.** How often the control plane re-queries `clearinghouseState`/`openOrders` for periodic (not just on-reconnect) reconciliation trades off staleness risk against info-query rate-limit weight. Open: cadence, and whether to lean on `webData2`/`webData3` push instead of polling (webData schema not fully enumerated — TODO-VERIFY).
- **Open-order cap behavior at ≥ 1000 orders.** Exact rejection rules for reduce-only/trigger orders at the cap, and the precise `$10` min-notional rejection threshold, should be confirmed against the live rate-limits page. TODO-VERIFY. Affects whether the gate's "veto risk-increasing at cap, allow reduce-only" policy matches venue behavior exactly.
- **Per-agent/sub-account budget partitioning.** If quoting is spread across multiple agent wallets/sub-accounts (to widen the 100-nonce window and multiply rate-limit/open-order budgets — [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)), the gate's aggregate exposure limits must net across them while rate-limit/open-order budgets are per-address. The mapping of `AssetId` → agent/sub-account and how aggregate vs per-address limits compose is open.
- **Drawdown PnL basis during disconnect.** When user channels are down and the inventory view is stale, mark-based unrealized PnL (hence drawdown triggers) is uncertain. Whether to freeze drawdown evaluation, use last-known position at current mark, or escalate straight to `Halt` on user-channel loss needs deciding (current lean: `Defensive` + force reduce-only, escalate on duration).
