//! The composition-root OS clock adapters wired into the live venue reader: the monotonic
//! [`MonoClock`] (Instant-backed; the Phase-1 stand-in for the engine's TSC clock, RUNTIME
//! §3) and the wall-clock [`SystemWall`] (`SystemTime`). `base` owns the seams; these
//! OS-backed impls live here because `base` is zero-I/O and only the live binaries need them.

mod mono;
mod wall;

pub(crate) use mono::*;
pub(crate) use wall::*;
