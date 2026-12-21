//! `record` — the recorder and the tier-1 journal: a length-prefixed, append-only, crash-tolerant
//! binary log of normalized events, each with three clocks ([`Stamps`]), written off the hot path.
//!
//! Frame layout: `[u32 len][u8 tag][u8 schema_version][payload]` behind a [`SegmentHeader`]; the
//! explicit tag/version bytes keep the format self-describing independent of the payload codec.

mod control;
mod journal;
mod record_error;
mod records;
mod segment_header;
mod stamps;

#[cfg(test)]
mod tests;

pub use control::*;
pub use journal::*;
pub use record_error::*;
pub use records::*;
pub use segment_header::*;
pub use stamps::*;
