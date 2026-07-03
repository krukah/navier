//! Behavior traits shared across widgets and panels.

/// Cyclic rotation over a closed set (panels, modes, enums).
pub(crate) trait Cyclic: Sized {
    /// The next variant, wrapping.
    fn next(&self) -> Self;
    /// The previous variant, wrapping.
    fn prev(&self) -> Self;
}
