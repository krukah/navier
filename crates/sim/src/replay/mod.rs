//! Driving a recorded session through the live code paths: the [`Replay`] parity harness,
//! the [`JournalSource`] `MarketDataSource`, the [`VirtualClock`] it advances, and the
//! [`FeatureRow`] trajectory the harness emits.

mod clock;
mod harness;
mod row;
mod snapshot_fold;
mod source;
mod stamped;

pub use clock::*;
pub use harness::*;
pub use row::*;
pub use snapshot_fold::*;
pub use source::*;
pub(crate) use stamped::*;
