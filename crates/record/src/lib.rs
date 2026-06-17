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
//! One type per module (CONVENTIONS §10); this file re-exports them as the flat crate
//! vocabulary. Depends only on `base` and `venue`. See `docs/RESEARCH.md`.

mod asset_ctx_record;
mod bbo_record;
mod control_event;
mod control_record;
mod frame;
mod framing;
mod journal_reader;
mod journal_writer;
mod l2_snapshot_record;
mod order_status;
mod own_fill_record;
mod own_order_record;
mod reader;
mod record_error;
mod recorder;
mod segment_header;
mod stamps;
mod trade_record;
mod writer;

pub use asset_ctx_record::AssetCtxRecord;
pub use bbo_record::BboRecord;
pub use control_event::ControlEvent;
pub use control_record::ControlRecord;
pub use frame::Frame;
pub use framing::{FORMAT_VERSION, kind};
pub use journal_reader::JournalReader;
pub use journal_writer::JournalWriter;
pub use l2_snapshot_record::L2SnapshotRecord;
pub use order_status::OrderStatus;
pub use own_fill_record::OwnFillRecord;
pub use own_order_record::OwnOrderRecord;
pub use record_error::RecordError;
pub use recorder::Recorder;
pub use segment_header::SegmentHeader;
pub use stamps::Stamps;
pub use trade_record::TradeRecord;
