//! Best-level Order-Flow Imbalance.

use std::collections::VecDeque;

use base::{Level, MonoInstant};

use crate::units::Units;

/// Best-level Order-Flow Imbalance (Cont–Kukanov–Stoikov): net flow at the best-bid/ask
/// **queues**, not executions (that is CVD). Folds one contribution `e_n` per touch transition
/// into `history` (oldest first) and exposes `OFI_k = Σ e_n` over an injected trailing window.
/// [`MultiOfi`](crate::MultiOfi) is the depth-weighted extension.
pub struct Ofi {
    bid: Option<Level>,
    ask: Option<Level>,
    seeded: bool,
    history: VecDeque<(MonoInstant, i128)>,
}

impl Default for Ofi {
    fn default() -> Self {
        Self::new()
    }
}

impl Ofi {
    /// A fresh accumulator with no prior touch.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bid: None,
            ask: None,
            seeded: false,
            history: VecDeque::new(),
        }
    }

    /// Pre-sized to roughly `capacity` in-window contributions for steady-state buffer reuse.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            history: VecDeque::with_capacity(capacity),
            ..Self::new()
        }
    }

    /// Fold one book update: the per-event contribution `e_n = e_n^bid + e_n^ask` from the
    /// touch transition. The first update after construction or [`Ofi::reseed`] only seeds
    /// the prior touch (contributes 0), since OFI is a difference and has no prior yet.
    pub fn update(&mut self, bid: Option<Level>, ask: Option<Level>, t: MonoInstant) {
        let e_n = if self.seeded() {
            Self::contribution(self.bid(), bid, true) + Self::contribution(self.ask(), ask, false)
        } else {
            *self.seeded_mut() = true;
            0
        };
        *self.bid_mut() = bid;
        *self.ask_mut() = ask;
        self.history_mut().push_back((t, e_n));
    }

    /// `OFI_k` over the trailing window `k` (nanoseconds on the monotonic clock): the sum of
    /// contributions with event time in `(now − k, now]`. Prunes contributions that have
    /// aged out of the window.
    pub fn ofi(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        while matches!(self.history().front(), Some(&(t, _)) if t.nanos() <= cutoff) {
            self.history_mut().pop_front();
        }
        self.history().iter().map(|&(_, e)| e).sum::<i128>().units()
    }

    /// Re-seed after a gap/resync: adopt the next snapshot's touch as the new
    /// prior (the following update contributes a difference), and drop the pre-gap window.
    pub fn reseed(&mut self, bid: Option<Level>, ask: Option<Level>) {
        *self.bid_mut() = bid;
        *self.ask_mut() = ask;
        *self.seeded_mut() = true;
        self.history_mut().clear();
    }

    /// One touch transition's contribution: queue growth adds, shrinkage subtracts, the ask is
    /// mirrored. A seed or one-sided transition contributes 0, deliberately neutral, not guessed.
    fn contribution(prior: Option<Level>, cur: Option<Level>, bid: bool) -> i128 {
        let (Some(p), Some(c)) = (prior, cur) else {
            return 0;
        };
        let (pp, pq) = (p.price(), i128::from(p.qty().mantissa()));
        let (cp, cq) = (c.price(), i128::from(c.qty().mantissa()));
        let magnitude = if cp == pp {
            cq - pq // size change at the same price
        } else if (cp > pp) == bid {
            cq // touch moved aggressive → new queue (use new size)
        } else {
            -pq // touch moved away → queue pulled (use old size)
        };
        if bid { magnitude } else { -magnitude }
    }

    const fn ask(&self) -> Option<Level> {
        self.ask
    }

    fn ask_mut(&mut self) -> &mut Option<Level> {
        &mut self.ask
    }

    const fn bid(&self) -> Option<Level> {
        self.bid
    }

    fn bid_mut(&mut self) -> &mut Option<Level> {
        &mut self.bid
    }

    const fn history(&self) -> &VecDeque<(MonoInstant, i128)> {
        &self.history
    }

    fn history_mut(&mut self) -> &mut VecDeque<(MonoInstant, i128)> {
        &mut self.history
    }

    const fn seeded(&self) -> bool {
        self.seeded
    }

    fn seeded_mut(&mut self) -> &mut bool {
        &mut self.seeded
    }
}
