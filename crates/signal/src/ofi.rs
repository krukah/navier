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
    let (pp, pq) = (p.price(), p.qty().mantissa() as i128);
    let (cp, cq) = (c.price(), c.qty().mantissa() as i128);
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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    const ALL: u64 = u64::MAX;

    #[test]
    fn seed_contributes_zero_then_sums_in_event_order() {
        let mut ofi = Ofi::new();
        ofi.update(
            Some(lvl(100.0, 5.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(1),
        ); // seed → 0
        assert!((ofi.ofi(MonoInstant::new(1), ALL) - 0.0).abs() <= 1e-9);

        // Bid size +3 at the same price; ask unchanged ⇒ e = +3.
        ofi.update(
            Some(lvl(100.0, 8.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);

        // Best ask moves down 101→100.5 ⇒ new supply −q^a = −4; bid unchanged ⇒ e = −4.
        ofi.update(
            Some(lvl(100.0, 8.0)),
            Some(lvl(100.5, 4.0)),
            MonoInstant::new(3),
        );
        assert!((ofi.ofi(MonoInstant::new(3), ALL) - (-1.0)).abs() <= 1e-9); // 3 − 4

        // Best bid moves down 100→99 ⇒ demand pulled −q^b⁻ = −8; ask unchanged ⇒ e = −8.
        ofi.update(
            Some(lvl(99.0, 6.0)),
            Some(lvl(100.5, 4.0)),
            MonoInstant::new(4),
        );
        assert!((ofi.ofi(MonoInstant::new(4), ALL) - (-9.0)).abs() <= 1e-9); // −1 − 8
    }

    #[test]
    fn ask_up_move_pulls_supply_with_positive_sign() {
        let mut ofi = Ofi::new();
        ofi.update(
            Some(lvl(100.0, 5.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(1),
        ); // seed
        // Best ask moves up 101→102 ⇒ supply pulled +q^a⁻ = +3; bid unchanged ⇒ e = +3.
        ofi.update(
            Some(lvl(100.0, 5.0)),
            Some(lvl(102.0, 7.0)),
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);
    }

    #[test]
    fn window_excludes_aged_out_contributions() {
        let mut ofi = Ofi::new();
        ofi.update(
            Some(lvl(100.0, 5.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(10),
        ); // seed → 0
        ofi.update(
            Some(lvl(100.0, 9.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(20),
        ); // +4
        ofi.update(
            Some(lvl(100.0, 11.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(40),
        ); // +2
        // Window 15ns at now=40 ⇒ cutoff 25: only the t=40 contribution survives.
        assert!((ofi.ofi(MonoInstant::new(40), 15) - 2.0).abs() <= 1e-9);
    }

    #[test]
    fn reseed_sets_prior_without_contributing_and_clears_window() {
        let mut ofi = Ofi::new();
        ofi.update(
            Some(lvl(100.0, 5.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(1),
        );
        ofi.update(
            Some(lvl(100.0, 9.0)),
            Some(lvl(101.0, 3.0)),
            MonoInstant::new(2),
        ); // +4
        ofi.reseed(Some(lvl(200.0, 1.0)), Some(lvl(201.0, 1.0)));
        // Post-reseed window is empty; the next update differences against the reseed touch.
        assert!((ofi.ofi(MonoInstant::new(3), ALL) - 0.0).abs() <= 1e-9);
        ofi.update(
            Some(lvl(200.0, 4.0)),
            Some(lvl(201.0, 1.0)),
            MonoInstant::new(4),
        ); // +3
        assert!((ofi.ofi(MonoInstant::new(4), ALL) - 3.0).abs() <= 1e-9);
    }
}
