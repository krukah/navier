//! The recorded-data layer the calibration reads: the journal → Parquet [`lake`] transcode +
//! lazy [`scan`]s, and the tier-1 journal [`load`]/[`Record`] decode (via the `record` crate —
//! the same decoder `sim` uses, never a reimplementation).

mod lake;
mod record;

pub use lake::{STREAMS, scan, transcode};
pub use record::{Record, load};
