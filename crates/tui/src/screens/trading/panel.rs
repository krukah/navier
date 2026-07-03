//! The focusable panels of the trading screen and the coarse interaction mode.

use crate::traits::Cyclic;

/// Which panel currently has focus. `Tab`/`BackTab` rotate through these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Panel {
    /// The order-entry form.
    #[default]
    Order,
    /// The open-positions table.
    Positions,
    /// The resting-orders table.
    Resting,
}

impl Cyclic for Panel {
    fn next(&self) -> Self {
        match self {
            Self::Order => Self::Positions,
            Self::Positions => Self::Resting,
            Self::Resting => Self::Order,
        }
    }

    fn prev(&self) -> Self {
        match self {
            Self::Order => Self::Resting,
            Self::Positions => Self::Order,
            Self::Resting => Self::Positions,
        }
    }
}

/// Coarse screen mode: editing normally, or confirming a live action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Normal editing/navigation.
    #[default]
    Edit,
    /// A submit or cancel is staged, awaiting Enter/Esc.
    Confirm,
}
