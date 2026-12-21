//! One aggregated L2 level as sent on the wire (HYPERLIQUID §2): `px`/`sz` are decimal
//! strings, normalized to `base` newtypes in [`crate::normalize`].

use serde::Deserialize;

/// One aggregated L2 level as sent on the wire (`px`/`sz` are decimal strings; `n` is the
/// number of orders aggregated at the level).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WsLevel {
    /// Price, decimal string.
    pub px: String,
    /// Size, decimal string.
    pub sz: String,
    /// Number of orders aggregated at this level.
    pub n: u32,
}

impl WsLevel {
    #[must_use]
    pub const fn px(&self) -> &str {
        self.px.as_str()
    }

    #[must_use]
    pub const fn sz(&self) -> &str {
        self.sz.as_str()
    }
}
