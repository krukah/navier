//! The hot-path-safe telemetry path: the fixed-size [`IterSample`] pushed lock-free onto an
//! SPSC ring ([`telemetry_ring`]/[`SampleTx`]/[`SampleRx`]) and the low-priority [`Drain`] that
//! folds samples into HDR p50/p99/p999 off-loop (RUNTIME §10).

mod drain;
mod sample;

pub use drain::*;
pub use sample::*;
