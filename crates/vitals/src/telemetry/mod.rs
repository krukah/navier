//! The hot-path-safe telemetry path: the fixed-size [`IterSample`] pushed lock-free onto an
//! SPSC ring ([`telemetry_ring`]/[`SampleTx`]/[`SampleRx`]) and the low-priority [`Drain`] that
//! folds samples into HDR p50/p99/p999 off-loop (RUNTIME §10).

mod drain;
mod iter_sample;
mod ring;
mod sample_rx;
mod sample_tx;

pub use drain::*;
pub use iter_sample::*;
pub use ring::*;
pub use sample_rx::*;
pub use sample_tx::*;
