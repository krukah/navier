//! The coarse interaction mode of the trading screen.

/// Coarse screen mode: editing normally, or confirming a live action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Normal editing/navigation.
    #[default]
    Edit,
    /// A submit or cancel is staged, awaiting Enter/Esc.
    Confirm,
}
