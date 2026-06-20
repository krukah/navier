//! The mandatory pre-trade gate — a fold over composable checks (RISK §1–3).

use base::*;

use crate::checks::FatFinger;
use crate::checks::InventoryCap;
use crate::checks::MinNotional;
use crate::checks::PriceBand;
use crate::checks::ReduceOnly;
use crate::limits::Limits;
use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// The mandatory pre-trade gate between strategy composition and the OMS (RISK §1): every
/// level of the composed target book passes through it, nothing bypasses it. It is a **fold
/// over a pipeline of [`RiskCheck`]s** — the default pipeline is price-band → fat-finger →
/// reduce-only → inventory-cap → min-notional (RISK §2–3), applied to each side in order, and
/// a new check (drawdown, leverage, toxicity widening) is added by extending the pipeline, not
/// by editing the gate. Returns the most severe [`Verdict`] any check applied.
///
/// Pure and deterministic: same `(target, position, mark, limits)` → same result (RISK §1).
/// Position is a plain [`SignedQty`] and `mark` a [`Pxx`] (supplied by the engine) since
/// `risk` depends only on `base` + `signal`. Aggregate gross/net/leverage scaling
/// (§3.2–3.3) and the posture/kill state machine (§5–6) land as their own checks/steps.
pub struct RiskGate {
    checks: Vec<Box<dyn RiskCheck + Send>>,
}

impl Default for RiskGate {
    fn default() -> Self {
        Self::new(vec![
            Box::new(PriceBand),
            Box::new(FatFinger),
            Box::new(ReduceOnly),
            Box::new(InventoryCap),
            Box::new(MinNotional),
        ])
    }
}

impl RiskGate {
    /// A gate running `checks` in order (per side). Use [`RiskGate::default`] for the standard
    /// pipeline.
    pub fn new(checks: Vec<Box<dyn RiskCheck + Send>>) -> Self {
        Self { checks }
    }

    /// Gate one instrument's composed target book against `limits`, given current signed
    /// `position` and venue `mark`. Mutates `target` in place; returns the book's verdict.
    pub fn admit(
        &self,
        target: &mut TargetBook,
        position: SignedQty,
        mark: Pxx,
        limits: &Limits,
    ) -> Verdict {
        let ctx = RiskContext::new(position, mark, *limits);
        let mut bids = target.bids().to_vec();
        let mut asks = target.asks().to_vec();
        let mut verdict = Verdict::Passed;
        for check in &self.checks {
            verdict.bump(check.check(&mut bids, Side::Bid, &ctx));
            verdict.bump(check.check(&mut asks, Side::Ask, &ctx));
        }
        *target = TargetBook::new(bids, asks);
        verdict
    }
}
