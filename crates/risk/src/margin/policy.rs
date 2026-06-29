//! The margin-posture policy seam (RISK §3.3): how cross-margin health maps to a trading posture.

use crate::posture::Posture;

use super::account::AccountMargin;

/// Maps an [`AccountMargin`] summary to the [`Posture`] it warrants — the policy behind the
/// [`MarginGuard`](crate::MarginGuard). A trait so the escalation curve is swappable (a fixed-band
/// rule today; a vol-scaled or tier-aware one later) without touching the guard or the engine
/// (CONVENTIONS §11).
pub trait MarginPolicy {
    /// The posture this margin health alone warrants (before composing with other postures).
    fn assess(&self, margin: AccountMargin) -> Posture;
}

/// Escalate by maintenance-margin ratio (`maintenance / account_value`, liquidation at `1.0`):
/// at/above `widen` defensively widen, at/above `halt` stop adding risk, at/above `kill` emergency
/// cancel. Thresholds are fractions of account value and must satisfy `widen ≤ halt ≤ kill < 1`
/// (each strictly inside the venue wall so we escalate *before* it).
#[derive(Clone, Copy, Debug)]
pub struct MarginBands {
    widen: f64,
    halt: f64,
    kill: f64,
}

impl MarginBands {
    /// Bands at the given maintenance-ratio thresholds.
    pub fn new(widen: f64, halt: f64, kill: f64) -> Self {
        Self { widen, halt, kill }
    }
}

impl Default for MarginBands {
    /// Conservative defaults well inside the wall: widen at half the account in maintenance, halt at
    /// 0.7, kill at 0.85. Recalibrate against live behavior (RISK §3.3 is spec, not measured).
    fn default() -> Self {
        Self::new(0.5, 0.7, 0.85)
    }
}

impl MarginPolicy for MarginBands {
    fn assess(&self, margin: AccountMargin) -> Posture {
        let r = margin.ratio();
        if r >= self.kill {
            Posture::Kill
        } else if r >= self.halt {
            Posture::Halt
        } else if r >= self.widen {
            Posture::Widen
        } else {
            Posture::Normal
        }
    }
}
