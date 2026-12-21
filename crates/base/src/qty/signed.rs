//! Signed inventory: a magnitude paired with a side.

use crate::fixed::Mantissa;
use crate::qty::Qty;
use crate::side::Side;

/// A signed quantity (inventory `q`, `target_inventory`): [`Side::Bid`] is positive (long),
/// [`Side::Ask`] negative (short).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignedQty(i64);

impl SignedQty {
    /// A signed quantity from a side and a magnitude.
    #[must_use]
    pub fn new(side: Side, magnitude: Qty) -> Self {
        let m = magnitude.mantissa();
        SignedQty(if side.is_buy() { m } else { -m })
    }

    /// Zero net inventory.
    #[must_use]
    pub const fn zero() -> Self {
        SignedQty(0)
    }

    /// Construct directly from a signed mantissa (scaled like [`Qty`]).
    #[must_use]
    pub const fn from_mantissa(mantissa: i64) -> Self {
        SignedQty(mantissa)
    }

    /// The raw signed mantissa.
    #[must_use]
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// The side this exposure leans to, or `None` when flat.
    #[must_use]
    pub fn side(self) -> Option<Side> {
        match self.mantissa().signum() {
            1 => Some(Side::Bid),
            -1 => Some(Side::Ask),
            _ => None,
        }
    }

    /// The unsigned magnitude as a [`Qty`].
    #[must_use]
    pub fn magnitude(self) -> Qty {
        Qty::from_mantissa(self.mantissa().abs())
    }

    /// Lossy conversion to `f64`, for signal/strategy math and display only — never the order path.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        Mantissa::new(self.mantissa()).as_f64()
    }
}
