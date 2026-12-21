//! The mandatory pre-trade gate — a fold over composable checks.

use base::*;

use crate::check::RiskCheck;
use crate::checks::FatFinger;
use crate::checks::InventoryCap;
use crate::checks::MinNotional;
use crate::checks::PriceBand;
use crate::checks::ReduceOnly;
use crate::context::RiskContext;
use crate::limits::Limits;
use crate::verdict::Verdict;

/// The mandatory pre-trade gate between strategy composition and the OMS, which nothing bypasses:
/// a pure, deterministic fold over a pipeline of [`RiskCheck`]s applied to each side in order
/// (default: price-band → fat-finger → reduce-only → inventory-cap → min-notional). A new check is
/// added by extending the pipeline, not editing the gate.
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
    /// A gate running `checks` in order (per side); [`RiskGate::default`] is the standard pipeline.
    #[must_use]
    pub fn new(checks: Vec<Box<dyn RiskCheck + Send>>) -> Self {
        Self { checks }
    }

    /// Gate one instrument's composed target book against `limits`, given current signed
    /// `position` and venue `mark`. Mutates `target` in place; returns the book's verdict.
    pub fn admit(&self, target: &mut TargetBook, position: SignedQty, mark: Pxx, limits: &Limits) -> Verdict {
        let ctx = RiskContext::new(position, mark, *limits);
        let mut bids = target.bids().to_vec();
        let mut asks = target.asks().to_vec();
        let mut verdict = Verdict::Passed;
        for check in self.checks() {
            verdict.bump(check.check(&mut bids, Side::Bid, &ctx));
            verdict.bump(check.check(&mut asks, Side::Ask, &ctx));
        }
        *target = TargetBook::new(bids, asks);
        verdict
    }

    fn checks(&self) -> &[Box<dyn RiskCheck + Send>] {
        self.checks.as_slice()
    }
}
