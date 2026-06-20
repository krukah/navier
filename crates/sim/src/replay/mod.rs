//! Driving a recorded session through the live code paths: the [`Replay`] parity harness,
//! the [`JournalSource`] `MarketDataSource`, the [`VirtualClock`] it advances, and the
//! [`FeatureRow`] trajectory the harness emits.s

mod clock;
mod harness;
mod row;
mod source;

pub use clock::*;
pub use harness::*;
pub use row::*;
pub use source::*;
