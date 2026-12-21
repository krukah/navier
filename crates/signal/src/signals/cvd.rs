//! Cumulative volume delta / signed trade-flow (SIGNALS §5.1).

use std::collections::VecDeque;

use base::{MonoInstant, Qty, SCALE_DECIMALS, Side};

/// Convert a signed size mantissa to units (SIGNALS exposes flow as `f64`; the sum itself is
/// the exact integer `total`, so there is no reduction-order drift — §9.1).
fn units(mantissa: i128) -> f64 {
    mantissa as f64 / 10f64.powi(SCALE_DECIMALS as i32)
}

/// Signed executed trade-flow for one instrument (SIGNALS §5.1):
///
/// ```text
/// CVD_t  = Σ_{trades ≤ t}  aggressor · size      (aggressor = +1 buy-initiated, −1 sell-initiated)
/// flow_w = CVD_t − CVD_{t−w}                       (signed flow over a trailing window w)
/// ```
///
/// The sum runs in strict trade (event) order; `total` is kept as an exact fixed-point
/// integer so live, sim, and research agree exactly (SIGNALS §9.1). The aggressor side is
/// resolved upstream — the venue field if it is confirmed to denote the aggressor, else the
/// pinned tick-rule fallback (SIGNALS §5.2) — and handed in here already classified.
///
/// `flow` is windowed over the monotonic engine clock; the window `w` is an injected
/// calibration parameter (SIGNALS Open questions), never baked in.
pub struct CVD {
    total: i128,
    // (event time, cumulative total after the event), oldest first. Bounds memory to the
    // window: `flow` prunes everything before the newest sample at or before the cutoff.
    history: VecDeque<(MonoInstant, i128)>,
}

impl Default for CVD {
    fn default() -> Self {
        Self::new()
    }
}

impl CVD {
    /// A fresh accumulator at `CVD = 0`.
    pub fn new() -> Self {
        Self {
            total: 0,
            history: VecDeque::new(),
        }
    }

    /// An accumulator pre-sized to hold roughly `capacity` in-window samples, so steady-state
    /// folding reuses the backing buffer (CONVENTIONS §1).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            total: 0,
            history: VecDeque::with_capacity(capacity),
        }
    }

    /// Fold one trade in event order: add `+size` for a buy-initiated (`Bid`) aggressor,
    /// `−size` for a sell-initiated (`Ask`) one.
    pub fn update(&mut self, aggressor: Side, size: Qty, t: MonoInstant) {
        let signed = i128::from(size.mantissa());
        self.total += if aggressor.is_buy() { signed } else { -signed };
        self.history.push_back((t, self.total));
    }

    /// Cumulative `CVD_t`.
    pub fn cvd(&self) -> f64 {
        units(self.total)
    }

    /// Signed flow `flow_w = CVD_now − CVD_{now−w}` over the trailing window `w` (nanoseconds
    /// on the monotonic clock). Prunes samples no longer needed as the baseline.
    pub fn flow(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        // Drop any sample whose successor is still at/before the cutoff: only the newest
        // such sample is needed as the `CVD_{now−w}` baseline.
        while self.history.len() >= 2 && self.history[1].0.nanos() <= cutoff {
            self.history.pop_front();
        }
        let baseline = match self.history.front() {
            Some(&(t, total)) if t.nanos() <= cutoff => total,
            _ => 0,
        };
        units(self.total - baseline)
    }

    /// Re-seed after a gap/resync (SIGNALS §9.1): the cumulative value carries forward, but
    /// in-window history before the gap is dropped so `flow` does not span the blind window.
    pub fn reseed(&mut self) {
        self.history.clear();
    }
}
