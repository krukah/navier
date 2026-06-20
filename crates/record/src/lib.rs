//! `record` — the recorder and on-disk format.
//!
//! Captures normalized, venue-agnostic events with three clocks each ([`Stamps`]) into a
//! versioned, self-describing journal (RESEARCH §1). This crate owns the **tier-1
//! journal**: a length-prefixed framed binary log, append-only, crash-tolerant — the
//! durable capture format the recorder drain writes off the hot path (CONVENTIONS §5).
//! The tier-2 Parquet *lake* (the research-facing columnar transcode) is a later offline
//! step (RESEARCH §1.3).
//!
//! Frame layout per record: `[u32 len][u8 tag][u8 schema_version][payload]`, behind a
//! [`SegmentHeader`]. The explicit `tag`/`version` bytes keep the format self-describing
//! independent of the payload codec.
//!
//! Vocabulary is grouped into submodules (`records` DTOs, `journal` framing/IO, `control`
//! lifecycle) but re-exported flat. One type per leaf module (CONVENTIONS §10).
//! Depends only on `base` and `venue`. See `docs/RESEARCH.md`.

mod control;
mod journal;
mod record_error;
mod records;
mod segment_header;
mod stamps;

#[cfg(test)]
mod tests;

pub use control::{ControlEvent, ControlRecord, OrderStatus};
pub use journal::{FORMAT_VERSION, Frame, JournalReader, JournalWriter, Recorder, kind};
pub use record_error::RecordError;
pub use records::{
    AssetCtxRecord, BboRecord, L2SnapshotRecord, OwnFillRecord, OwnOrderRecord, TradeRecord,
};
pub use segment_header::SegmentHeader;
pub use stamps::Stamps;
