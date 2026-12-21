//! `userFills` frame element (HYPERLIQUID §3.2): one of our own fills.

use serde::Deserialize;

/// One own fill from the `userFills` channel. navier always quotes with a `cloid` (CONVENTIONS §9),
/// so our fills carry it back; `side` is the resting side (`"B"`/`"A"`). Field set verified against
/// a live testnet `userFills` frame; `rename_all = "camelCase"` maps `closedPnl`/`feeToken`/… and
/// `deny_unknown_fields` makes a new venue field a loud parse error rather than a silent drop.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WsFill {
    /// Coin symbol.
    pub coin: String,
    /// Fill price, decimal string.
    pub px: String,
    /// Fill size, decimal string.
    pub sz: String,
    /// Resting side, `"B"` or `"A"`.
    pub side: String,
    /// Fee charged for this fill (USDC, decimal string; signed — a maker rebate is negative).
    /// Sign convention is **TODO-VERIFY** against HL §7 (observed positive for taker fills).
    pub fee: String,
    /// Token the fee is denominated in (e.g. `"USDC"`).
    pub fee_token: String,
    /// Realized `PnL` closed by this fill, decimal string.
    pub closed_pnl: String,
    /// Signed position before this fill, decimal string.
    pub start_position: String,
    /// Direction label (e.g. `"Open Short"`, `"Close Short"`).
    pub dir: String,
    /// Whether the fill crossed the spread (taker) vs rested (maker).
    pub crossed: bool,
    /// Trade hash (`0x`-hex).
    pub hash: String,
    /// Venue trade id.
    pub tid: u64,
    /// Venue order id.
    pub oid: u64,
    /// Our client order id (`0x`-hex), present for navier-placed orders.
    #[serde(default)]
    pub cloid: Option<String>,
    /// TWAP id when the fill belongs to a TWAP order, else null. Type unconfirmed (null in the
    /// captured frame); **TODO-VERIFY** against a TWAP fill.
    #[serde(default)]
    pub twap_id: Option<u64>,
    /// Venue-supplied time (ms).
    pub time: u64,
}
