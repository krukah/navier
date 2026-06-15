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
//! Depends only on `base` and `venue`. See `docs/RESEARCH.md`.

mod codec;
mod events;
mod frame;
mod stamps;

pub use events::{
    AssetCtxRecord, BboRecord, ControlEvent, ControlRecord, L2SnapshotRecord, OrderStatus,
    OwnFillRecord, OwnOrderRecord, TradeRecord,
};
pub use frame::{
    FORMAT_VERSION, Frame, JournalReader, JournalWriter, RecordError, SegmentHeader, kind,
};
pub use stamps::Stamps;
