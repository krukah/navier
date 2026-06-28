//! Closed-form fair value + best-level imbalance for one instrument (SIGNALS §2).

use book::Book;

use super::Micro;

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
    microprice: Option<f64>,
}

impl Fair {
    /// Compute the closed-form set from a book, with no calibrated microprice table — the anchor
    /// is the weighted-mid stand-in (SIGNALS §2.3). All values reduce to `book`'s own accessors,
    /// so the definition lives in exactly one place (SIGNALS §9, "one definition per signal").
    pub fn from_book(book: &Book) -> Self {
        Self::with_micro(book, None)
    }

    /// Compute the closed-form set, anchoring on the fitted Stoikov microprice `P_micro = M + g(I)`
    /// when `micro` provides a table (SIGNALS §2.3). Falls back to the weighted-mid stand-in on a
    /// degraded book (no imbalance/mid) or when no table is calibrated — never panics (§9.1).
    pub fn with_micro(book: &Book, micro: Option<&Micro>) -> Self {
        let mid = book.mid();
        let imbalance = book.imbalance();
        let microprice = match (micro, mid, imbalance) {
            (Some(m), Some(mid), Some(i)) => m.adjust(i).map(|g| mid + g),
            _ => None,
        }
        .or_else(|| book.weighted_mid());
        Self {
            mid,
            spread: book.spread(),
            imbalance,
            microprice,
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

    /// The microprice anchor `P_micro` strategies center quotes on (SIGNALS §2.3). With a
    /// calibrated `g(I)` table it is the fitted Stoikov estimator `M + g(I)`; absent calibration
    /// (or on a degraded book) it falls back to the documented stand-in `P_micro := P_wmid`.
    pub fn microprice(&self) -> Option<f64> {
        self.microprice
    }

    /// Whether the book is degraded — no usable best-level imbalance, so there is no
    /// closed-form anchor and consumers fall back to `M` (SIGNALS §2.1, §9.1).
    pub fn degraded(&self) -> bool {
        self.imbalance().is_none()
    }
}
