//! The client-order-id newtype.

/// Client order id — a 128-bit, navier-assigned identifier. The OMS keys believed
/// resting state by `Cloid`/`Oid` and `cancelByCloid` cancels by it (see `docs/OMS.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cloid(u128);

impl Cloid {
    /// Wrap a raw 128-bit client order id.
    #[must_use]
    pub const fn new(raw: u128) -> Self {
        Self(raw)
    }

    /// The raw 128-bit value.
    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }
}
