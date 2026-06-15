//! The injectable monotonic time source for the hot path.

use crate::mono_instant::MonoInstant;

/// Monotonic time source for the hot path. Injectable so sim drives a virtual clock and
/// tests mock it; production reads the TSC (valid only because engine threads are
/// core-pinned). No syscall in-loop (CONVENTIONS §3).
pub trait Clock {
    /// The current monotonic instant.
    fn now_mono(&self) -> MonoInstant;
}
