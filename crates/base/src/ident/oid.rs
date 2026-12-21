//! The venue-order-id newtype.

/// Venue-assigned order id. Authoritative once the venue acknowledges an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Oid(u64);

impl Oid {
    /// Wrap a raw venue order id.
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw venue order id.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}
