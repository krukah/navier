//! Journal framing constants and shared read helpers. Internal (`pub(crate)`) except the
//! public format version and [`kind`] tags: the on-disk magic, version, per-kind tags, and
//! the crash-tolerant fixed-width readers all live in one place so the framing layout is
//! defined once.

use std::io::Read;

use crate::record_error::RecordError;

pub(crate) const MAGIC: [u8; 4] = *b"NVJ1";

/// On-disk journal format version. Bumped when the segment header or framing changes;
/// per-event payload evolution is tracked by the frame's own `schema_version` byte.
pub const FORMAT_VERSION: u16 = 1;

/// Stable per-event-kind tags written in the frame header. The recorder maps each
/// normalized `MarketEvent` kind to one of these.
pub mod kind {
    /// Full L2 snapshot.
    pub const L2_SNAPSHOT: u8 = 0;
    /// Best-bid/offer update.
    pub const BBO: u8 = 1;
    /// Public trade print.
    pub const TRADE: u8 = 2;
    /// Funding / asset-context update.
    pub const ASSET_CTX: u8 = 3;
    /// One of our own order-state updates.
    pub const OWN_ORDER: u8 = 4;
    /// One of our own fills.
    pub const OWN_FILL: u8 = 5;
    /// A control-plane state transition (connect/disconnect/resync/...).
    pub const CONTROL: u8 = 6;
}

/// Fill `buf` exactly, mapping a short/empty read at end-of-stream to `Ok(false)` so the
/// reader stays crash-tolerant.
pub(crate) fn read_exact_opt<R>(r: &mut R, buf: &mut [u8]) -> Result<bool, RecordError>
where
    R: Read,
{
    match r.read_exact(buf) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(RecordError::Io(e)),
    }
}

pub(crate) fn read_array<R, const N: usize>(r: &mut R) -> Result<[u8; N], RecordError>
where
    R: Read,
{
    let mut buf = [0u8; N];
    r.read_exact(&mut buf)?;
    Ok(buf)
}
