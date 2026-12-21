//! The OS-backed clock adapters wired into the live venue reader: the monotonic [`MonoClock`] and
//! the wall-clock [`SystemWall`]. `base` owns the seams but is zero-I/O, so the impls live here.

mod mono;
mod wall;

pub(crate) use mono::*;
pub(crate) use wall::*;
