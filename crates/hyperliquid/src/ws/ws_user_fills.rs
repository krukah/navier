//! `userFills` frame payload (HYPERLIQUID §3.2): a snapshot or incremental batch of own fills.

use serde::Deserialize;

use crate::ws::WsFill;

/// The `userFills` channel payload. The first message is a `isSnapshot:true` backfill, then
/// incremental batches. Each fill updates the per-instrument inventory view (looped back via the
/// ingress ring).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WsUserFills {
    /// The account these fills belong to (`0x`-hex), echoed back by the venue.
    pub user: String,
    /// Whether this is the initial snapshot backfill.
    #[serde(default)]
    pub is_snapshot: bool,
    /// The fills in this batch.
    pub fills: Vec<WsFill>,
}

impl WsUserFills {
    #[must_use]
    pub const fn fills(&self) -> &[WsFill] {
        self.fills.as_slice()
    }

    #[must_use]
    pub const fn is_snapshot(&self) -> bool {
        self.is_snapshot
    }
}
