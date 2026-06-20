//! Injectable time: the monotonic [`Clock`]/[`MonoInstant`] read on the hot path and the
//! edge-only [`WallClock`]/[`WallMs`], plus the test/sim [`ManualClock`] (CONVENTIONS §3).

mod clock;
mod manual;
mod mono;
mod wall;
mod wall_ms;

pub use clock::*;
pub use manual::*;
pub use mono::*;
pub use wall::*;
pub use wall_ms::*;
