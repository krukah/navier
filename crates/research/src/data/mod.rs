//! The recorded-data layer the calibration reads: the tier-1 journal [`Record`] decode (via the
//! `record` crate, the same decoder `sim` uses) and the Parquet [`Lake`] transcode + scans.

mod lake;
mod record;
mod rows;
mod signal_column;
mod signal_csv;
mod stream;

#[cfg(test)]
mod tests;

pub use lake::*;
pub use record::*;
pub(crate) use rows::*;
pub use signal_column::*;
pub(crate) use signal_csv::*;
pub use stream::*;
