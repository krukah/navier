//! Driving a recorded session through the live code paths: the [`Replay`] parity harness,
//! the [`JournalSource`] `MarketDataSource`, the [`VirtualClock`] it advances, and the
//! [`FeatureRow`] trajectory the harness emits.

mod feature_row;
mod harness;
mod journal_source;
mod virtual_clock;

pub use feature_row::*;
pub use harness::*;
pub use journal_source::*;
pub use virtual_clock::*;
