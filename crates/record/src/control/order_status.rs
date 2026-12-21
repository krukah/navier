//! Lifecycle state of one of our orders, as seen on `orderUpdates`.

/// Lifecycle state of one of our orders, as seen on `orderUpdates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderStatus {
    /// Acknowledged and resting.
    Resting,
    /// Fully filled.
    Filled,
    /// Canceled (by us or the venue).
    Canceled,
    /// Rejected on submission.
    Rejected,
}

impl OrderStatus {
    /// The on-disk code.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            OrderStatus::Resting => 0,
            OrderStatus::Filled => 1,
            OrderStatus::Canceled => 2,
            OrderStatus::Rejected => 3,
        }
    }

    /// Decode from the on-disk code.
    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(OrderStatus::Resting),
            1 => Some(OrderStatus::Filled),
            2 => Some(OrderStatus::Canceled),
            3 => Some(OrderStatus::Rejected),
            _ => None,
        }
    }
}
