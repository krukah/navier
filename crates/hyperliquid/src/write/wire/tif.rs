//! Order time-in-force.

use serde::Serialize;

/// Order time-in-force. `Alo` (post-only) is the default for every quote; `Ioc` is reserved for
/// PREDICTION taking; `Gtc` is unused by navier but modeled for completeness (HYPERLIQUID §6).
/// Serializes to the venue's exact tif strings (`"Alo"`/`"Ioc"`/`"Gtc"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Tif {
    /// Add-liquidity-only (post-only) — the maker default.
    Alo,
    /// Immediate-or-cancel — taking only.
    Ioc,
    /// Good-til-canceled — unused by navier.
    Gtc,
}
