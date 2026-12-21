//! The order form's fields, in tab order.

/// Which field currently holds the cursor. Order defines the tab sequence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FormField {
    /// The instrument (select over the universe).
    #[default]
    Coin,
    /// Buy or sell (select).
    Side,
    /// Limit price (text).
    Price,
    /// Order size (text).
    Size,
    /// Time-in-force (select).
    Tif,
    /// Reduce-only toggle (select).
    ReduceOnly,
}

impl FormField {
    /// The next field in tab order, wrapping.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Coin => Self::Side,
            Self::Side => Self::Price,
            Self::Price => Self::Size,
            Self::Size => Self::Tif,
            Self::Tif => Self::ReduceOnly,
            Self::ReduceOnly => Self::Coin,
        }
    }

    /// The previous field in tab order, wrapping.
    pub(crate) fn previous(self) -> Self {
        match self {
            Self::Coin => Self::ReduceOnly,
            Self::Side => Self::Coin,
            Self::Price => Self::Side,
            Self::Size => Self::Price,
            Self::Tif => Self::Size,
            Self::ReduceOnly => Self::Tif,
        }
    }
}
