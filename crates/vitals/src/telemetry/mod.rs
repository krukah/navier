//! The hot-path-safe telemetry path: the fixed-size [`IterSample`] pushed lock-free onto an
//! SPSC ring ([`SampleTx::ring`]) and the low-priority [`Drain`] that folds samples into HDR
//! p50/p99/p999 off-loop.

mod drain;
mod iter_sample;
mod sample_rx;
mod sample_tx;

#[cfg(test)]
mod tests;

pub use drain::*;
pub use iter_sample::*;
pub use sample_rx::*;
pub use sample_tx::*;
