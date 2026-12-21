use base::*;

use crate::{Limits, RiskGate, Verdict};

/// Literal builders and a one-call gate pass for the risk tests.
pub(crate) struct Fixture;

impl Fixture {
    /// A price from a literal, parsed exactly.
    pub(crate) fn px(v: f64) -> Pxx {
        Pxx::from_decimal_str(&v.to_string()).unwrap()
    }

    /// A size from a literal, parsed exactly.
    pub(crate) fn qty(v: f64) -> Qty {
        Qty::from_decimal_str(&v.to_string()).unwrap()
    }

    /// A USD notional from a literal.
    pub(crate) fn usd(v: f64) -> Notional {
        Notional::of(Self::px(v), Self::qty(1.0))
    }

    /// A target level.
    pub(crate) fn level(price: f64, size: f64, reduce_only: bool) -> TargetLevel {
        TargetLevel::new(Self::px(price), Self::qty(size), reduce_only)
    }

    /// ±1% band, ≤10 lots/level, ≤$100k/level, hard |q| cap 5.
    pub(crate) fn limits() -> Limits {
        Limits::new(100, Self::qty(10.0), Self::usd(100_000.0), Self::qty(5.0))
    }

    /// Gate a book at mark 100 under the default limits.
    pub(crate) fn admit(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>, position: SignedQty) -> (TargetBook, Verdict) {
        let mut book = TargetBook::new(bids, asks);
        let verdict = RiskGate::default().admit(&mut book, position, Self::px(100.0), &Self::limits());
        (book, verdict)
    }
}
