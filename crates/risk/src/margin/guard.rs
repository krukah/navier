//! The account-global liquidation guard (RISK §3.3).

use crate::posture::Posture;

use super::account::AccountMargin;
use super::policy::{MarginBands, MarginPolicy};

/// The account-level guard that throttles quoting *before* the venue's liquidation wall: it reads
/// the once-per-tick [`AccountMargin`] summary and escalates the trading [`Posture`]
/// (widen → halt-new-risk → kill) per its [`MarginPolicy`]. Distinct from the per-instrument
/// [`RiskGate`](crate::RiskGate) — cross-margin liquidation is account-global (RISK §3.3).
///
/// Generic over the policy (default [`MarginBands`]) so the engine stays generic over the seam
/// without naming the default impl (CONVENTIONS §11).
#[derive(Clone, Copy, Debug, Default)]
pub struct MarginGuard<P = MarginBands> {
    policy: P,
}

impl<P: MarginPolicy> MarginGuard<P> {
    /// A guard over an explicit policy.
    pub fn new(policy: P) -> Self {
        Self { policy }
    }

    /// The posture this margin health warrants on its own.
    pub fn assess(&self, margin: AccountMargin) -> Posture {
        self.policy.assess(margin)
    }

    /// Escalate `posture` by the margin health — never downgrades (postures are severity-ordered),
    /// so it composes with the connectivity/kill state machine via `max`.
    pub fn escalate(&self, posture: Posture, margin: AccountMargin) -> Posture {
        posture.max(self.policy.assess(margin))
    }
}
