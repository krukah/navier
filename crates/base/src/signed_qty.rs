//! Signed inventory: a magnitude paired with a side.

use crate::qty::Qty;
use crate::side::Side;

/// A signed quantity: a [`Qty`] magnitude paired with a [`Side`], used for inventory
/// `q` and `target_inventory`. [`Side::Bid`] is positive (long), [`Side::Ask`] negative
/// (short); zero is represented with magnitude zero and an arbitrary side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignedQty(i64);

impl SignedQty {
    /// A signed quantity from a side and a magnitude.
    pub fn new(side: Side, magnitude: Qty) -> Self {
        let m = magnitude.mantissa();
        SignedQty(if side.is_buy() { m } else { -m })
    }

    /// Zero net inventory.
    pub const fn zero() -> Self {
        SignedQty(0)
    }

    /// Construct directly from a signed mantissa (scaled like [`Qty`]).
    pub const fn from_mantissa(mantissa: i64) -> Self {
        SignedQty(mantissa)
    }

    /// The raw signed mantissa.
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// The side this exposure leans to, or `None` when flat.
    pub fn side(self) -> Option<Side> {
        match self.mantissa().signum() {
            1 => Some(Side::Bid),
            -1 => Some(Side::Ask),
            _ => None,
        }
    }

    /// The unsigned magnitude as a [`Qty`].
    pub fn magnitude(self) -> Qty {
        Qty::from_mantissa(self.mantissa().abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_follows_side() {
        let long = SignedQty::new(Side::Bid, Qty::from_mantissa(500));
        let short = SignedQty::new(Side::Ask, Qty::from_mantissa(500));
        assert_eq!(long.mantissa(), 500);
        assert_eq!(short.mantissa(), -500);
        assert_eq!(long.side(), Some(Side::Bid));
        assert_eq!(short.side(), Some(Side::Ask));
        assert_eq!(SignedQty::zero().side(), None);
    }
}
