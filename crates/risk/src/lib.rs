//! `risk` — pre-trade risk.
//!
//! Checks and limits on the composed target book: position/inventory limits, notional
//! and leverage caps, drawdown and kill switches, the connectivity-loss state machine,
//! and rate-limit/open-order-cap awareness. Can clamp, scale, or veto, and trigger
//! emergency shutdown. Runs in the hot loop after composition, before OMS diffing; reads
//! `signal` for toxicity/volatility-driven defensive widening.
//!
//! Phase-3: the pre-trade gate. [`RiskGate::admit`] runs the per-level sanity checks (price
//! band vs mark, fat-finger size, min-notional, reduce-only — RISK §2) and the per-instrument
//! inventory cap (RISK §3.1) over a `base::TargetBook`, clamping/scaling/vetoing in place and
//! returning a [`Verdict`]. Limits ([`Limits`]) are injected config. It takes the position as
//! a `SignedQty` and `mark` as a `Price` from the engine, since `risk` may not depend on
//! `strategy`. Aggregate gross/net/leverage scaling (RISK §3.2–3.3) and the posture/kill
//! state machine (§5–6) land next. One type per module (CONVENTIONS §10), re-exported here.
//! Depends on `base` and `signal`. See `docs/RISK.md`.

mod limits;
mod risk_gate;
mod verdict;

pub use limits::Limits;
pub use risk_gate::RiskGate;
pub use verdict::Verdict;
