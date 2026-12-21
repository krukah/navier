//! Journal framing constants: the on-disk magic, format version and per-kind tags, defined once.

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
