//! Closed-form fair value + best-level imbalance for one instrument (SIGNALS §2).

use book::Book;

/// The closed-form fair-value features for one instrument, materialized once per tick from
/// its [`Book`] (SIGNALS §2). Every value is `f64` and `None` on a degenerate book, exactly
/// as `book` reports it — one Rust definition shared by live, `sim` replay, and the `research`
/// crate, so every consumer sees the same function of the same book (ADR-0003).
///
/// The anchor is exposed as `f64`; rounding it to a venue-valid `Price` is the strategy's
/// job at the intent boundary (`Instrument::price`, CONVENTIONS §1), never the substrate's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fair {
    mid: Option<f64>,
    spread: Option<f64>,
    imbalance: Option<f64>,
    weighted_mid: Option<f64>,
}

impl Fair {
    /// Compute the closed-form set from a book. All values reduce to `book`'s own accessors,
    /// so the definition lives in exactly one place (SIGNALS §9, "one definition per signal").
    pub fn from_book(book: &Book) -> Self {
        Self {
            mid: book.mid(),
            spread: book.spread(),
            imbalance: book.imbalance(),
            weighted_mid: book.weighted_mid(),
        }
    }

    /// Mid `M = (P_bid + P_ask)/2`. `None` unless both touches exist (SIGNALS §2.1).
    pub fn mid(&self) -> Option<f64> {
        self.mid
    }

    /// Spread `S = P_ask − P_bid`. `None` unless both touches exist (SIGNALS §2.1).
    pub fn spread(&self) -> Option<f64> {
        self.spread
    }

    /// Best-level imbalance `I = V_bid/(V_bid + V_ask) ∈ [0,1]`. `None` on an empty/locked
    /// touch — the `degraded` case strategies fall back to `M` for (SIGNALS §2.1, §9.1).
    pub fn imbalance(&self) -> Option<f64> {
        self.imbalance
    }

    /// The best-level weighted-mid identity `P_wmid = I·P_ask + (1−I)·P_bid` (SIGNALS §2.2).
    /// The analytic baseline, exposed for research comparison against `P_micro`.
    pub fn weighted_mid(&self) -> Option<f64> {
        self.weighted_mid
    }

    /// The microprice anchor `P_micro` strategies center quotes on (SIGNALS §2.3). Until the
    /// empirical `g(I,S)` estimator is calibrated in research, the substrate serves the
    /// documented stand-in `P_micro := P_wmid`, so this equals [`Fair::weighted_mid`] today.
    pub fn microprice(&self) -> Option<f64> {
        self.weighted_mid
    }

    /// Whether the book is degraded — no usable best-level imbalance, so there is no
    /// closed-form anchor and consumers fall back to `M` (SIGNALS §2.1, §9.1).
    pub fn degraded(&self) -> bool {
        self.imbalance().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Level, Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    // The golden vector (SIGNALS §9.2): the same touch as the committed cross-language
    // fixture (research/fixtures/reference.journal) — best bid 100.0×3, ask 100.5×2 — so the
    // Rust closed-form set and the Python reader agree on hand-checked numbers.
    fn golden() -> Book {
        let mut book = Book::new();
        book.apply_snapshot(
            &[lvl(100.0, 3.0), lvl(99.5, 5.0)],
            &[lvl(100.5, 2.0), lvl(101.0, 4.0)],
        );
        book
    }

    #[test]
    fn closed_form_matches_the_hand_checked_golden_vector() {
        let fair = Fair::from_book(&golden());
        assert_eq!(fair.mid(), Some(100.25));
        assert_eq!(fair.spread(), Some(0.5));
        assert_eq!(fair.imbalance(), Some(0.6)); // 3 / (3 + 2)
        assert_eq!(fair.weighted_mid(), Some(100.3)); // 0.6·100.5 + 0.4·100.0
        assert_eq!(fair.microprice(), fair.weighted_mid()); // P_micro := P_wmid stand-in
        assert!(!fair.degraded());
    }

    #[test]
    fn empty_book_is_degraded_with_no_fair_value() {
        let fair = Fair::from_book(&Book::new());
        assert_eq!(fair.mid(), None);
        assert_eq!(fair.imbalance(), None);
        assert_eq!(fair.microprice(), None);
        assert!(fair.degraded());
    }

    #[test]
    fn locked_touch_has_mid_but_no_imbalance_anchor() {
        // Zero resting size on both touches: mid/spread defined, imbalance undefined.
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 0.0)], &[lvl(101.0, 0.0)]);
        let fair = Fair::from_book(&book);
        assert_eq!(fair.mid(), Some(100.5));
        assert_eq!(fair.imbalance(), None);
        assert_eq!(fair.microprice(), None);
        assert!(fair.degraded());
    }
}
