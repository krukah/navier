//! `risk` — pre-trade risk.
//!
//! Checks and limits on the composed target book: position/inventory limits, notional
//! and leverage caps, drawdown and kill switches, the connectivity-loss state machine,
//! and rate-limit/open-order-cap awareness. Can clamp, scale, or veto, and trigger
//! emergency shutdown. Runs in the hot loop after composition, before OMS diffing; reads
//! `signal` for toxicity/volatility-driven defensive widening.
//!
//! [`RiskGate::admit`] is a **fold over a pipeline of composable [`RiskCheck`]s** on a
//! `base::TargetBook` (RISK §2–3): the default pipeline is [`PriceBand`] → [`FatFinger`] →
//! [`ReduceOnly`] → [`InventoryCap`] → [`MinNotional`], each clamping/scaling/vetoing in place
//! and reporting a [`Verdict`]; a new check (drawdown, leverage, toxicity widening) is added by
//! extending the pipeline, not editing the gate. Each check reads a [`RiskContext`] (position,
//! mark, [`Limits`]). Position is a `SignedQty` and `mark` a `Price` supplied by the engine,
//! since `risk` depends only on `base` + `signal`. Aggregate gross/net/leverage scaling
//! (RISK §3.2–3.3 — a future check) and the posture/kill state machine (§5–6) land next. One
//! type per module (CONVENTIONS §10), re-exported here. Depends on `base` and `signal`. See
//! `docs/RISK.md`.

mod fat_finger;
mod inventory_cap;
mod limits;
mod min_notional;
mod price_band;
mod reduce_only;
mod risk_check;
mod risk_context;
mod risk_gate;
mod verdict;

pub use fat_finger::FatFinger;
pub use inventory_cap::InventoryCap;
pub use limits::Limits;
pub use min_notional::MinNotional;
pub use price_band::PriceBand;
pub use reduce_only::ReduceOnly;
pub use risk_check::RiskCheck;
pub use risk_context::RiskContext;
pub use risk_gate::RiskGate;
pub use verdict::Verdict;
