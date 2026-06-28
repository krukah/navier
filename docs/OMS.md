# Order Management System (OMS)

> Canon: see [ADR-0001](./DECISIONS.md#adr-0001) (hybrid runtime; planes, rings, `OrderPlan`), [ADR-0002](./DECISIONS.md#adr-0002) (intents → composed target book), [ADR-0005](./DECISIONS.md#adr-0005) (config-driven universe, tick/lot/$10-min-notional newtypes). Terminology is defined once in [./GLOSSARY.md](./GLOSSARY.md) and used verbatim. This is a **spec**, not implementation; every Rust block is a **SKETCH** — illustrative shape, not compiled, not binding at field level (per [ADR-0004](./DECISIONS.md#adr-0004)).
>
> `oms` is the authoritative source for **order lifecycle, the target-book→orders diff, throttling, and reconciliation**. Wire correctness (msgpack/EIP-712 signing, nonces, rate-limit weights, asset indices, price rounding) is **not** here — it lives once in `hyperliquid` ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md)). The OMS speaks `base`/`venue` vocabulary only; it never builds wire JSON, never signs, never touches a socket.

## 1. Position in the pipeline

The OMS is the **last engine stage** before the egress ring. It consumes the risk-approved net target book and emits the minimal set of venue primitives to make the venue's resting orders match that target.

```
strategies → Allocator (compose) → risk (gate) → OMS (diff) → egress ring → control plane (sign/send) → venue
   intents      one target book/      clamp/scale/veto    OrderPlan                  msgpack+EIP-712, post/exchange
                instrument                                    ▲
                                                        this document
```

