//! The margin-posture policy seam: how cross-margin health maps to a trading posture.

use crate::posture::Posture;

use super::account::AccountMargin;

/// Maps an [`AccountMargin`] summary to the [`Posture`] it warrants — the policy behind the
/// [`MarginGuard`](crate::MarginGuard), swappable (fixed bands today; vol-scaled or tier-aware
/// later) without touching the guard or the engine.
pub trait MarginPolicy {
    /// The posture this margin health alone warrants.
    fn assess(&self, margin: AccountMargin) -> Posture;
}

/// Escalate by maintenance-margin ratio (`maintenance / account_value`, liquidation at `1.0`) to
/// widen, halt or kill at each threshold. Thresholds must satisfy `widen ≤ halt ≤ kill < 1`, so
/// escalation happens *before* the venue wall.
#[derive(Clone, Copy, Debug)]
pub struct MarginBands {
    widen: f64,
    halt: f64,
    kill: f64,
}

impl MarginBands {
    /// Bands at the given maintenance-ratio thresholds.
    #[must_use]
    pub fn new(widen: f64, halt: f64, kill: f64) -> Self {
        Self { widen, halt, kill }
    }

    const fn halt(self) -> f64 {
        self.halt
    }

    const fn kill(self) -> f64 {
        self.kill
    }

    const fn widen(self) -> f64 {
        self.widen
    }
}

impl Default for MarginBands {
    /// Conservative defaults well inside the wall: widen at half the account in maintenance, halt at
    /// 0.7, kill at 0.85. Specified, not measured: recalibrate against live behavior.
    fn default() -> Self {
        Self::new(0.5, 0.7, 0.85)
    }
}

impl MarginPolicy for MarginBands {
    fn assess(&self, margin: AccountMargin) -> Posture {
        let r = margin.ratio();
        if r >= self.kill() {
            Posture::Kill
        } else if r >= self.halt() {
            Posture::Halt
        } else if r >= self.widen() {
            Posture::Widen
        } else {
            Posture::Normal
        }
    }
}
