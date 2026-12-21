//! Closed-form fair value + best-level imbalance for one instrument.

use book::Book;

use super::Micro;

/// The closed-form fair-value features for one instrument, materialized once per tick from its
/// [`Book`]; `None` on a degenerate book, exactly as `book` reports it. The anchor stays `f64`:
/// rounding to a venue-valid price is the strategy's job at the intent boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fair {
    mid: Option<f64>,
    spread: Option<f64>,
    imbalance: Option<f64>,
    microprice: Option<f64>,
}

impl Fair {
    /// The closed-form set with no calibrated microprice table: the anchor is the weighted mid.
    #[must_use]
    pub fn from_book(book: &Book) -> Self {
        Self::with_micro(book, None)
    }

    /// The closed-form set anchored on the fitted microprice `M + g(I)` when `micro` has a table,
    /// else (or on a degraded book) on the weighted mid.
    #[must_use]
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

    /// Mid `M = (P_bid + P_ask)/2`. `None` unless both touches exist.
    #[must_use]
    pub fn mid(&self) -> Option<f64> {
        self.mid
    }

    /// Spread `S = P_ask − P_bid`. `None` unless both touches exist.
    #[must_use]
    pub fn spread(&self) -> Option<f64> {
        self.spread
    }

    /// Best-level imbalance `I = V_bid/(V_bid + V_ask) ∈ [0,1]`. `None` on an empty/locked
    /// touch — the `degraded` case strategies fall back to `M` for.
    #[must_use]
    pub fn imbalance(&self) -> Option<f64> {
        self.imbalance
    }

    /// The microprice anchor `P_micro` quotes center on (`M + g(I)`, or `P_wmid` uncalibrated).
    #[must_use]
    pub fn microprice(&self) -> Option<f64> {
        self.microprice
    }

    /// Whether there is no usable best-level imbalance, so consumers fall back to `M`.
    #[must_use]
    pub fn degraded(&self) -> bool {
        self.imbalance().is_none()
    }
}
