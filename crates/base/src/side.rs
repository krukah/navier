//! Order direction.

/// Which side of the book. An enum, never a `bool` or a sign-carrying integer at API
/// boundaries (CONVENTIONS §1). Maps to the order-wire `b` (isBuy) field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// Buy side / bid.
    Bid,
    /// Sell side / ask.
    Ask,
}

impl Side {
    /// `true` for [`Side::Bid`] — the order-wire `b` field.
    pub fn is_buy(self) -> bool {
        matches!(self, Side::Bid)
    }

    /// The opposing side.
    pub fn opposite(self) -> Side {
        match self {
            Side::Bid => Side::Ask,
            Side::Ask => Side::Bid,
        }
    }

    /// Position-direction sign: `+1.0` for [`Side::Bid`] (long), `−1.0` for [`Side::Ask`] (short).
    /// For margin/PnL math off the order path (CONVENTIONS §5.2).
    pub fn sign(self) -> f64 {
        match self {
            Side::Bid => 1.0,
            Side::Ask => -1.0,
        }
    }
}
