//! Best-level Order-Flow Imbalance (SIGNALS §4.1).

use std::collections::VecDeque;

use base::{Level, MonoInstant, SCALE_DECIMALS};

fn units(mantissa: i128) -> f64 {
    mantissa as f64 / 10f64.powi(SCALE_DECIMALS as i32)
}

/// Best-level OFI contribution from one touch transition `(prior → cur)` (SIGNALS §4.1):
/// queue increments add, decrements subtract; the ask is symmetric with opposite sign. A
/// seed or one-sided transition (a missing touch on either end) contributes 0 — the
/// degraded case is handled by the book's `degraded` flag, and OFI's None-touch behavior is
/// deliberately neutral rather than guessed (SIGNALS §9.1; the multi-level reallocation of
/// §4.2–4.3 is deferred to its pinned reference impl).
fn contribution(prior: Option<Level>, cur: Option<Level>, bid: bool) -> i128 {
    let (Some(p), Some(c)) = (prior, cur) else {
        return 0;
    };
    let (pp, pq) = (p.price(), i128::from(p.qty().mantissa()));
    let (cp, cq) = (c.price(), i128::from(c.qty().mantissa()));
    let magnitude = if cp == pp {
        cq - pq // size change at the same price
    } else if (cp > pp) == bid {
        cq // touch moved in the aggressive direction → new queue (use new size)
    } else {
        -pq // touch moved away → queue pulled (use old size)
    };
    // The bid contributes with its natural sign; the ask is mirrored (SIGNALS §4.1).
    if bid { magnitude } else { -magnitude }
}

/// Best-level Order-Flow Imbalance (Cont–Kukanov–Stoikov, SIGNALS §4.1): net flow at the
/// best-bid/ask **queues** (not executions — that is CVD, §5). It folds one contribution per
/// touch transition and exposes `OFI_k = Σ_{n in window k} e_n` over a trailing window.
///
/// Best-level only (`L = 1`) — the multi-level depth-weighted aggregation (§4.3) and its
/// queue-reallocation rule (§4.2) are an open item (SIGNALS Open questions: "needs a precise
/// reference implementation shared by `book` and the Python fold before going live") and are
/// not implemented here. The window `k` is an injected parameter, never baked in.
pub struct Ofi {
    bid: Option<Level>,
    ask: Option<Level>,
    seeded: bool,
    // (event time, e_n contribution), oldest first.
    history: VecDeque<(MonoInstant, i128)>,
}

impl Default for Ofi {
    fn default() -> Self {
        Self::new()
    }
}

impl Ofi {
    /// A fresh accumulator with no prior touch.
    pub fn new() -> Self {
        Self {
            bid: None,
            ask: None,
            seeded: false,
            history: VecDeque::new(),
        }
    }

    /// Pre-sized to roughly `capacity` in-window contributions for steady-state buffer reuse.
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
        let e_n = if self.seeded {
            contribution(self.bid, bid, true) + contribution(self.ask, ask, false)
        } else {
            self.seeded = true;
            0
        };
        self.bid = bid;
        self.ask = ask;
        self.history.push_back((t, e_n));
    }

    /// `OFI_k` over the trailing window `k` (nanoseconds on the monotonic clock): the sum of
    /// contributions with event time in `(now − k, now]`. Prunes contributions that have
    /// aged out of the window.
    pub fn ofi(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        while matches!(self.history.front(), Some(&(t, _)) if t.nanos() <= cutoff) {
            self.history.pop_front();
        }
        units(self.history.iter().map(|&(_, e)| e).sum())
    }

    /// Re-seed after a gap/resync (SIGNALS §9.1): adopt the next snapshot's touch as the new
    /// prior (the following update contributes a difference), and drop the pre-gap window.
    pub fn reseed(&mut self, bid: Option<Level>, ask: Option<Level>) {
        self.bid = bid;
        self.ask = ask;
        self.seeded = true;
        self.history.clear();
    }
}
