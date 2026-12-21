//! The injectable wall-clock source, used only at the edges.

use crate::time::WallMs;

/// Wall-clock source, used only at the edges.
pub trait WallClock {
    /// The current Unix epoch time in milliseconds.
    fn now_unix_ms(&self) -> WallMs;
}
