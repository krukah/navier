//! The shared price/size read interface over any `(price, qty)` carrier.

use crate::notional::Notional;
use crate::price::Price;
use crate::qty::Qty;

/// The one read interface over a `(price, size)` carrier — an order line ([`Exec`](crate::Exec))
/// or a book rung ([`Level`](crate::Level)). `notional` (`price · qty`) is defined once, here, so
/// neither carrier restates the formula. A vocabulary trait, not a policy seam: it unifies how
/// price and size are read, it does not swap behavior. Implemented by the two leaves; a carrier
/// that holds one of them (e.g. `TargetLevel`) reads through it rather than implementing it, until
/// a generic consumer needs the bound.
pub trait Priced: Copy {
    /// The price.
    fn price(self) -> Price;

    /// The size.
    fn qty(self) -> Qty;

    /// The quote-currency notional `price · qty`.
    fn notional(self) -> Notional {
        Notional::of(self.price(), self.qty())
    }
}
