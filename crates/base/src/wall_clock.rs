//! The injectable wall-clock source, used only at the edges.

use crate::wall_ms::WallMs;

/// Wall-clock source, used only at the edges (CONVENTIONS §3).
pub trait WallClock {
    /// The current Unix epoch time in milliseconds.
    fn now_unix_ms(&self) -> WallMs;
}
