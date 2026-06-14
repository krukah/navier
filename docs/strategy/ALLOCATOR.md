# Strategy Composition: the Allocator

> Status: design pass (docs-first, per [ADR-0004](../DECISIONS.md#adr-0004)). Every Rust block here is a **SKETCH** — illustrative trait/type shape, not compiled, not binding at field level.
> Canon: terminology is defined once in [GLOSSARY.md](../GLOSSARY.md) and used verbatim. This document is the authoritative expansion of [FRAMEWORK.md](./FRAMEWORK.md) §4 (which sketches the fold and points here for the policy). Siblings: [strategy/MARKET_MAKING.md](./MARKET_MAKING.md), [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md), [strategy/PREDICTION.md](./PREDICTION.md), [RISK.md](../RISK.md), [OMS.md](../OMS.md), [SIGNALS.md](../SIGNALS.md), [venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md). Decisions: [ADR-0002](../DECISIONS.md#adr-0002) (strategies first-class/composable, Allocator first-class), [ADR-0005](../DECISIONS.md#adr-0005) (shared capital/budget per instrument), [ADR-0006](../DECISIONS.md#adr-0006) (the three edges compose — prediction skews MM quotes, carry biases the inventory target).

The Allocator (a.k.a. Portfolio, [GLOSSARY.md](../GLOSSARY.md#allocator--portfolio)) is the composition operator: the deterministic, pure fold that takes the per-strategy `IntentBuf` and per-strategy `target_inventory`, plus the shared `InventoryView` and the per-instrument budget, and produces **one** venue-facing **target book** per instrument. It is the analogue of the CFR tree walk that composes per-node regrets into one coherent profile ([FRAMEWORK.md](./FRAMEWORK.md) §0): the strategies do not know about each other; composition happens **once**, here, in `navier-strategy`, before risk and the OMS.

This document is where the conflict-resolution and weighting policy lives — the artifact [FRAMEWORK.md](./FRAMEWORK.md) §4.2, [RISK.md](../RISK.md) §1, [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §5, and [strategy/PREDICTION.md](./PREDICTION.md) §7 all defer to. It specifies _how_ distinct exposures net, _how_ overlapping levels merge, _how_ opposing intents collapse (the self-trade defense), and _how_ the shared capital/rate-limit budget is split — and it is explicit that all of it starts as simple config policy and is documented as first-class so it can be made richer later without touching the strategies.

## 1. Role and position in the pipeline

```mermaid
flowchart LR
    subgraph STRAT["strategies (N, each pure)<br/>IntentBuf + target_inventory"]
        direction TB
        mm["MM"]
        carry["CARRY"]
        pred["PREDICTION"]
    end
    STRAT --> alloc["Allocator<br/>(compose — this document)"]
    alloc --> risk["navier-risk<br/>(gate)"]
    risk --> oms["OMS<br/>(diff)"]
    oms --> egr["egress ring"]
```

Step 5 of the engine spin loop ([RUNTIME.md](../RUNTIME.md), [FRAMEWORK.md](./FRAMEWORK.md) §1): after every enabled strategy has written into the reused `IntentBuf`, before the risk gate.

**Inputs**

- the per-strategy `IntentBuf` — every `QuoteIntent` is tagged with its originating `StrategyId` ([GLOSSARY.md](../GLOSSARY.md#strategyid)) in its `source` field, which is the provenance the Allocator nets, weights, and attributes on;
- each enabled strategy's `target_inventory(snap, asset)` — the signed desired exposure ([GLOSSARY.md](../GLOSSARY.md#target_inventory)), read once per strategy per instrument;
- the per-strategy `StrategyWeight` and per-instrument capital/budget allocation (config; §6);
- the shared, read-only `InventoryView` — actual signed position per instrument from looped-back fills ([FRAMEWORK.md](./FRAMEWORK.md) §4.3, [OMS.md](../OMS.md));
- the `FeatureSnapshot` for the tick (for the microprice anchor, tick/lot metadata, and the funding/prediction context the blend reads).

**Output** — exactly one **target book** per instrument ([GLOSSARY.md](../GLOSSARY.md#target-book)): a single set of maker-only (`Alo`) quotes, tick/lot-rounded and ≥ $10 notional, handed to [RISK.md](../RISK.md) and then to [OMS.md](../OMS.md). **One shared set of resting orders per instrument regardless of how many strategies contributed** — the defining property, and the reason the open-order and rate-limit budgets are conserved ([ADR-0002](../DECISIONS.md#adr-0002), [ADR-0005](../DECISIONS.md#adr-0005)).

**Pure and deterministic (parity-critical).** The Allocator is a pure fold of `(intents, target_inventories, inventory, weights, budgets, snapshot) → target book`. No I/O, no clock except via `snap.t_engine`, no allocation in steady state. Same inputs → same target book in live, [SIM.md] replay, and research — it runs through the _same_ `navier-strategy` code path in all three ([ADR-0003](../DECISIONS.md#adr-0003)), and is itself a unit-testable pure function (the composition-test tier in [FRAMEWORK.md](./FRAMEWORK.md) §7).

**What the Allocator does not do.** It does **not** clamp risk — position/notional/leverage/drawdown limits and defensive widening are [RISK.md](../RISK.md), which runs _after_ composition on the composed book and may clamp/scale/veto/halt. It does **not** diff orders — turning the target book into wire actions (`place`/`cancel`/`batchModify`) against believed resting state is [OMS.md](../OMS.md). The Allocator **proposes** one coherent target book; risk **disposes**; the OMS **executes the minimal diff**. Keeping these crisp is deliberate: composition is _strategy arbitration_, risk is _exposure bounding_, the OMS is _order-lifecycle correctness_ — three distinct concerns, three crates ([GLOSSARY.md](../GLOSSARY.md#navier-strategy), [GLOSSARY.md](../GLOSSARY.md#navier-risk), [GLOSSARY.md](../GLOSSARY.md#navier-oms)).

> **SKETCH** — the Allocator trait and the compose signature (illustrative, not binding — [ADR-0004](../DECISIONS.md#adr-0004)):
>
> ```rust
> // navier-strategy::allocator — pure, deterministic, allocation-free in steady state.
>
> /// Per-strategy static weight + budget share. Hot-reloadable config (§7); not code.
> pub struct StrategyWeight {
>     pub id:            StrategyId,
>     pub enabled:       bool,        // per (StrategyId, AssetId); mirrors Strategy::enabled
>     pub inv_weight:    f64,         // weight in the target_inventory blend (§2)
>     pub priority:      u8,          // tie-break rank for genuine same-level conflicts (§4)
>     pub capital_share: f64,         // fraction of the per-instrument budget this strategy may claim (§6)
>     pub taker_share:   f64,         // fraction of the taker budget (PREDICTION only; 0 for MM/CARRY)
> }
>
> /// The composed, per-instrument desired resting book handed to risk → OMS.
> pub struct TargetBook { /* per-asset: maker-only Alo levels (price, qty, reduce_only),
>     net desired-inventory lean, provenance for attribution; tick/lot/min-notional valid */ }
>
> pub trait Allocator {
>     /// THE composition operator. Pure fold over all enabled strategies' contributions
>     /// for one tick into one TargetBook per instrument. Works in pre-sized scratch;
>     /// no allocation, no clock except snap.t_engine. Deterministic: strategy evaluation
>     /// order does not change the result (§5).
>     fn compose(
>         &mut self,
>         intents:  &IntentBuf,            // all QuoteIntents this tick, tagged by source: StrategyId
>         targets:  &TargetInventories,    // each strategy's target_inventory per asset
>         inv:      &InventoryView,         // actual signed position per asset (read-only)
>         weights:  &Weights,               // per-StrategyId StrategyWeight (config; §6, §7)
>         budgets:  &Budgets,               // per-instrument capital / open-order / rate-limit share (§6)
>         snap:     &FeatureSnapshot<'_>,    // microprice anchor, tick/lot meta, funding/pred ctx
>         out:      &mut TargetBookSet,      // reused; one TargetBook per instrument, cleared each tick
>     );
> }
> ```

The four stages of `compose` — net inventory, merge quotes, size under budget, emit — are sketched in [FRAMEWORK.md](./FRAMEWORK.md) §4.1; the sections below are their authoritative policy.

## 2. Inventory composition (stage 1: net the desired exposures)

Distinct strategies' desired exposures combine into a single **net target inventory** per instrument, against which the composed quote-size split leans. This realizes the [ADR-0006](../DECISIONS.md#adr-0006) composition wiring: **CARRY biases the `target_inventory` MM mean-reverts toward; PREDICTION skews/sizes the composed quotes.** Neither runs its own orders ([strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §5, [strategy/PREDICTION.md](./PREDICTION.md) §3.1).

### 2.1 Net target inventory

A weighted blend of the strategies' reported `target_inventory`, summed and clamped:

```
# (sketch rule — exact weights TBD, §Open questions)
net_target_q[a] = clamp(
    Σ_s  w_s · enabled(s,a) · strategy[s].target_inventory(snap, a),     # signed weighted sum
    −carry_inv_cap[a], +carry_inv_cap[a] )                               # Allocator-side soft cap

  where w_s = weights[s].inv_weight
```

- **MM** reports `target_q` (default `0`, or an operator override — [strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §5.2). It is the anchor the blend mean-reverts toward when no other edge tilts.
- **CARRY** reports `q_carry* = −sign(F)·|F|·oracle_px / (γ_carry·σ²·H)` ([strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §2, §4) — a slow, funding-driven tilt. Its `inv_weight` is what mixes the carry tilt into the net target the MM ladder leans toward. This is **channel A** of CARRY↔MM composition: with a carry tilt of e.g. `−2 BTC`, `net_target_q` moves toward `−2 BTC` and MM's reservation-price skew accumulates the short passively as maker.
- **PREDICTION** reports a small signed directional tilt ([strategy/PREDICTION.md](./PREDICTION.md) §3.1, item 3). It contributes to `net_target_q` too, but its _dominant_ effect is the quote skew (§2.2), not the inventory lean.

The sum is **signed**, so opposing tilts net at the inventory level _before_ any quote is formed: a CARRY long tilt and a PREDICTION short tilt of equal weighted magnitude collapse to ~0 net target, and the MM quotes symmetrically. This is the "carry tilt aligned with a predicted move is reinforced; opposed, it is netted down" behavior [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §3 and [strategy/PREDICTION.md](./PREDICTION.md) §7 both describe.

### 2.2 Desired drift and the quote-skew contribution

The Allocator reconciles `net_target_q[a]` against actual inventory `inv.actual_q[a]` into a **desired drift** — the direction and magnitude the book should lean to move actual toward target:

```
desired_drift[a] = net_target_q[a] − inv.actual_q[a]      # signed: >0 ⇒ lean to buy, <0 ⇒ lean to sell
```

`desired_drift` biases the **bid/ask size split** of the merged ladder in stage 3 (§3): lean more size onto the side that closes the gap, less on the side that widens it. This is distinct from MM's own GLFT inventory skew, which already shades the _prices_ around the reservation price toward `actual_q` — the Allocator's drift lean operates on the _composed sizes_ toward the _net target_, layered on top of (not duplicating) MM's price skew. How aggressively to lean (instant vs. Almgren–Chriss-paced) is the open `target_inventory` reconciliation-cadence question carried over from [FRAMEWORK.md](./FRAMEWORK.md) §Open questions (§Open questions below).

The **PREDICTION quote-skew contribution** is the second, larger channel and is applied as a modifier to the composed levels rather than as inventory: PREDICTION's reservation-price nudge (`∝ s_t`, capped at `skew_cap`) shifts the anchor the merged ladder is centered on, and its asymmetric size/width tilt widens/shrinks the toxic side and tightens/grows the benign side ([strategy/PREDICTION.md](./PREDICTION.md) §3.1, items 1–2). CARRY's **channel B** — the funding term folded into the reservation price (`carry_adjust = (−sign(F)·|F|·oracle_px)·w_carry`, [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §5) — composes at the same anchor. So the merged ladder is centered on:

```
# (sketch — the composed quote-centering anchor for one instrument)
anchor = P^micro
       + carry_adjust                # CARRY channel B: holds carry-positive inventory longer
       + pred_skew(s_t, skew_cap)    # PREDICTION: shades away from the toxic side
```

with all three strategies quoting _around_ the same `P^micro` ([SIGNALS.md](../SIGNALS.md), [GLOSSARY.md](../GLOSSARY.md#microprice)) — which is exactly why composition is coherent and why the substrate computes the microprice once.

> **Boundary note (deferred to §Open questions, owned jointly with MM/PREDICTION).** Whether PREDICTION's skew is applied as a _modifier_ to MM's already-shaded ladder, or as independent intents that _net_ against it, is the same open contract flagged in [strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §Open-question-8 and [FRAMEWORK.md](./FRAMEWORK.md) §Open questions. The sketch above treats it as a modifier on the composed anchor (so the same OFI/lead-lag signal is not double-counted against MM's local defensive widening); the alternative is in §Open questions.

## 3. Quote composition and level merging (stage 2 → stage 3)

After the anchor and desired drift are set, the Allocator merges the raw `QuoteIntent`s into one ladder per `(asset, side)`.

### 3.1 Same-side merge

Intents are grouped by `(asset, side, price-bucket)`, where the bucket width is a **merge tolerance** `merge_tol` (in ticks; default small, exact value TBD — §Open questions):

- **Same side, same bucket** → aggregate size (dedupe). Two strategies wanting size at the same level become one level carrying the summed size, capped (§3.3). `reduce_only` is the OR-reduction across the merged intents only when _every_ contributor at that level is reduce-only, else the level is risk-increasing (the conservative choice; a single risk-increasing contributor makes the merged level risk-increasing, which RISK then evaluates).
- **Same side, nearby buckets** → either collapse to the **tightest price** (most aggressive maker price wins, sizes combined) or keep as distinct **depth-ladder** rungs, governed by the open-order budget (§3.3) and the ladder shape MM requested. Default: collapse within `merge_tol`, ladder beyond it. The choice between tightest-price-wins and depth-laddering is a documented policy knob, not a heuristic buried in code — its default and override surface are in §Open questions.

`maker_only` is invariant across MM/CARRY intents (always `true`, `Alo`); a PREDICTION taking intent (`maker_only = false`) is never merged with maker levels — it is a distinct entry handled in §4 and budgeted in §6.

### 3.2 Urgency

`Urgency` ([GLOSSARY.md](../GLOSSARY.md#urgency)) on each intent informs merge priority and the downstream OMS requote cadence: a high-urgency PREDICTION skew or a forced-unwind `reduce_only` level (elevated urgency, [strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §1.5) is prioritized when budget is scarce (§3.3) and tagged so the OMS requotes it eagerly. Urgency is a _hint_ the Allocator folds into priority; it never bypasses the budget caps or the risk gate.

### 3.3 Size under the shared budget (stage 3)

The aggregated per-side sizes are clamped to the per-instrument share of the **shared** budget ([ADR-0005](../DECISIONS.md#adr-0005)):

```
clamp aggregate per-side size to the per-instrument allocation of:
    shared capital / margin       # one capital pool across the universe
    leverage headroom             # informs max notional this instrument may rest
    open-order cap                # ≤ N resting levels per instrument (conserve the 1000+ cap)
    rate-limit weight             # bound requote churn (batchModify weight 1 + floor(n/40))
then apply the desired-drift lean (§2.2) to the bid/ask size split
```

The open-order cap is what bounds the number of ladder rungs the Allocator emits per instrument: it picks the rungs (tightest-price and highest-urgency first) that fit the per-instrument level budget, so three strategies' worth of desired levels collapse into one budgeted ladder. This is the conservation [ADR-0002](../DECISIONS.md#adr-0002)/[strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §5 ("why not a separate order book") is designed to capture: the OMS later diffs _one_ shared ladder, not three competing ones.

The Allocator's budget clamp is a _sizing-under-allocation_ step, **not** the risk clamp: it shares a fixed budget fairly across strategies and keeps the target realizable. The _hard_ position/notional/leverage caps, and the scale/veto on aggregate breach, are [RISK.md](../RISK.md) §3 acting on the composed book. The two are layered exactly like MM's soft `max_inventory` vs. the risk hard cap ([strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §2.3).

### 3.4 Emit (stage 4)

Emit one `TargetBook` per instrument: maker-only (`Alo`) levels, every price tick-valid (≤5 sig figs **and** ≤ `MAX_DECIMALS − szDecimals` decimals, `MAX_DECIMALS = 6` for perps) and every size lot-valid and ≥ $10 notional, enforced by the `navier-core` `Price`/`Qty`/`Notional` newtypes ([GLOSSARY.md](../GLOSSARY.md#price--qty--notional), [venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)). Floating-point blend math stays inside the Allocator; only valid newtypes cross into the target book. The Allocator rounds so its output is realizable; final-rounding authority is `navier-hyperliquid`, re-checked defensively in [RISK.md](../RISK.md) §2.3.

## 4. Conflict resolution and self-cross netting

This is the policy [FRAMEWORK.md](./FRAMEWORK.md) §4.2, [strategy/PREDICTION.md](./PREDICTION.md) §3.2/§7, and [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §3 defer to. The Allocator resolves **intent-level composition conflicts**; it does _not_ resolve target-vs-reality conflicts (that is [RISK.md](../RISK.md)).

### 4.1 Opposing intents net at compose time (the primary self-trade defense)

Opposing intents — one strategy wanting a bid, another an ask, at prices that would cross or lock against each other on the same address — are **netted at compose time** rather than both placed. This is the primary self-trade defense.

Rationale, and the venue mechanic it leans on: Hyperliquid's only STP mode is **"expire maker"** ([GLOSSARY.md](../GLOSSARY.md#stp-self-trade-prevention--expire-maker), [venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)) — when an order from an address would match that same address's resting order, the resting **maker** order is canceled (no fill, no fee, no public print) and the aggressor continues against liquidity behind it. So placing crossing orders against ourselves would, at best, silently cancel our own resting maker quote (surrendering queue position for nothing) and, at worst, churn the book. Netting at the intent level means we **never emit a self-crossing pair**: STP "expire maker" is the venue backstop, intent-netting is the clean prevention that keeps it from ever firing on our own book.

The collapse rule for an opposing set on one instrument:

```
# (sketch) sum signed desired size across all same-instrument intents within the crossing region
net = Σ  sign(side_i) · size_i      # bids +, asks −, over the price region where they would cross
if net == 0:                         # fully opposing → collapse to FLAT in that region (emit neither)
    emit no quote in the crossing region
else:                                # residual → emit the residual side only, sized |net|
    emit one level on sign(net), price = best non-crossing maker price on that side
```

A net-flat opposing set therefore collapses to **no order** in that region — the two strategies' desires cancel and the Allocator emits nothing rather than a wash pair. A residual collapses to a single one-sided level. Either way the emitted book is internally non-self-crossing by construction, before risk or the OMS sees it.

### 4.2 Genuine same-level conflict (priority/weighting policy)

When two strategies want _incompatible_ things at the same level that do not simply net (e.g. both want the same side at the same bucket but with conflicting `reduce_only` or conflicting size mandates under a binding cap), the Allocator resolves by an **explicit, deterministic priority/weighting policy** keyed by `StrategyId` and `Urgency`:

```
# (sketch — starts simple: static priority + weighted size; exact scheme TBD, §Open questions)
1. reduce_only dominates risk-increasing at the same level   (de-risking is never overridden)
2. higher weights[s].priority wins the level's price          (strict StrategyId priority rank)
3. size at the contested level = Σ over admitted strategies of  weights[s].inv_weight · size_s,
   then clamped to the level/budget cap (§3.3)
4. Urgency breaks ties at equal priority (higher urgency first)
```

The policy is config (the `StrategyWeight` table, §6) — it starts as static per-`StrategyId` priority and static weights, and is documented here as a first-class spec artifact so it can be made per-instrument or dynamic later without changing any strategy. Whether the policy is global or per-instrument, and the exact blend, are in §Open questions (consistent with [FRAMEWORK.md](./FRAMEWORK.md) §Open questions).

### 4.3 Reduce-only coordination

Reduce-only is coordinated, not just passed through:

- A `reduce_only` intent ([GLOSSARY.md](../GLOSSARY.md#reduce-only)) is preserved through merge and dominates any risk-increasing intent at the same level (§4.2 rule 1), so a strategy trying to shed inventory is never overridden by one trying to add at the same price.
- When `net_target_q` is _between_ zero and `actual_q` (the book wants to get flatter, not flip), levels on the reducing side are tagged `reduce_only` so the composed book de-risks and cannot accidentally overshoot through flat into the opposite position.
- A **quiescing** strategy (toggled off with inventory ≠ 0, [FRAMEWORK.md](./FRAMEWORK.md) §5) sets its `target_inventory → 0` and contributes only reduce-only intents; the Allocator folds those into the net target so toggling a strategy off sheds its inventory through the shared book rather than stranding it. CARRY's released tilt ([strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §8 EXIT) and PREDICTION's reduce-only-favoring taker clamp ([strategy/PREDICTION.md](./PREDICTION.md) §3.2) both compose here.

Reduce-only _correctness against the actual position_ (vetoing a reduce-only level that would in fact increase inventory given the real `q`) is enforced again, authoritatively, in [RISK.md](../RISK.md) §2.4 — the Allocator coordinates intent, risk guarantees the invariant against reconciled inventory.

## 5. Determinism and ordering

The composed result must not depend on the order strategies were evaluated in. Two layers guarantee this:

- **Order-independent fold.** The blend (§2), same-side merge (§3.1), and opposing-net (§4.1) are commutative/associative sums; the conflict policy (§4.2) is keyed by `StrategyId` priority and `Urgency`, not by evaluation order. Adding a strategy, or evaluating MM-then-CARRY vs. CARRY-then-MM, yields the identical target book.
- **Canonical ordering where a sum is not enough.** Where a deterministic sequence is unavoidable (e.g. greedy rung selection under a binding open-order budget, §3.3), the Allocator iterates intents in a **canonical order** — sort key `(asset, side, price, StrategyId, Urgency)` — so the tie-break is total and reproducible. This canonical sort is the only ordering that matters; the engine's per-strategy call order does not.

**No allocation in steady state.** The Allocator works in pre-sized scratch and reuses the `TargetBookSet` buffer each tick (cleared, not freed), like the `IntentBuf` it consumes ([FRAMEWORK.md](./FRAMEWORK.md) §1 rule 2). `smallvec`/arena transients only; no global allocator hits in the fold.

This determinism is what makes the composition tier of the parity harness meaningful ([FRAMEWORK.md](./FRAMEWORK.md) §7, [ADR-0003](../DECISIONS.md#adr-0003)): feed crafted multi-strategy intents → assert the exact net target book (netting, dedupe, conflict policy, budget clamps, tick/lot/min-notional). Drift is a build failure.

## 6. Capital and risk-budget allocation across strategies (shared budget)

Under [ADR-0005](../DECISIONS.md#adr-0005), capital, leverage, rate-limit weight, and the open-order cap are **shared across the whole universe** and allocated per instrument. The Allocator splits each instrument's per-instrument share across the three strategies.

**Static weights now.** The split is the `StrategyWeight` config table (§1 sketch): `inv_weight` (weight in the inventory blend, §2), `capital_share` (fraction of the instrument's capital/notional budget a strategy may claim, §3.3), `priority` (conflict tie-break, §4.2), and `taker_share` (fraction of the taker budget — nonzero only for PREDICTION; MM/CARRY are maker-only). Defaults start simple (e.g. MM-dominant capital share, CARRY a bounded tilt fraction, PREDICTION a tight skew + taker sliver) and are config, not code.

**Budget partitioning.**

- **Capital / notional / margin** — `capital_share` apportions the per-instrument notional budget; the aggregate is bounded across the universe by [RISK.md](../RISK.md) §3.2 (`gross_max`, `net_max`, `gross_max_alts`). A carry tilt on one alt competes with majors' MM inventory for the same margin ([strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §6); the Allocator allocates, the risk gate caps.
- **Open-order cap** — the per-instrument level budget (§3.3) is split so the merged ladder fits, conserving the 1000+ (capped 5000) shared cap ([GLOSSARY.md](../GLOSSARY.md#rate-limit-governor), [venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)). Because the output is **one** ladder, this is mostly conserved structurally, not by per-strategy carving.
- **Rate-limit weight** — netting/merging into one book minimizes requote churn (the OMS diffs one ladder; `batchModify` weight `1 + floor(n/40)`). The Allocator does not own the rate-limit governor ([control-plane](../GLOSSARY.md#rate-limit-governor)) but composes to conserve it; [RISK.md](../RISK.md) §8 may veto marginal churn near exhaustion.
- **Taker budget** — PREDICTION's `taker_share` bounds the taker notional the Allocator will admit into the book; the _hard_ taker budget and the expected-edge-over-cost gate are [RISK.md](../RISK.md) §4.4 ([strategy/PREDICTION.md](./PREDICTION.md) §3.2). The Allocator rations at compose time; risk enforces the hard cap.

**Hooks for dynamic allocation later.** The weight surface is deliberately a table so a future performance-based allocator (split by realized per-strategy edge, liquidity-proportional sizing, regime-conditioned weights) can replace the static values without touching strategies, the Allocator's fold structure, or the risk gate. The dynamic policy itself is explicitly deferred (§Open questions); what is settled is that allocation is **first-class, documented policy that starts as config weights**.

## 7. Hot-reload of weights and params

Weights and per-`(StrategyId, AssetId)` enablement are **config that changes without restart**, on the same hot-reload contract as strategy `Params` ([FRAMEWORK.md](./FRAMEWORK.md) §6):

- The `Weights`/`Budgets` tables live behind an `arc-swap`-style atomic pointer. The control plane validates a new set (range/sanity checks — weights ≥ 0, shares sum sanely, priority distinct enough to break ties), then publishes the swap as a control message onto the **ingress ring** like any other event.
- The engine applies the swap **at a tick boundary**, between `compose` calls — never mid-fold. Within a tick the Allocator sees one immutable weight set, preserving per-tick determinism (§5).
- The swap is **logged and recorded** (weight version + wall + engine timestamp) so a replay reproduces which weights were live at each tick — composition parity is meaningless otherwise ([ADR-0003](../DECISIONS.md#adr-0003), recording contract).
- Reload changes _weights, enablement, and budget shares only_ — never the composition algorithm's shape. Structural change is a config reload + clean re-instantiation through the lifecycle ([FRAMEWORK.md](./FRAMEWORK.md) §5).

Toggling a strategy off via its enablement flag flows into quiescing (§4.3): the disabled strategy's reduce-only intents still compose until it is flat.

## 8. Interaction contract (responsibilities, crisp)

| Concern                                                                                                                                                              | Owner                                                                                                                                                        | Not                                                                            |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| Net distinct exposures; merge/dedupe levels; net opposing intents; resolve same-level conflicts; size under the shared budget split; emit one target book/instrument | **Allocator** (this doc)                                                                                                                                     | —                                                                              |
| Compute fair value / features once                                                                                                                                   | `navier-signal` ([SIGNALS.md](../SIGNALS.md))                                                                                                                | Allocator (it reads `P^micro`, never recomputes)                               |
| Shape intents around fair value (ladder, carry tilt, prediction skew)                                                                                                | the strategies ([strategy/MARKET_MAKING.md](./MARKET_MAKING.md), [strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md), [strategy/PREDICTION.md](./PREDICTION.md)) | Allocator (it composes their output, does not re-derive it)                    |
| Clamp/scale/veto/halt on position, notional, leverage, drawdown, toxicity, connectivity                                                                              | **[RISK.md](../RISK.md)**                                                                                                                                    | Allocator (it proposes; it does **not** clamp risk)                            |
| Diff the approved target book against believed resting state → minimal `OrderPlan`                                                                                   | **[OMS.md](../OMS.md)**                                                                                                                                      | Allocator (it produces the desired book; it does **not** diff or place orders) |

The Allocator depends only on `navier-core` and `navier-signal` (it is in `navier-strategy`, which physically cannot reach the venue/OMS/risk — [GLOSSARY.md](../GLOSSARY.md#navier-strategy), [ADR-0002](../DECISIONS.md#adr-0002)).

## Open questions

Deliberately deferred; resolve before or during `navier-strategy` Allocator implementation. Consistent with the open items in [FRAMEWORK.md](./FRAMEWORK.md), [strategy/MARKET_MAKING.md](./MARKET_MAKING.md), and [RISK.md](../RISK.md) — this doc owns their composition-policy specifics.

- **Exact blend weights.** The `inv_weight` values mixing MM/CARRY/PREDICTION `target_inventory` into `net_target_q` (§2.1), and the `carry_inv_cap` soft cap, are unset — they trade carry/prediction influence against MM's spread-capture default. Static config to start; numbers calibrated in research and walk-forward sim ([RESEARCH.md], [SIM.md], [ADR-0003](../DECISIONS.md#adr-0003)).
- **PREDICTION skew: modifier vs. independent netting intents (§2.2 boundary note).** Whether PREDICTION's skew is applied as a _modifier_ to MM's already-shaded ladder (default sketch) or as independent intents that _net_ against it. Must avoid double-counting the same OFI/lead-lag signal against MM's local defensive widening. Owned jointly with [strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §Open-question-8 and [strategy/PREDICTION.md](./PREDICTION.md).
- **Merge tolerance `merge_tol` and tightest-price-vs-depth-ladder default (§3.1).** The bucket width that collapses nearby same-side intents, and whether to collapse-to-tightest or keep depth rungs, are unset (in ticks, per-instrument). Interacts with MM's `step`/`N` ladder params ([strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §5.2).
- **Priority ordering scope and scheme (§4.2).** Strict `StrategyId` priority vs. `Urgency`-weighted blend, and whether the policy is **global or per-instrument**, are deferred (mirrors [FRAMEWORK.md](./FRAMEWORK.md) §Open questions). Static priority + weighted size is the starting policy.
- **`target_inventory` reconciliation cadence (§2.2).** How aggressively to lean the bid/ask size split toward `desired_drift` — instant vs. Almgren–Chriss-paced — for _desired_ drift, distinct from the _forced_ unwind in [FRAMEWORK.md](./FRAMEWORK.md) §5 / [strategy/MARKET_MAKING.md](./MARKET_MAKING.md) §1.5. Resolve with MM and [RISK.md](../RISK.md).
- **Dynamic / performance-based allocation (§6).** The static `StrategyWeight` table has hooks for a future split by realized per-strategy edge / liquidity-proportional / regime-conditioned allocation; the dynamic policy, its inputs, and its update cadence are deferred. Per-instrument capital-split _rule_ across the universe is a shared [RISK.md](../RISK.md)/[MARKETS.md] decision ([FRAMEWORK.md](./FRAMEWORK.md) §Open questions).
- **Carry P&L attribution in the composed book.** Both MM and CARRY contribute to the inventory that collects funding; attributing the funding cashflow per strategy is a telemetry/accounting question for [RESEARCH.md] parity reporting ([strategy/FUNDING_CARRY.md](./FUNDING_CARRY.md) §Open questions).
- **"Risk forces out / carry wants in" netting near a funding boundary.** [RISK.md](../RISK.md) §7.4 force-sheds carry-negative inventory while CARRY wants carry-positive; the exact way the Allocator's `net_target_q` and the risk-side forced reduce-only compose (since risk runs _after_ compose) must be specified so the two do not fight across the gate boundary ([RISK.md](../RISK.md) §Open questions).
- **Multi-engine sharding by `AssetId`.** If the engine shards across pinned cores ([RUNTIME.md]), `InventoryView` and budget become cross-shard shared state. Open: one Allocator owning all instruments vs. per-shard Allocators with a reconciliation pass — affects shared-inventory netting across strategies on different shards ([FRAMEWORK.md](./FRAMEWORK.md) §Open questions).
- **Per-agent/sub-account budget partitioning.** If quoting spreads across multiple agent wallets/sub-accounts to multiply rate-limit/open-order budgets ([venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)), the Allocator's per-instrument open-order/rate-limit split must map `AssetId` → agent while aggregate exposure nets across them ([RISK.md](../RISK.md) §Open questions).
- **TODO-VERIFY (external facts) the policy leans on:**
  - **HL STP exclusivity (§4.1).** That "expire maker" is HL's _only_ STP mode, and the exact behavior (resting maker canceled, aggressor continues, no fee/print) must be confirmed against the live venue/SDK before relying on it as the self-trade backstop behind intent-netting ([venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md), [GLOSSARY.md](../GLOSSARY.md#stp-self-trade-prevention--expire-maker)).
  - **Open-order cap and `batchModify` weight (§3.3, §6).** The 1000 + 1/5M-USDC (capped 5000) open-order cap and `batchModify` IP weight `1 + floor(n/40)` drive the level-budget split; confirm against the live rate-limits page ([venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md), [RISK.md](../RISK.md) §Open questions).
  - **Min-notional / tick-lot rounding (§3.4).** The $10 min-notional and the ≤5-sig-fig / ≤`MAX_DECIMALS−szDecimals`-decimal rounding the emitted target book must satisfy are HL-specific; authoritative in `navier-hyperliquid`, confirm per instrument from live `meta` ([venue/HYPERLIQUID.md](../venue/HYPERLIQUID.md)).
