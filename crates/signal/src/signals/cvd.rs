//! Cumulative volume delta / signed trade-flow.

use std::collections::VecDeque;

use base::{MonoInstant, Qty, Side};

use crate::units::Units;

/// Signed executed trade-flow: `CVD_t = Σ aggressor · size` and `flow_w = CVD_t − CVD_{t−w}`.
/// `total` is an exact fixed-point integer folded in trade order, so live, sim, and research
/// agree exactly. The aggressor arrives already classified; the window `w` is injected.
/// `history` holds `(event time, total after it)`, pruned to the window by `flow`.
pub struct CVD {
    total: i128,
    history: VecDeque<(MonoInstant, i128)>,
}

impl Default for CVD {
    fn default() -> Self {
        Self::new()
    }
}

impl CVD {
    /// A fresh accumulator at `CVD = 0`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            total: 0,
            history: VecDeque::new(),
        }
    }

    /// An accumulator pre-sized to hold roughly `capacity` in-window samples, so steady-state
    /// folding reuses the backing buffer.
    #[must_use]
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
        *self.total_mut() += if aggressor.is_buy() { signed } else { -signed };
        let total = self.total();
        self.history_mut().push_back((t, total));
    }

    /// Cumulative `CVD_t`.
    #[must_use]
    pub fn cvd(&self) -> f64 {
        self.total.units()
    }

    /// Signed flow `flow_w = CVD_now − CVD_{now−w}` over the trailing window `w` (nanoseconds
    /// on the monotonic clock). Prunes samples no longer needed as the baseline.
    pub fn flow(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        // Drop any sample whose successor is still at/before the cutoff: only the newest
        // such sample is needed as the `CVD_{now−w}` baseline.
        while self.history().len() >= 2 && self.history()[1].0.nanos() <= cutoff {
            self.history_mut().pop_front();
        }
        let baseline = match self.history().front() {
            Some(&(t, total)) if t.nanos() <= cutoff => total,
            _ => 0,
        };
        (self.total() - baseline).units()
    }

    /// Re-seed after a gap/resync: the cumulative value carries forward, but
    /// in-window history before the gap is dropped so `flow` does not span the blind window.
    pub fn reseed(&mut self) {
        self.history_mut().clear();
    }

    const fn history(&self) -> &VecDeque<(MonoInstant, i128)> {
        &self.history
    }

    fn history_mut(&mut self) -> &mut VecDeque<(MonoInstant, i128)> {
        &mut self.history
    }

    const fn total(&self) -> i128 {
        self.total
    }

    fn total_mut(&mut self) -> &mut i128 {
        &mut self.total
    }
}
