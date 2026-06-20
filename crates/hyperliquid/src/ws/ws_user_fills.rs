//! `userFills` frame payload (HYPERLIQUID §3.2): a snapshot or incremental batch of own fills.

use serde::Deserialize;

use crate::ws::WsFill;

/// The `userFills` channel payload. The first message is a `isSnapshot:true` backfill, then
/// incremental batches. Each fill updates the per-instrument inventory view (looped back via the
/// ingress ring).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsUserFills {
    /// Whether this is the initial snapshot backfill.
    #[serde(default, rename = "isSnapshot")]
    pub is_snapshot: bool,
    /// The fills in this batch.
    pub fills: Vec<WsFill>,
}