Upstream (per [ADR-0002](./DECISIONS.md#adr-0002), [./strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md), [./strategy/ALLOCATOR.md](./strategy/ALLOCATOR.md)): strategies emit `QuoteIntent`s (desired exposure, **not** orders); the Allocator composes them into **one** net **target book** per instrument; `risk` clamps/scales/vetoes it ([./RISK.md](./RISK.md)). The OMS receives a single, already-arbitrated, already-bounded target book per instrument. **It does not resolve strategy conflicts** ([./strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md) §4.2) — by the time it runs, composition is done. Its job is _order-lifecycle correctness_, not strategy arbitration.

The OMS runs **on the engine hot path** — step 8 of the spin loop ([./RUNTIME.md](./RUNTIME.md) §3): `book → signal → strategy → allocator → risk → oms → plan`. Consequences, inherited from the canon:

- **Allocation-free and syscall-free in steady state.** Believed-resting state lives in pre-sized, core-local structures keyed by `AssetId`; diff scratch is reused, never grown. No `.await`, no lock, no heap hit, no clock except the injectable TSC `Clock`.
- **Deterministic.** Same `(approved target book, believed resting state, budget view, OMS config)` → same `OrderPlan`. This is the parity invariant ([ADR-0003](./DECISIONS.md#adr-0003)): the OMS diff runs identically in live, [./RESEARCH.md](./RESEARCH.md)/sim replay, and tests, because it reads the same `base` types and the same `Clock`.
- **It produces an `OrderPlan`, not wire actions.** An **`OrderPlan`** ([ADR-0001](./DECISIONS.md#adr-0001) term) is the minimal set of venue primitives — `place` / `cancel` / `cancelByCloid` / `batchModify` expressed in `base` vocabulary — that the OMS publishes on the **egress ring**. The control-plane **action sender** drains it, serializes (msgpack for L1 actions), EIP-712/phantom-agent signs with an agent wallet, assigns the nonce, and sends over the WS `post` channel (REST `/exchange` fallback). **Signing and sending are emphatically the control plane's job, not the engine's** ([./RUNTIME.md](./RUNTIME.md) §3 step 9, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §4–§5).

The split is the load-bearing point: the **diff/decision is hot-path** (in-loop, deterministic, allocation-free); the **authoritative reconcile is control-plane** and loops corrections back through the ingress ring as `MarketEvent`s (§6, §7). The engine learns the corrected OMS state exactly the way it learns everything else — by draining the ingress ring.

```rust
// SKETCH — oms top-level surface. Shapes only, not binding (ADR-0004).
pub trait Oms {
    /// Hot-path diff. Pure in (approved target, believed state, budget snapshot, config).
    /// Returns None when the target is already satisfied within tolerance (the steady-state
    /// no-churn case — the common path). Allocation-free; writes into reused scratch.
    fn diff(&mut self, approved: &TargetBook, budget: &BudgetView, now: EngineTime) -> Option<OrderPlan>;

    /// Apply a looped-back own-order/own-fill MarketEvent to believed state (§2, §4).
    fn on_order_update(&mut self, ev: &OrderUpdate);
    fn on_fill(&mut self, ev: &Fill);

    /// Replace believed state from an authoritative venue snapshot (control-plane reconcile, §6).
    fn adopt_snapshot(&mut self, open: &[RestingOrder], fills: &[Fill]);
}
```

## 2. Order state machine

The OMS tracks one **believed** `OrderState` per local order, keyed by `Cloid` (§3). States and the transitions that drive them:

| State                     | Meaning                                                              | Entered by                                                                           | Left by                                                                                                                                                                            |
| ------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Intended`                | in the target book; no wire action emitted yet                       | diff decides a new level is wanted                                                   | emitting a `place`/`batchModify` → `PendingNew`                                                                                                                                    |
| `PendingNew`              | `place` emitted to egress; awaiting venue ack                        | `OrderPlan` published                                                                | `orderUpdates status=open` → `Resting`; `rejected` → `Rejected`; immediate fill → `Filled`/`PartiallyFilled`                                                                       |
| `Resting` (a.k.a. `Open`) | confirmed live on the venue book                                     | `orderUpdates status=open`                                                           | a `batchModify`/`modify` → `PendingModify`; a `cancel`/`cancelByCloid` → `PendingCancel`; a `userFills` event → `PartiallyFilled`/`Filled`; venue/STP/non-user cancel → `Canceled` |
| `PendingModify`           | `batchModify`/`modify` emitted (atomic cancel+replace); awaiting ack | diff decides an in-place requote                                                     | `orderUpdates` confirms new resting → `Resting`; reject → `Rejected` (old order's fate per §3.3)                                                                                   |
| `PendingCancel`           | `cancel`/`cancelByCloid` emitted; awaiting ack                       | diff decides the level is no longer wanted, or risk/kill                             | `orderUpdates status=canceled` → `Canceled`; a race fill before cancel → `Filled`/`PartiallyFilled`                                                                                |
| `PartiallyFilled`         | some size filled; remainder still resting                            | `userFills` for part of size                                                         | further `userFills` → `Filled`; cancel of remainder → `Canceled`                                                                                                                   |
| `Filled`                  | fully filled; terminal                                               | `userFills` summing to `origSz`                                                      | —                                                                                                                                                                                  |
| `Canceled`                | removed from book without (full) fill; terminal                      | `orderUpdates status=canceled`/`marginCanceled`, STP `expire maker`, non-user cancel | —                                                                                                                                                                                  |
| `Rejected`                | venue refused the action; terminal                                   | `orderUpdates status=rejected` (e.g. Alo would cross, <$10, ≥1000-open-order cap)    | —                                                                                                                                                                                  |
| `Expired`                 | venue expired the order; terminal                                    | `orderUpdates status` expiry, or STP-expired maker (§8)                              | —                                                                                                                                                                                  |

**What drives transitions.** The OMS does **not** infer transitions from "I sent an action, so it must have happened." The venue is the source of truth (§6). Believed state is advanced by:

- **`orderUpdates`** (HL user channel, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §3.1): `{open, filled, canceled, rejected, triggered, marginCanceled, …}` keyed by `cloid`/`oid`. **TODO-VERIFY** the full `status` enumeration; treat unknown statuses **defensively** — log + reconcile, never panic in-loop ([./CONVENTIONS.md](./CONVENTIONS.md) error rules).
- **`userFills`** (HL user channel): each fill mutates `PartiallyFilled`/`Filled` and updates the shared `InventoryView`.
- **`userEvents`** (channel name `user`): tagged union `{fills}|{funding}|{liquidation}|{nonUserCancel}` — `nonUserCancel` (venue/liquidation/ADL cancel of _our_ order) drives `Resting → Canceled` without us asking.

All three arrive **looped back over the ingress ring** as `MarketEvent`s ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §1, [./RUNTIME.md](./RUNTIME.md) §3 step 1/4). The engine applies them at the top of the spin loop (`on_order_update`/`on_fill`) **before** that tick's diff, so the diff always reasons over the freshest confirmed state. This is the only way the OMS stays consistent with the venue while the engine does zero I/O.

The pending states (`PendingNew`/`PendingModify`/`PendingCancel`) are **in-flight markers**: an order in a pending state is _not re-acted-upon_ by the diff (§4) until its ack or a timeout resolves it, so we never emit a second `place`/`cancel` for an action already on the wire. A pending state that does not resolve within `ack_timeout` is a reconciliation trigger (§6).

```rust
// SKETCH — oms believed-order record. Shapes only.
pub enum OrderState { Intended, PendingNew, Resting, PendingModify, PendingCancel,
                      PartiallyFilled, Filled, Canceled, Rejected, Expired }

pub struct BelievedOrder {
    pub cloid: Cloid,            // local identity, assigned at place (§3)
    pub oid: Option<Oid>,        // venue id, learned from orderUpdates (may lag the cloid)
    pub asset: AssetId,
    pub side: Side,
    pub px: Pxx, pub sz: Qty,  // tick/lot-valid newtypes; remaining size for partials
    pub orig_sz: Qty,
    pub state: OrderState,
    pub since: EngineTime,       // for ack_timeout / staleness (injectable Clock)
}
```

## 3. `cloid` for idempotency & reconciliation

`Cloid` = **client order id**, a 128-bit hex value navier assigns to **every** order it places ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §6, [./GLOSSARY.md](./GLOSSARY.md)). `Oid` = the **venue** order id, assigned by HL and learned asynchronously from `orderUpdates`. The OMS keys believed state by **`Cloid`** as the primary identity and treats `Oid` as a late-bound secondary key.

Why `cloid` is the backbone of the OMS:

- **Idempotent re-sends.** If an ack is lost (WS hiccup, post-channel timeout) we cannot tell whether the venue saw the order. Because the `cloid` is _ours and chosen before sending_, a reconcile query (`openOrders`/`orderUpdates`) tells us unambiguously whether that exact `cloid` is live — so we never place a phantom duplicate. A resend of the _same_ `cloid` is safe-by-construction: the venue rejects a duplicate `cloid` rather than creating a second order. (**TODO-VERIFY** HL duplicate-`cloid` rejection semantics against the live SDK.)
- **Ack/fill matching without the oid race.** `orderUpdates` may surface before we've recorded the `oid`, or out of order. Keying on `cloid` (which is present on `WsBasicOrder.cloid`, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §3.1) lets us match an ack/fill to the originating local intent immediately, then backfill the `oid` when it arrives — no "unknown oid" race.
- **Cancel-by-client-id.** `cancelByCloid` ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §5) cancels by _our_ id, which is the **preferred cancel primitive on reconcile**: we can cancel an order we believe exists even if we never recorded its `oid`.
- **Survival across reconnects.** After a disconnect, the `oid`-space is whatever the venue says, but our `cloid`s are stable. Reconciliation (§6) matches the venue's `openOrders` `cloid`s against believed state to re-establish identity across the gap. An order placed before the disconnect is still _our_ order after it, because we named it.

`cloid` allocation is deterministic and engine-local (no syscall, no RNG entropy call in-loop): a monotonic per-`AssetId` counter folded into the 128-bit space is sufficient and replay-reproducible. **Open question:** exact `cloid` derivation (counter vs hashed `(asset, side, generation)`) and whether it must be globally unique across agent wallets in a multi-agent topology (§5, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §4.3).

## 4. The diff algorithm (core)

**Input:** the risk-approved net **target book** for an instrument (a set of desired maker-only `Alo` levels, each a tick/lot-valid `Pxx`/`Qty` ≥ $10 notional) plus the OMS's **believed resting state** (`Resting`/`PartiallyFilled`/pending orders for that instrument). **Output:** the **minimal** `OrderPlan` — the smallest set of cancel/modify/new actions — that moves believed state to the target, coalesced into the fewest batched venue actions.

### 4.1 The match-and-classify pass

Per instrument, per side, the target levels and the believed resting orders are matched (price-bucket nearest-neighbour, deterministic ordering by price then `cloid`):

```
diff(target_book, believed) -> OrderPlan
  for each instrument, each side:
    pair target levels ↔ believed resting orders (greedy by price proximity)
    classify each pair / unpaired:

      (A) believed order with NO matching target level        → CANCEL (cancelByCloid)
      (B) target level with NO matching believed order         → NEW (place)
      (C) matched, but |Δpx| or |Δsz| OUTSIDE tolerance band   → MODIFY (batchModify: atomic cancel+replace)
      (D) matched, within tolerance band                       → NO-OP  (leave the resting order alone)
```

Case **(D)** is the steady-state common path and the whole point of the **no-churn tolerance band**: a resting order whose price _and_ size are within `(pxx_tol, sz_tol)` of the target level is **left untouched**. We do **not** cancel/replace it. This:

- **conserves queue position** — a requote loses time priority; an untouched order keeps it (and HL has no public queue feed, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §2.1, so we cannot even see what we'd be giving up);
- **conserves the open-order and rate-limit budget** — the cheapest action is the one not sent;
- **absorbs upstream micro-jitter** — MM recomputes a ladder every tick ([./strategy/MARKET_MAKING.md](./strategy/MARKET_MAKING.md) §requote) but quantizes its output; the OMS tolerance band is the second, authoritative hysteresis that turns "materially different ladder" into "actually worth a wire action." The two bands compose: MM's `requote_eps` is the strategy's hint; the OMS band is the budget-aware floor.

`pxx_tol`/`sz_tol` are per-instrument config (lot-/tick-scaled), **deferred** (Open questions). They are _not_ zero: zero tolerance churns the book on every microprice tick and burns the budget for nothing.

### 4.2 `batchModify` preference and coalescing

`batchModify` is the **primary requote primitive** ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §5, [./GLOSSARY.md](./GLOSSARY.md)): it atomically cancel+replaces many resting orders in one signed action, so a full ladder requote across many levels (and many instruments) folds into a handful of large batched actions rather than one action per level. The diff therefore:

- prefers **(C) MODIFY via `batchModify`** over a cancel-then-place pair for a level that already has a resting order — one action, atomic, preserves the `cloid`, and is cheaper than two;
- **coalesces** within an engine tick: all MODIFYs across instruments fold into as few `batchModify` arrays as the action shape allows; all CANCELs fold into batched `cancel`/`cancelByCloid`; all NEWs fold into batched `order` arrays;
- emits **place** only for genuinely new levels (B), and **cancel** only for genuinely-gone levels (A);
- all emitted `Pxx`/`Qty` are already tick/lot/$10-min-notional-valid `base` newtypes ([ADR-0005](./DECISIONS.md#adr-0005)) — the diff cannot construct an invalid level that reaches the wire; rounding/sig-fig/min-notional are type-level invariants, not runtime checks ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §12.3, [./strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md) §1 rule 3).

### 4.3 The cost model (why coalescing matters)

HL exchange-action weight is **per IP**, charged per action:

```
action_weight = 1 + floor(n / 40)        # n = element count of ONE action's array
                                          # (orders[] for `order`, modifies[] for batchModify, cancels[] for cancel)
tick_cost     = Σ_i ( 1 + floor(n_i / 40) )   over the K separate batched actions emitted this tick
```

So a 79-element `batchModify` costs weight `2`; two separate 40-element actions cost `1 + 1 = 2` as well, but **K separate small actions cost at least K** (the `1 +` floor per action dominates at small `n`). The diff therefore minimizes **K** (number of distinct batched actions) first, and only secondarily worries about `n` (which is nearly free up to 40). **The per-IP weight budget (1200/min) is the binding constraint from a single box** ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §7.1, §7.3): multi-agent/sub-account fan-out multiplies the _per-address_ request budget and open-order cap but **not** the per-IP weight ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §4.3). Coalescing into few large `batchModify`s is exactly the lever that keeps a full-universe requote at a handful of weight rather than one-per-order.

```rust
// SKETCH — base / venue OrderPlan vocabulary. Shapes only (ADR-0004).
pub struct OrderPlan {
    pub places:  SmallVec<[PlaceAction; N]>,   // batched into `order` arrays downstream
    pub modifies: SmallVec<[ModifyAction; N]>, // batched into `batchModify` (primary requote)
    pub cancels: SmallVec<[CancelAction; N]>,  // batched into cancel / cancelByCloid
    pub priority: PlanPriority,                // Normal | Cancel(kill/risk) — bumps the send queue (§5, §7)
}
pub struct PlaceAction  { pub cloid: Cloid, pub asset: AssetId, pub side: Side, pub px: Pxx, pub sz: Qty, pub reduce_only: bool, pub tif: Tif /* Alo */ }
pub struct ModifyAction { pub cloid: Cloid, pub px: Pxx, pub sz: Qty }   // atomic cancel+replace, keeps cloid
pub struct CancelAction { pub cloid: Cloid }                              // cancelByCloid preferred

// THE diff signature (illustrative):
// fn diff(&mut self, approved: &TargetBook, budget: &BudgetView, now: EngineTime) -> Option<OrderPlan>
//   None  ⇒ target already satisfied within (pxx_tol, sz_tol) for every instrument — the no-churn steady state.
```

## 5. Throttling / rate-budget integration

The OMS stays inside the rate-limit governor's budget by reading a **budget view** (a `CachePadded` snapshot the control-plane governor publishes; the OMS _reads_ it, the governor _owns_ it — [./RUNTIME.md](./RUNTIME.md), [./RISK.md](./RISK.md) §8). The budget view exposes per-IP weight headroom (1200/min), per-address request headroom, the open-order count vs the cap (1000 + 1/5M USDC, ≤5000), and the inflight-`post` count. The diff consults it before finalizing an `OrderPlan`:

- **Batch to fit the weight floor.** Coalesce so `tick_cost` (§4.3) lands within headroom; prefer one big `batchModify` over many small actions whenever the floor (`1 +` per action) would dominate.
- **Backpressure: drop low-priority requotes first.** When weight or request headroom is tight, the diff sheds work by **priority**, not arbitrarily:
  1. **never** drop a CANCEL or a reduce-only/inventory-shedding action (getting flatter must always be possible; cancels have the elevated HL cap `min(limit+100000, limit*2)`, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §7.2);
  2. drop **marginal requotes** (case-C MODIFYs whose `Δ` is barely outside the tolerance band) — a quote not worth its rate-limit cost is not requoted this tick; the stale-but-resting order keeps its queue position and the band re-evaluates next tick;
  3. drop the **deepest / least-urgent NEW levels** (back-of-ladder placements) before front-of-ladder ones, honouring the `Urgency` the Allocator propagated ([./strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md), [./GLOSSARY.md](./GLOSSARY.md) Urgency).
     This dovetails with the egress backpressure policy ([./RUNTIME.md](./RUNTIME.md) §7): because an `OrderPlan` is a _diff toward a desired target book_, a newer plan **supersedes** an older unsent one for the same instrument, so the send queue holds at most one in-flight plan per instrument and the engine never piles up actions it cannot send. A fuller egress raises the `QuotePressure` flag → MM/risk widen/slow quoting rather than churn.
- **Open-order cap.** At/near the cap, the diff emits **no new risk-increasing levels** for that instrument (the venue would reject them anyway, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §7.2) — only cancels and reduce-only survive. This mirrors the risk gate's policy ([./RISK.md](./RISK.md) §8) and is enforced in both places (defense-in-depth).
- **The 100-outstanding-nonce window.** HL tracks only the **100 most-recent** nonces per signer, and there are **max 100 inflight `post`** messages ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §3.3, §4.4). A diff that would emit more in-flight actions than the window/inflight budget allows is **split or shed** the same way: cancels first, then by urgency. The diff respects the window by bounding the count of distinct in-flight actions per tick; sustained pressure is a signal to fan out across agent wallets (widening the effective window, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §4.3) — a deployment/topology lever, not a hot-path decision. **Nonce assignment itself happens only at the control-plane edge** ([./RUNTIME.md](./RUNTIME.md) §5); the OMS reasons about _counts_, never about nonce values.

The unifying rule: the OMS never blocks and never silently drops a correctness-bearing action. It **coalesces, supersedes, and sheds by priority**, and surfaces sustained pressure as backpressure that makes the strategies quote less — bounded queues, explicit overflow policy ([./RUNTIME.md](./RUNTIME.md) §7).

## 6. Reconciliation — the venue is the source of truth

Believed state is a cache; the **venue is authoritative**. The diff is fast but optimistic; reconciliation is the slow, authoritative correction. Per [ADR-0001](./DECISIONS.md#adr-0001)/[./RUNTIME.md](./RUNTIME.md), reconciliation is **control-plane** work and its corrections **loop back through the ingress ring** as `MarketEvent`s, so the engine adopts them through the normal `on_order_update`/`on_fill`/`adopt_snapshot` path.

**Continuous reconcile (cheap, always on).** Every `orderUpdates`/`userFills`/`userEvents` message advances believed state (§2). This is the primary, low-latency reconciliation: the venue tells us what actually happened to each `cloid`, and we believe it over any optimistic assumption from sending an action.

**Periodic reconcile (authoritative, against a snapshot).** On a cadence (interval **deferred**, Open questions) and on every (re)connect, the control plane re-queries authoritative state via `info` ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §9): `openOrders`/`frontendOpenOrders` (resting orders), `userFills` (recent fills), `clearinghouseState` (positions/margin, for the `InventoryView`). It reconciles believed-resting (keyed by `Cloid`/`Oid`) against the venue snapshot:

| Divergence                                                        | Cause                                                 | Action                                                                                                                             |
| ----------------------------------------------------------------- | ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| **Orphan at venue** (resting `cloid` the OMS doesn't know)        | missed our own place ack; restart with no local state | **adopt or cancel** per restart policy (§6.1) — default: `cancelByCloid` if it isn't a recognizable navier `cloid`, adopt if it is |
| **Phantom locally** (believed `Resting`, absent at venue)         | missed a fill/cancel ack; dropped `orderUpdates`      | treat as **filled-or-cancelled**: correct the `InventoryView` from `userFills`, mark the believed order terminal                   |
| **Size mismatch** (believed vs venue remaining size)              | missed/duplicated partial-fill message                | adopt the venue's remaining size; correct inventory                                                                                |
| **Stuck pending** (`PendingNew/Modify/Cancel` past `ack_timeout`) | lost ack                                              | re-query; resolve to the venue's truth (resting/terminal); resend idempotently by `cloid` if still wanted (§3)                     |

**Missed / dropped / duplicated messages.** `userFills`/`orderUpdates` are correctness-bearing and therefore **non-coalescible** on the ingress ring — a true overflow is a hard fault that trips the connectivity/kill state, never a silent drop ([./RUNTIME.md](./RUNTIME.md) §7). Duplicates are made idempotent by keying on `(cloid, oid, fill-id)`: applying the same fill twice is a no-op. The periodic snapshot is the backstop that catches anything the stream missed.

> **Implemented (live `trade`, 2026-06).** Continuous reconcile is **partially** live: `on_fill` (from `userFills`, ingress ring) shrinks/drops the believed order; `on_reject` (venue post-response → a dedicated **feedback ring**) drops an order the venue refused so the diff re-places its rung. The book is cleared authoritatively at lifecycle edges — `openOrders` → cancel on **startup** and **graceful shutdown** ([./RUNTIME.md](./RUNTIME.md) §8). Cloids are seeded per session from the wall clock so they cannot collide with a prior run's orders.
>
> **Still deferred — the periodic / on-reconnect snapshot reconcile** (re-seed the `InventoryView` from `clearinghouseState`, adopt/cancel from `openOrders`). The gap bites on **reconnect**: `userFills` re-sends a since-disconnect snapshot, but navier currently **skips every `isSnapshot` batch** (otherwise the _initial_ connect would double-count all pre-session history), so fills landing mid-disconnect are missed until this reconcile lands — observed live as believed-vs-venue inventory drift + `Cannot modify canceled or filled order` churn (self-healed by `on_reject`, but wasteful). This is the top robustness follow-up.

### 6.1 Cold-start / restart recovery

On process start (cold) or restart (warm), the OMS has empty or stale believed state but the venue may have resting orders we placed in a previous session (named by stable `cloid`s, §3). Recovery, before any quoting resumes ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §9 step 4 — "until resync completes, do not quote"):

1. Query `openOrders` + `userFills` + `clearinghouseState`.
2. **Classify each venue-resting order** by `cloid`: a recognizable navier `cloid` → **adopt** into believed state (re-establish identity, resume managing it); an unrecognizable `cloid` (or one not in our universe) → **cancel** as an orphan.
3. Rebuild the `InventoryView` from `clearinghouseState` + recent `userFills`.
4. Only then lift the resync gate and allow the diff to run.

The **adopt-vs-cancel-orphan policy is deferred** (Open questions): the conservative default is _cancel everything and re-quote from a clean slate_ (simplest, safe, loses queue position); the aggressive option is _adopt all recognizable navier orders_ (preserves queue position, requires trusting the `cloid` scheme and the persisted/derivable mapping of `cloid → intended level`). The dead-man's switch (§7) makes the conservative default safe even if recovery is slow — orphans auto-cancel at the venue regardless.

## 7. Connectivity loss & the dead-man's switch

The OMS cannot act while disconnected (no socket — that's the control plane), but it owns the _believed-state correctness_ across the gap and the _resync gate_ on the way back.

- **`scheduleCancel` ownership.** The venue-side dead-man's switch ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §10, [./RISK.md](./RISK.md) §7.1) is **armed and refreshed by the control-plane liveness task**, not the OMS and not the engine — it pushes the scheduled cancel time forward continuously (a few seconds out, respecting the ≥5s-between-ops floor and ≤10 fires/UTC-day cap). If our process dies, stalls, or loses connectivity past the schedule, **all open orders auto-cancel at the venue within seconds**. This is navier's worst-case exposure bound and the reason the conservative restart policy (§6.1) is safe. The _policy_ (how far ahead, when to collapse to "cancel now") is risk's ([./RISK.md](./RISK.md) §7.1); the OMS merely relies on it as the floor under everything below.
- **Cancel-on-disconnect behavior.** On disconnect the engine widens/halts via `risk` connectivity state ([./RISK.md](./RISK.md) §7.2, [./RUNTIME.md](./RUNTIME.md) §8); the OMS stops being fed fresh targets and its believed state goes stale (we may be filled on resting orders and not know it — losing the _user channels_ is as dangerous as losing market data, [./RISK.md](./RISK.md) §7.2). Worst-case exposure is bounded by the already-armed `scheduleCancel`, independent of process health.
- **On resync.** The OMS does **not** resume managing orders until the reconnect/resync supervisor ([./RUNTIME.md](./RUNTIME.md) §8, [./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §9) has re-subscribed, re-seeded from `isSnapshot` acks, re-queried `info`, and reconciliation (§6) confirms believed = venue within tolerance. Until then the diff is gated off (no new quotes); only `risk`'s cancels/reduce-only flow. Reconciliation corrections arrive as ingress `MarketEvent`s and the engine adopts them the normal way.
- **Emergency / kill.** On `Killing` ([./RISK.md](./RISK.md) §6, [./RUNTIME.md](./RUNTIME.md) §8) the OMS emits a **blanket cancel** `OrderPlan` (batched `cancel`/`cancelByCloid`) for all believed resting orders, marked `PlanPriority::Cancel` so it **jumps the egress send queue** ahead of any quoting traffic, and relies on the already-armed `scheduleCancel` as the backstop if the process dies mid-shutdown. Cancels are unlikely to be throttled even with quoting budget exhausted (elevated cancel cap, §5). The blanket-cancel plan bypasses the per-instrument coalescing/supersede rule (§5) — it must not be superseded by a later quoting plan.

## 8. Self-trade avoidance — the OMS is the last check

Opposing intents are **netted at compose time** in the Allocator ([./strategy/FRAMEWORK.md](./strategy/FRAMEWORK.md) §4.1, [./strategy/ALLOCATOR.md](./strategy/ALLOCATOR.md), [ADR-0002](./DECISIONS.md#adr-0002)): the Allocator nets opposing `QuoteIntent`s into one net target book per instrument, so a single instrument's target book is **never self-crossing** — there is no bid above an ask in the same book. The OMS, diffing a single already-netted target book, therefore should **never present self-crossing orders** to the venue.

The OMS is the **last check**, not the primary mechanism: as a defense-in-depth assertion it verifies the approved target book for an instrument has no crossing levels before diffing (a crossing target is an upstream bug — log + drop the offending side, never panic in-loop, [./CONVENTIONS.md](./CONVENTIONS.md)). HL's STP is **`expire maker`**: when an order from our address would match our own resting order, the resting (maker) order is canceled instead of filling — no fee, no public print ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §11, [./GLOSSARY.md](./GLOSSARY.md)). So even a residual self-cross is _clean_ at the venue (the maker is expired, surfacing to us as an `orderUpdates`/`Expired` transition, §2), but we still avoid it by netting upstream — relying on STP to paper over a self-cross would silently surrender queue position. **TODO-VERIFY**: that `expire maker` is the **only** STP mode and its exclusivity/semantics against the live venue. **Caveat (multi-agent):** STP is **per address** ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §11) — orders on _different_ agent wallets / sub-accounts **can** self-cross and print, so a multi-agent topology (§5) requires the Allocator to keep one address's book per instrument; the OMS's per-instrument single-target-book invariant assumes that mapping holds.

## Open questions

Deferred decisions and unverified external facts (each **TODO-VERIFY** names what to confirm before the dependent code is written, per [ADR-0004](./DECISIONS.md#adr-0004)).

- **No-churn tolerance band values** — `pxx_tol`/`sz_tol` per instrument (§4.1) are deferred to calibration: too tight churns the book and burns IP weight; too loose leaves stale, adversely-selected quotes resting. Tied to MM's `requote_eps` ([./strategy/MARKET_MAKING.md](./strategy/MARKET_MAKING.md)) and the rate-limit cost model (§4.3). Calibrate in research/sim ([./RESEARCH.md](./RESEARCH.md)).
- **Requote cadence** — how often the diff is _allowed_ to emit a requote for a level, independent of the tolerance band (a minimum inter-requote interval per `cloid` to bound churn under a noisy microprice). Interacts with `Urgency` and egress backpressure (§5). Deferred.
- **Reconcile interval** — the cadence of the periodic authoritative snapshot reconcile (§6) trades staleness risk against `info`-query IP weight ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §7.1, [./RISK.md](./RISK.md) Open questions). Open: fixed interval vs event-triggered (on pending-ack timeout / divergence), and whether to lean on `webData2`/`webData3` push instead of polling (**TODO-VERIFY** webData schema). Deferred.
- **Restart adoption policy** — adopt recognizable navier orders vs cancel-all-and-requote on cold/warm start (§6.1). Default conservative (cancel-all), made safe by the dead-man's switch; aggressive adoption (preserve queue position) requires a trusted/persisted `cloid → intended level` mapping. Deferred.
- **`cloid` derivation** — exact scheme (monotonic per-`AssetId` counter vs hashed `(asset, side, generation)`), replay-reproducibility, and global uniqueness across agent wallets in a multi-agent topology (§3, §5). Deferred.
- **`ack_timeout`** — how long an order may sit in a pending state before it triggers a reconcile re-query (§2, §6). Deferred; box-/RTT-dependent.
- **TODO-VERIFY** — full enumerated `orderUpdates` `status` value set ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §3.1); the state machine (§2) treats unknown statuses defensively.
- **TODO-VERIFY** — HL **duplicate-`cloid` rejection** semantics (the basis for idempotent re-send, §3) against the live Python SDK.
- **TODO-VERIFY** — STP **`expire maker` exclusivity** and exact semantics (§8), and how an STP-expired maker surfaces on `orderUpdates` (`canceled` vs a distinct status).
- **TODO-VERIFY** — `batchModify` atomicity guarantees on partial reject (does the whole batch fail, or per-element?), which determines the `PendingModify → Resting/Rejected` fan-out (§2, §4.2).
- **TODO-VERIFY** — whether the `f` "fast" flag on `cancel`/`cancelByCloid` is currently a no-op beyond rejecting trigger orders ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §7.3); affects nothing structurally but the cancel-action shape.
- **DEFERRED** — **egress coalescing bypass**: the emergency-cancel plan must jump the send queue and not be superseded (§7); confirm the exact bypass mechanism with [./RUNTIME.md](./RUNTIME.md) §7 (Open questions there name this).
- **DEFERRED** — **multi-agent / sub-account topology** (§5, §8): how `AssetId → agent/sub-account` maps, how the OMS partitions believed state per address while the Allocator keeps one book per instrument per address. A deployment decision ([./venue/HYPERLIQUID.md](./venue/HYPERLIQUID.md) §4.3 Open questions).

```

```
