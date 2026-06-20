# Domain Glossary

Single alphabetized reference for every term used across the navier docs. Definitions are the canonical ones; where a doc disagrees with this file, this file wins. Two sections:

- **[A. Trading, microstructure, and perp mechanics](#a-trading-microstructure-and-perp-mechanics)** — the venue and market vocabulary.
- **[B. navier internals](#b-navier-internals)** — crate names, runtime model, and system concepts.

Framing reminder (applies throughout): Hyperliquid is reached over WebSocket/REST across the public internet / AWS, so round-trip time to the matching engine dominates the wire. navier's edge is **determinism, low jitter, reliability, and headroom** — never be the bottleneck inside our own box, never stall through a volatility spike, reconnect flawlessly, keep tail latency tight. It is _not_ kernel-bypass nanosecond tick-to-trade.

Sibling docs: [README](../README.md) · [ROADMAP](./ROADMAP.md) · [RUNTIME](./RUNTIME.md) · [HYPERLIQUID](./venue/HYPERLIQUID.md) · [FRAMEWORK](./strategy/FRAMEWORK.md) · [SIGNALS](./SIGNALS.md) · [MARKET_MAKING](./strategy/MARKET_MAKING.md) · [CARRY](./strategy/FUNDING_CARRY.md) · [PREDICTION](./strategy/PREDICTION.md) · [RISK](./RISK.md) · [OMS](./OMS.md) · [RESEARCH](./RESEARCH.md) · [RECORDING](./RESEARCH.md) · [SIMULATION](./RESEARCH.md) · [TESTING](./CONVENTIONS.md)

---

## A. Trading, microstructure, and perp mechanics

### Adverse selection

The Glosten–Milgrom loss a maker incurs trading against better-informed flow: resting quotes get picked off precisely when the fair value is about to move against them (e.g. a latency arbitrageur lifts our stale ask as the leading venue jumps). The bid–ask spread exists to recover this expected loss from uninformed counterparties; the spread _is_ the adverse-selection cost. The channel [PREDICTION](./strategy/PREDICTION.md) defends against and the reason quotes must widen or requote faster. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Alo (Add-Liquidity-Only) / maker-only / post-only

Hyperliquid's post-only limit time-in-force: an order that would cross the book on arrival is rejected rather than executed, guaranteeing it rests and pays maker, never taker. navier quotes **Alo** exclusively so it never crosses and never pays the taker fee, relying on [STP "expire maker"](#stp-self-trade-prevention--expire-maker) to avoid self-fills. Contrast [IOC](#ioc-immediate-or-cancel) and [GTC](#gtc-good-till-cancel).

### Almgren–Chriss schedule

The mean-variance-optimal trajectory for _actively_ unwinding unwanted inventory, used by the MM when inventory skew alone is too slow. Optimal shares-remaining follows a hyperbolic-sine decay:

$$
x_j = X \cdot \frac{\sinh\!\big(\kappa(T - t_j)\big)}{\sinh(\kappa T)}, \qquad \kappa^2 \approx \frac{\lambda \sigma^2}{\eta}
$$

where $X$ = initial position, $\eta$ = temporary impact coefficient, $\lambda$ = risk aversion, $\sigma$ = volatility. $\lambda = 0$ collapses to a straight line (TWAP); large $\lambda$ front-loads the unwind. Half-life $t_{1/2} \approx 1/\kappa = \sqrt{\eta / (\lambda\sigma^2)}$ sets the intrinsic unwind timescale independent of the deadline $T$. Distinct from inventory _skewing_, which mean-reverts passively. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Avellaneda–Stoikov (AS)

The finite-horizon optimal-MM model. Reservation (indifference) price and total spread:

$$
\begin{aligned}
r(s, q, t) &= s - q\gamma\sigma^2(T - t) \\
\delta_\text{ask} + \delta_\text{bid} &= \gamma\sigma^2(T - t) + \frac{2}{\gamma}\ln\!\left(1 + \frac{\gamma}{\kappa}\right)
\end{aligned}
$$

$s$ = mid, $q$ = signed inventory, $\gamma$ = CARA risk aversion, $\sigma$ = volatility, $(T-t)$ = time to horizon, $\kappa$ = exponential fill-intensity decay in $\lambda(\delta) = A e^{-\kappa\delta}$. Quotes are placed symmetrically around $r$, not $s$ — that asymmetry vs mid is the inventory skew. The $(T-t)$ term collapses to zero at the horizon, which is AS's main weakness for an always-on MM; navier prefers the [GLFT](#guéant–lehalle–fernández-tapia-glft) infinite-horizon variant. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Basis

$\text{basis} = \text{perp\_price} - \text{index/oracle\_price}$. The carry of holding a perp: expected funding cashflow over the holding period is the economic basis. A funding-arb (cash-and-carry) position — long spot / short perp or vice versa — collects funding while delta-neutral. For navier's MM, accumulated funding on resting inventory is a real carry cost/credit folded into the reservation price by [CARRY](./strategy/FUNDING_CARRY.md).

### BBO (best bid and offer)

Top-of-book best bid and best ask. Hyperliquid's `bbo` WS channel emits `{coin, time, bbo:[bidLevel|null, askLevel|null]}` only when the BBO changes on a block — lighter than full `l2Book`, so navier subscribes to it for fast top-of-book tracking and uses `l2Book` for depth. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### CVD (cumulative volume delta) / trade-flow

Signed cumulative executed volume: buy-initiated minus sell-initiated trade size. A [prediction](./strategy/PREDICTION.md) signal capturing realized aggressor pressure. Distinct from [OFI](#ofi-order-flow-imbalance) (limit-queue events, not executions) and from [VPIN](#vpin--toxicity) (a normalized toxicity gauge). See [SIGNALS](./SIGNALS.md).

![CVD vs price](../figures/cvd.svg)

_Cumulative signed trade-flow under mid; price holding while CVD bleeds is flow not supporting price. Recorded BTC (1h), via [`navier-research viz`](../crates/research/src/viz)._

### Funding (Hyperliquid)

A periodic cashflow tethering the perp to spot, paid **hourly** (not Binance's 8h) on the **oracle price** (not mark):

$$
\begin{aligned}
\text{payment} &= \text{position\_size} \cdot \text{oracle\_px} \cdot F \\
F &= \text{avg\_premium} + \operatorname{clamp}(\text{interest\_rate} - \text{premium},\ -0.0005,\ +0.0005)
\end{aligned}
$$

`interest_rate` ≈ 0.01% per 8h = 0.00125%/hr; premium is sampled every ~5s and averaged over the hour; $F$ is capped at 4%/hr. $F > 0 \Rightarrow$ longs pay shorts. This is the basis [CARRY](./strategy/FUNDING_CARRY.md) monetizes. Never conflate the hourly/oracle convention with an 8h/mark convention. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### GTC (Good-Till-Cancel)

Limit time-in-force that rests until filled or explicitly canceled. navier quotes [Alo](#alo-add-liquidity-only--maker-only--post-only) rather than plain GTC so quotes are guaranteed maker-only; GTC is available for non-post-only use cases.

### Glosten–Milgrom

The 1985 model deriving the spread _purely_ from adverse selection: even a risk-neutral, zero-profit MM must quote $\text{ask} = \mathbb{E}[V \mid \text{buy arrives}]$, $\text{bid} = \mathbb{E}[V \mid \text{sell arrives}]$, with the gap covering expected loss to informed traders; beliefs about value $V$ update by Bayes after each trade. The microfoundation for [adverse-selection](#adverse-selection) widening, complementary to AS/GLFT inventory risk. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Guéant–Lehalle–Fernández-Tapia (GLFT)

The infinite-horizon (stationary) optimal-MM closed form navier prefers for an always-on quoter. Optimal quote depths:

$$
\begin{aligned}
\delta_\text{bid}^*(q) &= c_1 + \tfrac{1}{2}\sigma c_2 + q\sigma c_2 \\
\delta_\text{ask}^*(q) &= c_1 + \tfrac{1}{2}\sigma c_2 - q\sigma c_2 \\
c_1 &= \frac{1}{\gamma}\ln\!\left(1 + \frac{\gamma}{k}\right) \\
c_2 &= \sqrt{\frac{\gamma}{2Ak}\left(1 + \frac{\gamma}{k}\right)^{k/\gamma + 1}}
\end{aligned}
$$

$c_1$ is the inventory-independent base half-spread; the half-spread is $c_1 + \tfrac{1}{2}\sigma c_2$; the inventory skew is $\sigma c_2$ per unit $q$. Unlike [AS](#avellaneda–stoikov-as), there is no $(T-t)$ term — spreads and skew are time-stationary and depend only on $q$, $\sigma$, and calibrated $A, k, \gamma$. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Impact price

Average execution price to trade a fixed `impact_notional_usd` into the book; the impact bid/ask feed the funding premium term. Hyperliquid exposes `impactPxs` in `activeAssetCtx` / `metaAndAssetCtxs`. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Index price

See [Oracle price](#oracle-price). On Hyperliquid the funding-relevant index is the oracle (weighted CEX-spot median); "index" and "oracle" refer to the same construct here. Distinct from [mark](#mark-vs-oracle-price).

### Inventory

Signed net position `q` in an instrument. Inventory carries directional risk that the MM is not paid to hold, so AS/GLFT skew quotes to mean-revert `q` toward a target (zero, or a [CARRY](./strategy/FUNDING_CARRY.md)-biased target), and [Almgren–Chriss](#almgren–chriss-schedule) actively unwinds it when skew is insufficient. Tracked per instrument and looped back into the engine via own-fill [MarketEvents](#marketevent).

### IOC (Immediate-Or-Cancel)

Limit time-in-force that fills what it can immediately and cancels the remainder; never rests. A taking primitive — used (sparingly, under tight budget) by [PREDICTION](./strategy/PREDICTION.md) when conviction × expected edge exceeds taker fee + adverse-selection cost. Contrast [Alo](#alo-add-liquidity-only--maker-only--post-only).

### Leverage

Ratio of position notional to margin posted. On Hyperliquid leverage is an integer `1..maxLeverage`, validated only at entry; $\text{initial\_margin} = \text{position\_notional} / \text{leverage}$. Per-instrument max leverage is keyed by `AssetId` from the meta margin table and degrades with position size via [margin tiers](#margin--margin-tiers). See [RISK](./RISK.md).

### Liquidation

Forced position closure when account value falls below the maintenance-margin requirement: $\text{account\_value} < \text{maintenance\_margin\_fraction} \cdot \text{total\_notional}$. On Hyperliquid the trigger uses the **mark** price (not oracle). Maintenance margin ≈ half the initial margin at max leverage (liquidation leverage ≈ 2× max). Avoiding liquidation is a hard [risk](./RISK.md) constraint, not a strategy concern.

### Maker / taker

A **maker** adds resting liquidity (passive limit order that rests before filling) and earns/pays the maker fee; a **taker** removes liquidity (crosses the spread) and pays the taker fee. navier is structurally a maker — it quotes [Alo](#alo-add-liquidity-only--maker-only--post-only) — and takes only via tightly-budgeted [PREDICTION](./strategy/PREDICTION.md) [IOC](#ioc-immediate-or-cancel) orders. HL base taker ≈ 4.5 bps; base maker sign/value is **TODO-VERIFY** (see [Open questions](#open-questions)). See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Margin / margin tiers

Collateral backing a position. $\text{initial\_margin} = \text{notional} / \text{leverage}$; $\text{maintenance\_margin} \approx \tfrac{1}{2}$ the initial margin at max leverage. **Margin tiers** reduce allowable max leverage as position notional grows, encoded in the meta `marginTables` (`lowerBound notional → maxLeverage`) and loaded per `AssetId`. Cross margin pools collateral and unrealized PnL across positions; isolated confines it per asset. See [RISK](./RISK.md).

### Mark vs oracle price

The two HL reference prices navier must never conflate:

- **Mark** (median of: oracle + 150s EMA of (HL mid − oracle); median of HL bid/ask/last; weighted CEX-perp median) drives **margin, liquidation, TP/SL triggers, and unrealized PnL**. Updates ~every 3s.
- **Oracle** (weighted median of CEX _spot_ mids, excluding HL's own perp book; weights 3/2/2/1/1/1/1/1; published ~every 3s) drives **funding only**.

[CARRY](./strategy/FUNDING_CARRY.md) and reservation pricing use oracle for funding; [RISK](./RISK.md) uses mark for margin/liquidation. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Microprice

Stoikov's imbalance- and spread-adjusted martingale fair value — navier's canonical **quote-centering anchor**, used instead of raw mid. With imbalance $I = V_\text{bid}/(V_\text{bid} + V_\text{ask})$, mid $M$, spread $S$:

$$
\begin{aligned}
P_\text{wmid} &= I P_\text{ask} + (1 - I) P_\text{bid} = M + (I - \tfrac{1}{2})S \quad (\text{naive weighted mid}) \\
P_\text{micro} &= \lim_{i \to \infty} \mathbb{E}\big[\, M_{t+i} \mid I_t, S_t \,\big] = M + g(I, S)
\end{aligned}
$$

$g(I, S)$ is data-estimated (discrete Markov chain over imbalance/spread states), not closed-form. $P_\text{micro}$ is a martingale (does not predict its own future) yet empirically beats mid/weighted-mid as a short-horizon predictor of future mid. The naive weighted-mid identity above holds **only for best-level $I$**; any multi-level / depth-weighted imbalance is a distinct surface that does not inherit it, pinned in [SIGNALS](./SIGNALS.md).

![Microprice − mid vs imbalance](../figures/micro.svg)

_The anchor's lean $g = P_\text{micro} - M$ tracking imbalance $I$ off ½ — bid-heavy ⇒ lean up. Recorded BTC (1h), currently the $P_\text{wmid}$ stand-in (§2.3), via [`navier-research viz`](../crates/research/src/viz)._

### Mid price

$(P_\text{bid} + P_\text{ask})/2$. The naive fair value; navier centers quotes on the [microprice](#microprice) instead, but mid still appears in mark-price construction and as a baseline.

### Notional

Position or order value in quote currency: $\text{price} \cdot \text{size}$. Hyperliquid enforces a **$10 minimum order notional** — orders below it are rejected — which navier enforces at the type level via the [Notional newtype](#price--qty--notional). Notional drives margin, leverage, and funding payment.

### OFI (Order-Flow Imbalance)

Cont–Kukanov–Stoikov net best-quote queue flow: increments to the bid queue (size up / price up) add, decrements subtract, with opposite sign on the ask. Contemporaneous mid change is linear in OFI:

$$
\Delta P_k = \beta \cdot \text{OFI}_k + \varepsilon_k, \qquad \beta \approx \frac{1}{2D}
$$

$D$ = order-book depth (avg queue size), so impact per unit imbalance is inversely proportional to depth. navier uses a multi-level extension as a [prediction](./strategy/PREDICTION.md) signal. Distinct from [CVD](#cvd-cumulative-volume-delta--trade-flow) (executions) and [VPIN](#vpin--toxicity) (toxicity). The $\beta \approx 1/(2D)$ slope and reported $R^2$ are equity estimates — recalibrate for crypto LOBs (**TODO-VERIFY**). See [SIGNALS](./SIGNALS.md).

![OFI vs contemporaneous mid change](../figures/ofi.svg)

_$\Delta P$ vs net best-queue flow; per-interval $\Delta P$ is mostly zero (grey), so the gold per-bin means trace the $\beta\cdot\text{OFI}$ line. Recorded BTC (1h), via [`navier-research viz`](../crates/research/src/viz)._

### Oracle price

Weighted median of CEX _spot_ mids (Binance, OKX, Bybit, Kraken, Kucoin, Gate, MEXC, HL spot; weights 3/2/2/1/1/1/1/1), published by validators ~every 3s. Manipulation-resistant because it excludes HL's own perp book. Drives **funding** (see [Funding](#funding-hyperliquid)) and nothing else. Contrast [mark](#mark-vs-oracle-price).

### Premium (funding premium)

The funding component reflecting how far the perp trades from oracle:

$$
\text{premium} = \frac{\max(\text{impact\_bid} - \text{oracle},\ 0) - \max(\text{oracle} - \text{impact\_ask},\ 0)}{\text{oracle}}
$$

Sampled ~every 5s, averaged over the hour into `avg_premium` (see [Funding](#funding-hyperliquid)). HIP-3 perps use $\text{premium} = 0.5(\text{impact\_bid} + \text{impact\_ask})/\text{oracle} - 1$.

### Reduce-only

An order constraint that may only shrink (never flip or grow) the current position. Used by [RISK](./RISK.md) and unwind logic to guarantee an action de-risks. Expressed on the [QuoteIntent](#quoteintent) and carried to the order wire (`r` field). Note HL may reject reduce-only/trigger orders at ≥1000 open orders.

### Reservation price

The inventory-adjusted fair value strategies quote _around_, not the mid. AS: $r = \text{microprice} - q\gamma\sigma^2(T-t)$; the [GLFT](#guéant–lehalle–fernández-tapia-glft) infinite-horizon variant (no $T-t$) is preferred for an always-on MM. [CARRY](./strategy/FUNDING_CARRY.md) folds expected/accrued funding into `r` so carry-positive inventory is held slightly longer. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Slippage

The gap between the decision price and the realized execution price. For a maker it is dominated by [adverse selection](#adverse-selection) (fills concentrate when the quote is stale); for taker [IOC](#ioc-immediate-or-cancel) orders it is walk-the-book impact. [SIMULATION](./RESEARCH.md) models both for live/sim parity.

### STP (self-trade prevention) / "expire maker"

Hyperliquid's only self-trade-prevention mode: when an order from an address would match that same address's resting order, the resting (maker) order is **canceled** instead of filling — no fee, no public print — and the aggressor continues against liquidity behind it. navier's only STP mode; it pairs with [Alo](#alo-add-liquidity-only--maker-only--post-only) quoting and lets the [Allocator](#allocator--portfolio) net opposing intents without wash trading. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Tick / lot / szDecimals

Venue price/size granularity. Size rounds to `szDecimals`; price allows **≤5 significant figures AND ≤ (MAX_DECIMALS − szDecimals) decimal places**, with `MAX_DECIMALS = 6` for perps. Integer prices always valid. Trailing zeros are stripped before signing. Enforced at the type level by the [Price/Qty newtypes](#price--qty--notional). See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### VPIN / toxicity

Easley–López de Prado–O'Hara volume-clock order-flow-toxicity gauge. Partition trades into $n$ equal-volume buckets of size $V$; classify each bucket's buy/sell split by bulk volume classification ($Z(\Delta P / \sigma_{\Delta P})$, $Z$ = normal CDF); then:

$$
\text{VPIN} = \frac{\sum_{\tau=1}^{n} |V_\tau^S - V_\tau^B|}{n V}
$$

Rises on one-sided/informed flow. A **defensive trigger** in navier: high VPIN widens or pulls quotes. Distinct from [OFI](#ofi-order-flow-imbalance) and [CVD](#cvd-cumulative-volume-delta--trade-flow). The bulk-classification constant is canon-stated (**TODO-VERIFY**). See [SIGNALS](./SIGNALS.md), [RISK](./RISK.md).

![VPIN toxicity over the volume clock](../figures/vpin.svg)

_Toxicity over the volume clock (mid faint behind); the warm-up gap is buckets filling, spikes past the threshold are the widen/pull trigger. Recorded BTC (1h), via [`navier-research viz`](../crates/research/src/viz)._

---

## B. navier internals

### Adverse-selection widening

The MM's response to [Glosten–Milgrom](#glosten–milgrom) toxicity: increasing the half-spread (or pulling quotes) when [VPIN](#vpin--toxicity)/OFI bursts or leading-venue moves signal informed flow. A first-class behavior of [strategy](#strategy) mm, layered on the AS/GLFT base spread. See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Agent wallet

A separate signing key approved via `approveAgent`, used for all action signing instead of the funded master key; it has its own nonce set. navier may spread quoting across multiple agents/sub-accounts to widen the [100-nonce window](#nonce) and multiply per-address rate-limit and open-order budgets. Agents cannot be queried for account data (queries use the master/sub address). See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Allocator / Portfolio

The deterministic, documented composition layer in [strategy](#strategy) that turns N strategies' [QuoteIntents](#quoteintent) and `target_inventory` into **one** venue-facing [target book](#target-book) per instrument: sum desired exposures and reconcile against actual inventory; merge same-side levels, net opposing intents (consistent with [STP "expire maker"](#stp-self-trade-prevention--expire-maker)), resolve conflicts by an explicit priority/weighting policy; size under shared capital and rate-limit/open-order budgets. Composition happens **once**, here, before [risk](#risk) and [OMS](#oms) diffing. See [FRAMEWORK](./strategy/FRAMEWORK.md).

### AssetId / Instrument

[base](#base) identity for a tradable market plus its venue metadata (`szDecimals`, tick, lot, min-notional, leverage, margin table). On HL the asset index = position in the meta universe (BTC = 0 mainnet) and is the order-wire `a` field. Per-instrument params and strategy enablement are keyed by `AssetId`; the universe is config-driven and validated against HL meta at startup. See [HYPERLIQUID](./venue/HYPERLIQUID.md), [RISK](./RISK.md).

### batchModify

HL atomic cancel-and-replace of many resting orders in one signed action — navier's **primary requote primitive**. IP weight `= 1 + floor(n/40)`, so batching conserves [rate-limit](#rate-limit-governor) budget. The [OMS](#oms) emits batchModify (plus place/cancel) in the [OrderPlan](#orderplan); [hyperliquid](#hyperliquid) serializes and signs it.

### navier

The workspace/codename for the whole system. Not an acronym; never expanded. It names the live-trader binary; crates themselves carry bare, unprefixed names (`base`, `book`, `venue`, …). See [README](../README.md).

### app

Binaries and composition root: the live trader (injects [hyperliquid](#hyperliquid) into [engine](#engine)), the recorder, and the replay/backtest runner (drives [sim](#sim)). Owns config loading/validation (universe from HL meta, per-instrument params, core pinning/isolation, agent-wallet/credentials), CLI, and process lifecycle. The **only** crate that depends on `hyperliquid`.

### book

Order-book reconstruction from L2 snapshots/diffs and BBO; depth, [microprice](#microprice), imbalance, top-of-book accessors. In-place, allocation-free updates suitable for the [hot path](#engine--hot-path). The substrate [signal](#signal) builds on. [L4](#l4) is not first-party HL data, so queue-position features are deferred. Depends on [base](#base).

### base

Root of the crate DAG, zero I/O. Fundamental domain vocabulary and core traits: [Price/Qty/Notional](#price--qty--notional) newtypes, [Side](#side), [AssetId/Instrument](#assetid--instrument), [Cloid/Oid](#cloid--oid), monotonic + wall timestamps and the injectable [Clock](#clock) trait, error types. The single shared vocabulary every other crate speaks; same types flow through live, sim, and recorder for [parity](#parity-livesimresearch). No internal dependencies.

### engine

The hybrid-runtime integration crate: spawns and pins the busy-spin [engine](#engine--hot-path) thread(s), owns the spin-loop wiring (book→signal→strategy→allocator→risk→oms→plan), constructs the [ingress/egress rings](#ingress-ring--egress-ring), wires the [control plane](#control-plane) (venue tasks, liveness/scheduleCancel, reconnect/resync supervisor, [rate-limit governor](#rate-limit-governor), telemetry), owns the engine [Clock](#clock), backpressure, and graceful/emergency [shutdown](#kill-switch--connectivity-state). Programs against [venue](#venue) traits — does **not** depend on `hyperliquid`. See [RUNTIME](./RUNTIME.md).

### vitals

The observability foundation crate (CONVENTIONS §5, [OBSERVABILITY](./OBSERVABILITY.md)): one-call init for the `tracing` subscriber and the Prometheus scrape endpoint, the typed metric-name catalog (the single source of truth, over the `metrics`-rs facade), and the hot-path-safe telemetry drain — the engine pushes a fixed-size `IterSample` onto an SPSC ring and a low-priority `Drain` folds them into HDR histograms (true p50/p99/p999) off-core. A foundational infra crate depending only on [base](#base); the `otlp` feature reserves the AWS seam. See [OBSERVABILITY](./OBSERVABILITY.md).

### hyperliquid

The Hyperliquid implementation of [venue](#venue): WS feeds (`l2Book`/`bbo`/`trades`/`activeAssetCtx`/user channels), REST `info`/`exchange`, WS `post` action send, msgpack action hashing + phantom-agent EIP-712 signing with [agent wallets](#agent-wallet), [nonce](#nonce) management, [scheduleCancel](#schedulecancel-dead-mans-switch), asset-index/price-rounding rules, normalization to base types. Encodes all HL specifics; the one crate where wire correctness lives. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### oms

Order lifecycle state machine and reconciliation: tracks believed resting orders by [Cloid/Oid](#cloid--oid), diffs the risk-approved [target book](#target-book) into a minimal [OrderPlan](#orderplan) (place/cancel/batchModify), enforces throttling and the [rate-limit](#rate-limit-governor)/nonce budget, and reconciles believed vs venue state from `orderUpdates`/`userFills` and on reconnect. Diffing runs in the hot loop; reconciliation runs on the control plane and loops corrections back through the ingress ring. Depends on [base](#base) and [venue](#venue). See [OMS](./OMS.md).

### record

Market-data + own-order-event recorder and the versioned, self-describing on-disk format for research/replay. Captures L2 snapshots+diffs, BBO, trades, funding/asset-ctx, and our order/fill events with monotonic + wall + venue timestamps. The format is the research contract. Recording is drained **off** the hot path (control plane / dedicated low-priority thread) so it never perturbs the engine. Read by the `research` crate (journal via `record`, lake via `polars`). See [RECORDING](./RESEARCH.md).

### risk

Pre-trade checks and limits on the composed [target book](#target-book): position/inventory limits, notional and leverage caps, drawdown and [kill switches](#kill-switch--connectivity-state), connectivity-loss state, rate-limit/open-order-cap awareness. Can clamp, scale, or veto and trigger emergency shutdown. Runs in the hot loop after composition, before OMS diffing; depends on [signal](#signal) for toxicity/volatility-driven defensive widening. See [RISK](./RISK.md).

### signal

Composable signal/feature computation over book/trade/funding streams: [microprice](#microprice), multi-level [OFI](#ofi-order-flow-imbalance), [CVD](#cvd-cumulative-volume-delta--trade-flow), [VPIN](#vpin--toxicity), funding/carry context, cross-venue [lead-lag](#lead-lag). Produces the read-only [FeatureSnapshot](#featuresnapshot). **Signal definitions are the [parity](#parity-livesimresearch) contract** — one Rust definition shared by live, [sim](#sim) replay, and the `research` crate. Hot-path computation is allocation-free inside the spin loop. Depends on [base](#base) and [book](#book). See [SIGNALS](./SIGNALS.md).

### sim

Event-driven simulator/backtester that replays recorded or synthetic data through the **same** [signal](#signal)/[strategy](#strategy)/[risk](#risk)/[oms](#oms) code paths used live, via an in-memory [venue](#venue) implementation and a virtual [Clock](#clock). Models fills, fees (maker rebate/taker), funding accrual, and latency. Hosts the [parity](#parity-livesimresearch) test harness. See [SIMULATION](./RESEARCH.md).

### strategy

The [Strategy](#strategy) trait, the [Allocator/Portfolio](#allocator--portfolio) composition machinery, and the three concrete families: `mm` (AS/GLFT spread + inventory), `carry` (funding), `prediction` (OFI/flow/lead-lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)` emitting [QuoteIntents](#quoteintent), not orders — they cannot reach the venue/OMS/risk or each other. Depends only on [base](#base) and [signal](#signal). See [FRAMEWORK](./strategy/FRAMEWORK.md).

### venue

Venue-abstraction **traits** decoupling strategies/engine from any specific exchange: `MarketDataSource`, `ExecutionSink`, `AccountState`, and the normalized event/command types they exchange (all in base vocabulary). Pure traits + DTOs; [hyperliquid](#hyperliquid) and [sim](#sim) implement them. Keeps the engine and sim venue-agnostic. Depends only on [base](#base).

### CARRY (strategy)

Funding-rate-carry strategy: monetizes the HL [funding](#funding-hyperliquid) [basis](#basis) by tilting `target_inventory` toward the side that collects funding when the rate justifies the inventory risk, and folding accrued/expected funding into the [reservation price](#reservation-price). Composes with MM rather than running separate orders. A first-class peer of MM and PREDICTION. See [CARRY](./strategy/FUNDING_CARRY.md).

### Clock

The injectable monotonic time abstraction (a [base](#base) trait). Production reads the TSC via `quanta` (no syscall; valid only because engine threads are core-pinned with invariant TSC); `minstant` is the Linux-x86 alternative if profiled-justified; sim drives a virtual clock; tests mock it. [Wall-clock](#wall-clock) ms is used only at edges. See [RUNTIME](./RUNTIME.md).

### Cloid / Oid

**Cloid** = client order id (128-bit hex, navier-assigned); **Oid** = venue order id. The [OMS](#oms) keys believed resting state by these to reconcile against `orderUpdates`/`userFills`. `cancelByCloid` cancels by Cloid. See [OMS](./OMS.md).

### Control plane

The `tokio` multi-thread async runtime owning all I/O and orchestration: per-connection WS reader tasks, the action sender (drains egress, signs, sends over WS `post` or REST `/exchange`), the liveness task ([scheduleCancel](#schedulecancel-dead-mans-switch) + WS ping), the reconnect/resync supervisor, the [rate-limit governor](#rate-limit-governor), and telemetry. Each task is supervised and independently restartable. **Makes no quoting decisions.** See [RUNTIME](./RUNTIME.md).

### Engine / hot path

The core-pinned, busy-spinning `std::thread` decision loop: **book → signal → strategy → allocator → risk → oms → plan**, drained from the [ingress ring](#ingress-ring--egress-ring) and emitting [OrderPlans](#orderplan) onto the egress ring. Allocation-free and syscall-free in steady state; never `.await`, never locks, never `spawn_blocking`. Timestamped with a TSC read at entry/exit. The locus of navier's determinism/low-jitter edge. See [RUNTIME](./RUNTIME.md).

### FeatureSnapshot

The immutable, per-tick, read-only view of all computed signals and fair value ([microprice](#microprice), imbalance, OFI, CVD, toxicity, funding ctx, [lead-lag](#lead-lag)) that [strategies](#strategy) consume. Borrows engine buffers — **no allocation**. Guarantees every strategy sees one consistent fair value per tick. Produced by [signal](#signal).

> SKETCH (illustrative, not binding):
>
> ```rust
> pub struct FeatureSnapshot<'a> {
>     // microprice, mid, spread, imbalance, multi-level OFI, CVD,
>     // VPIN-style toxicity, funding ctx (rate, next-funding, oracle/mark px),
>     // lead-lag; keyed by AssetId; borrows engine buffers, no alloc
> }
> ```

### Headroom

The design principle of pre-allocating, pinning, isolating, and batching so the system has slack to absorb volatility bursts and reconnection storms without tail-latency blowups or rate-limit exhaustion. One of navier's four edge pillars (determinism, low jitter, reliability, headroom).

### Hybrid runtime

The [ADR-0001](./DECISIONS.md#adr-0001) model: `tokio` [control plane](#control-plane) for I/O and orchestration; core-pinned busy-spin `std::thread` [engine](#engine--hot-path) for the decision hot path; communication exclusively via lock-free [SPSC](#spsc-ring--ingress-ring--egress-ring) rings at two edges. The win available to us is eliminating self-inflicted jitter, not shaving framing nanoseconds. See [RUNTIME](./RUNTIME.md).

### Ingress ring / egress ring

The two lock-free [SPSC](#spsc-ring--ingress-ring--egress-ring) ring buffers (disruptor-style; `rtrb`-class) bridging control plane and engine — the **only** hot async↔sync boundary. **Ingress** carries normalized [MarketEvents](#marketevent) (incl. looped-back own fills/order-updates) into the engine; **egress** carries [OrderPlans](#orderplan) out. Fixed-capacity, allocated once at startup, POD/pre-owned payloads, `BusySpinWithSpinLoopHint` on the engine side. See [RUNTIME](./RUNTIME.md).

### IntentBuf

A reused, pre-sized buffer the engine passes to each [strategy](#strategy)'s `on_features` so [QuoteIntents](#quoteintent) are written without per-tick allocation. Cleared and refilled each tick.

### Jitter budget

The rough internal hot-loop tail-latency target — p50 ~ low-single-digit µs, p99 < ~50µs, p999 < ~200µs on the target box — ensuring navier is never its own bottleneck. A **regression gate** measuring determinism/headroom; it **excludes** the dominant venue RTT and is **not** a tick-to-trade figure. Measured and recalibrated per box (consumer metal now, `ap-northeast-1` later). See [RUNTIME](./RUNTIME.md), [TESTING](./CONVENTIONS.md).

### Kill switch / connectivity state

[risk](#risk) machinery that halts or widens quoting on a risk breach or WS disconnect and triggers emergency [shutdown](#shutdown). On disconnect the engine widens/halts; the supervisor reconnects and resyncs from snapshots/info queries before quoting resumes; the [scheduleCancel](#schedulecancel-dead-mans-switch) dead-man's switch bounds worst-case exposure even on uncleaned process death. See [RISK](./RISK.md).

### L2 / L4

**L2** = aggregated price levels (HL `l2Book`, up to ~20/side) + [BBO](#bbo-best-bid-and-offer); the depth navier reconstructs in [book](#book). **L4** = individual orders with addresses/oids/timestamps — **not** in the first-party HL API; available only via third-party indexers / self-run nodes, so queue-position-aware features are deferred behind an optional feed. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Lead-lag

Cross-venue / spot-vs-perp price-discovery signal: the leading venue's [microprice](#microprice) as an exogenous fair-value nudge; lagging-venue stale quotes are treated as toxic ([adverse-selection](#adverse-selection)) exposure. Async ticks are handled with the Hayashi–Yoshida estimator in research. A [PREDICTION](./strategy/PREDICTION.md) input; the recorder/sim must capture the external feeds for [parity](#parity-livesimresearch). Venue leadership is regime-dependent — re-validate (**TODO-VERIFY**). See [SIGNALS](./SIGNALS.md).

### MarketEvent

A normalized, [base](#base)-typed event crossing the [ingress ring](#ingress-ring--egress-ring): L2 snapshot/diff, BBO, trade, funding/asset-ctx, or our own fill/order-update (looped back from the control plane). Venue-agnostic. The unit the engine drains and applies to the book each iteration.

### MM (strategy)

**Strategy #1.** Spread capture + inventory management: centers a quote ladder on the [microprice](#microprice), applies the [AS](#avellaneda–stoikov-as)/[GLFT](#guéant–lehalle–fernández-tapia-glft) [reservation-price](#reservation-price) + inventory-skew law, widens under [Glosten–Milgrom](#glosten–milgrom) [adverse selection](#adverse-selection), pulls/widens on [VPIN](#vpin--toxicity)/OFI bursts, and unwinds unwanted inventory via [Almgren–Chriss](#almgren–chriss-schedule). Quotes [Alo](#alo-add-liquidity-only--maker-only--post-only). See [MARKET_MAKING](./strategy/MARKET_MAKING.md).

### Nonce

Per-signer replay protection: a strictly-increasing ms timestamp (bump on collision), valid within $(T - 2d,\ T + 1d)$ and greater than the smallest of the signer's **100 most-recent** nonces. Each [agent wallet](#agent-wallet) has its own nonce set, so spreading across agents widens the effective window. Wall-clock ms only. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### OrderPlan

The minimal set of venue primitives (place / cancel / [batchModify](#batchmodify) / cancelByCloid) the [OMS](#oms) emits on the [egress ring](#ingress-ring--egress-ring) to move the venue's resting orders to the [target book](#target-book). Serialized and signed by [hyperliquid](#hyperliquid), **not** the engine. See [OMS](./OMS.md).

### Parity (live/sim/research)

The first-class invariant ([ADR-0003](./DECISIONS.md#adr-0003)) that signals and strategies behave **identically** across live Rust, [sim](#sim) replay, and the `research` crate — enforced by shared [base](#base) types, one Rust [signal](#signal) definition, and a recorded-session replay test harness that asserts live vs sim/research signal/intent equivalence. Research consumes each signal's recorded output rather than reimplementing it, so there is no second definition to drift. See [RESEARCH](./RESEARCH.md), [SIMULATION](./RESEARCH.md).

### PREDICTION (strategy)

Short-horizon directional strategy: multi-level [OFI](#ofi-order-flow-imbalance), signed [trade-flow/CVD](#cvd-cumulative-volume-delta--trade-flow), and cross-venue [lead-lag](#lead-lag) to skew and size the composed quotes (and optionally emit tightly-budgeted [IOC](#ioc-immediate-or-cancel) taking intents when edge exceeds taker + adverse-selection cost). Horizons sub-second to seconds; betas/horizons calibrated with strict walk-forward validation. A first-class peer of MM and CARRY. See [PREDICTION](./strategy/PREDICTION.md).

### Price / Qty / Notional

[base](#base) fixed-point newtypes enforcing [tick/lot](#tick--lot--szdecimals) and HL price rounding (≤5 sig figs **AND** ≤ `MAX_DECIMALS − szDecimals` decimals, `MAX_DECIMALS = 6` perps) and the $10 [min-notional](#notional) at the **type level**. Never `f64` on the order path; float is permitted only inside signal math and converted to a valid newtype before any intent leaves a strategy.

### QuoteIntent

A strategy's desired quote/exposure expressed _around_ fair value (`asset, side, price, qty, maker_only, reduce_only, urgency, source`) — **not** an order. Strategies emit intents; the [Allocator](#allocator--portfolio) composes them and the [OMS](#oms) turns the composed [target book](#target-book) into wire actions.

> SKETCH (illustrative, not binding):
>
> ```rust
> pub struct QuoteIntent {
>     pub asset: AssetId, pub side: Side, pub price: Price, pub qty: Qty,
>     pub maker_only: bool, pub reduce_only: bool,
>     pub urgency: Urgency, pub source: StrategyId,
> }
> ```

### Rate-limit governor

The [control-plane](#control-plane) task tracking IP weight (1200/min) and per-address budget (≈1 request per 1 USDC cumulative volume, +10k initial buffer; cancels get a higher cap) plus the open-order cap (1000 + 1 per 5M USDC, max 5000). It throttles the [OMS](#oms)'s send rate; [batchModify](#batchmodify) and netting in the [Allocator](#allocator--portfolio) conserve budget. See [HYPERLIQUID](./venue/HYPERLIQUID.md), [OMS](./OMS.md).

### Reservation price (navier usage)

See [Reservation price](#reservation-price) in section A. In navier it is computed in [strategy](#strategy) from the [FeatureSnapshot](#featuresnapshot)'s microprice, the strategy's inventory view, and calibrated params; [CARRY](#carry-strategy) folds funding into it.

### scheduleCancel (dead-man's switch)

HL cancel-on-disconnect: a scheduled cancel time ≥5s out, pushed forward continuously by the [control-plane](#control-plane) liveness task; if the process dies, all orders auto-cancel at the venue. Max 10 fires/UTC day, ≥5s between ops. navier's worst-case exposure bound, paired with the [kill switch](#kill-switch--connectivity-state). See [RISK](./RISK.md), [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Shutdown (graceful / emergency)

**Graceful:** stop intent generation → OMS cancels all resting orders (batched) → confirm via `orderUpdates` → flush telemetry/recorder → drain rings → stop spin loop and tokio. **Emergency** (kill switch): immediately stop quoting, fire `scheduleCancel` and/or a blanket cancel, and rely on the already-armed [dead-man's switch](#schedulecancel-dead-mans-switch). See [RUNTIME](./RUNTIME.md), [RISK](./RISK.md).

### Side

[base](#base) buy/sell enum. Combined with signed [inventory](#inventory) and [reduce-only](#reduce-only) to express direction on a [QuoteIntent](#quoteintent) and the order-wire `b` (isBuy) field.

### Signal substrate

The shared, single-computation feature layer ([signal](#signal) → [FeatureSnapshot](#featuresnapshot)) every strategy reads, so no strategy recomputes microprice/OFI/funding and all see one consistent fair value. Its definitions are the [parity](#parity-livesimresearch) contract. See [SIGNALS](./SIGNALS.md).

### SPSC ring / ingress ring / egress ring

Single-Producer-Single-Consumer lock-free ring buffer (disruptor-style) — the only mechanism crossing the async↔sync boundary in the [hybrid runtime](#hybrid-runtime). Fixed-capacity, allocation-free, cache-padded cursors ([CachePadded](#cachepadded), 128B) to kill false sharing. `crossbeam-channel`/`tokio::sync::mpsc`/`flume` are used **only within** the control plane, never to cross into the engine. See [Ingress ring / egress ring](#ingress-ring--egress-ring) and [RUNTIME](./RUNTIME.md).

### CachePadded

`crossbeam_utils::CachePadded` (128B on x86-64/aarch64) wrapping every cross-thread cursor/atomic so producer-written and consumer-written fields sit on separate cache lines — prevents false sharing on the [SPSC rings](#spsc-ring--ingress-ring--egress-ring). See [RUNTIME](./RUNTIME.md).

### Strategy

A first-class, self-contained, **pure** implementor of the `Strategy` trait mapping `(FeatureSnapshot, inventory view, params) → QuoteIntents`. Distinct, generalized, composable; cannot reach the venue/OMS/risk or other strategies. Composition happens once, in the [Allocator](#allocator--portfolio). The three families ([MM](#mm-strategy), [CARRY](#carry-strategy), [PREDICTION](#prediction-strategy)) are peers. See [FRAMEWORK](./strategy/FRAMEWORK.md).

> SKETCH (illustrative, not binding):
>
> ```rust
> pub trait Strategy {
>     type Params;
>     fn id(&self) -> StrategyId;
>     fn on_features(&mut self, snap: &FeatureSnapshot<'_>, inv: &InventoryView, out: &mut IntentBuf);
>     fn target_inventory(&self, snap: &FeatureSnapshot<'_>) -> SignedQty;
> }
> ```

### StrategyId

A tag identifying the originating [strategy](#strategy) on each [QuoteIntent](#quoteintent), used by the [Allocator](#allocator--portfolio) for conflict resolution, weighting, and per-strategy attribution/PnL.

### Sub-account

A separate HL address acted on by setting `vaultAddress` in the exchange request (signed by master). Each sub-account has its own address rate-limit budget and open-order cap, so navier can parallelize quoting across them. Sub-account count scales with cumulative volume. See [HYPERLIQUID](./venue/HYPERLIQUID.md).

### Target book

The single composed, per-instrument set of desired resting quotes — [maker-only (Alo)](#alo-add-liquidity-only--maker-only--post-only), [tick/lot](#tick--lot--szdecimals)-rounded, ≥$10 [notional](#notional) — produced by the [Allocator](#allocator--portfolio). [risk](#risk) clamps/scales/vetoes it, then the [OMS](#oms) diffs it against believed resting state to produce an [OrderPlan](#orderplan). One shared set of resting orders per instrument regardless of how many strategies contributed.

### target_inventory

The signed desired exposure a [strategy](#strategy) reports via `target_inventory(snap)`. The [Allocator](#allocator--portfolio) sums these across strategies into a net desired exposure and reconciles it against actual [inventory](#inventory) — the mechanism by which [CARRY](#carry-strategy) biases the inventory target the [MM](#mm-strategy) mean-reverts toward.

### Urgency

A field on the [QuoteIntent](#quoteintent) expressing how aggressively a strategy wants the desired exposure achieved — informs the [Allocator](#allocator--portfolio) (e.g. prioritizing a [PREDICTION](#prediction-strategy) skew) and the [OMS](#oms) (requote cadence, willingness to use [IOC](#ioc-immediate-or-cancel)).

### Wall-clock

Unix-ms time used **only at the edges**: [nonces](#nonce), `expiresAfter`, [scheduleCancel](#schedulecancel-dead-mans-switch) times, and recorded timestamps. The hot loop reads the monotonic [Clock](#clock) instead. Every recorded event carries both a monotonic engine timestamp and a wall timestamp plus venue-supplied time. See [RUNTIME](./RUNTIME.md), [RECORDING](./RESEARCH.md).

### ADRs

The six settled architecture decisions, referenced throughout: **ADR-0001** hybrid runtime; **ADR-0002** strategies first-class/composable; **ADR-0003** Rust research with parity (amended 2026-06-19 from polyglot); **ADR-0004** docs-first (sketches only this pass); **ADR-0005** majors + curated liquid alts, config-driven universe; **ADR-0006** three edge theses (MM/CARRY/PREDICTION). Settled — reflected, not relitigated. See [README](../README.md).

---

## Open questions

Deliberately deferred decisions and unverified external facts. Resolve before the implementation pass; cross-referenced from the relevant docs.

- **Base maker fee sign/value (TODO-VERIFY).** The HL fees page rendered base-tier perp maker as a positive 0.015% in one place while listing separate negative maker-share rebate tiers. Confirm whether base-tier makers pay or are rebated against the live fees page before encoding fee math in [hyperliquid](#hyperliquid)/[sim](#sim). See [HYPERLIQUID](./venue/HYPERLIQUID.md).
- **Exact wire fields / EIP-712 types (TODO-VERIFY).** `updateLeverage`, `updateIsolatedMargin`, `createSubAccount`, `subAccountTransfer`, `approveBuilderFee`, `usdSend`/`spotSend` msgpack field order and casing — read the live Python SDK before implementing each action. **Resolved:** the L1 actions (`order`/`cancel`/`cancelByCloid`/`batchModify`/`scheduleCancel`) and the user-signed `approveAgent` are verified against the SDK and pinned by golden vectors in [hyperliquid](#hyperliquid) (`approveAgent` uses `signatureChainId` `0x66eee` = 421614). See [HYPERLIQUID](./venue/HYPERLIQUID.md) §4.
- **Margin-tier tables (TODO-VERIFY).** Per-asset `lowerBound → maxLeverage` numeric tiers — pull live from the meta `marginTables` rather than hard-coding. See [RISK](./RISK.md).
- **L4 availability (TODO-VERIFY).** Queue-position-aware features depend on third-party indexer / self-run node L4 feeds; confirm provider offerings, licensing, and cost. Feature deferred behind an optional feed. See [SIGNALS](./SIGNALS.md), [HYPERLIQUID](./venue/HYPERLIQUID.md).
- **Microprice `g(I, S)` estimator.** Not closed-form; estimated from a discrete Markov chain over (imbalance, spread) states. The exact estimator and state discretization are a research deliverable. See [SIGNALS](./SIGNALS.md), [RESEARCH](./RESEARCH.md).
- **OFI slope $\beta \approx 1/(2D)$ and $R^2$ (TODO-VERIFY).** Equity-sample estimates from Cont–Kukanov–Stoikov; recalibrate magnitudes on crypto LOBs. See [SIGNALS](./SIGNALS.md).
- **VPIN bulk-classification constant (TODO-VERIFY).** Normal-CDF bulk volume classification stated from canon; the exact constant/bucket sizing is a calibration item.
- **Cross-venue lead-lag leadership (TODO-VERIFY).** Which venue leads (CME vs spot vs offshore perps) is regime-dependent and evolves; re-validate on current data for each traded instrument. See [PREDICTION](./strategy/PREDICTION.md).
- **Strategy parameter calibration.** $\gamma, \sigma, A, \kappa$ (AS/GLFT), funding horizon and carry weighting (CARRY), OFI/lead-lag betas and horizons (PREDICTION) — calibrated in the [research](./RESEARCH.md) pipeline, not fixed here.
- **Allocator conflict-resolution policy.** The exact priority/weighting policy for netting opposing intents and sizing under shared capital is a [FRAMEWORK](./strategy/FRAMEWORK.md) deliverable, not settled in this glossary.
- **Jitter-budget concrete numbers.** The p99/p999 targets are placeholders to be measured on the target box (consumer metal now, `ap-northeast-1` later) and turned into a regression gate. See [RUNTIME](./RUNTIME.md), [TESTING](./CONVENTIONS.md).
- **`fast` (f) flag on cancel/cancelByCloid (TODO-VERIFY).** Docs imply it is currently a no-op beyond rejecting trigger orders; verify against live behavior.
