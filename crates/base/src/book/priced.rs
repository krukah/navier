//! The shared price/size read interface over any `(price, qty)` carrier.

use crate::notional::Notional;
use crate::pxx::Pxx;
use crate::qty::Qty;

/// The one read interface over a `(price, size)` carrier — an order line ([`Exec`](crate::Exec))
/// or a book rung ([`Level`](crate::Level)) — so `notional` is defined once. A vocabulary trait,
/// not a policy seam; a carrier holding one of them (e.g. `TargetLevel`) reads through it rather
/// than implementing it until a generic consumer needs the bound.
pub trait Priced: Copy {
    /// The price.
    fn pxx(self) -> Pxx;

    /// The size.
    fn qty(self) -> Qty;

    /// The quote-currency notional `price · qty`.
    fn notional(self) -> Notional {
        Notional::of(self.pxx(), self.qty())
    }
}
