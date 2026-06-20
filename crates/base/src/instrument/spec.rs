//! Per-instrument venue metadata and the venue rounding constants.

use crate::instrument::AssetId;

/// Maximum decimal places allowed in a perp price *before* the `szDecimals` deduction.
/// HL price validity is: `<= MAX_SIG_FIGS` significant figures **and**
/// `<= MAX_DECIMALS - szDecimals` decimal places, with `MAX_DECIMALS = 6` for perps. See
/// `docs/venue/HYPERLIQUID.md`.
pub const MAX_DECIMALS: u32 = 6;

/// Maximum significant figures allowed in a (non-integer) perp price. Integer prices are
/// always valid regardless of significant figures.
pub const MAX_SIG_FIGS: u32 = 5;

/// Identity of a tradable market plus the venue metadata needed to construct valid
/// prices/sizes. Loaded from config and validated against the live HL `meta` universe at
/// startup (ADR-0005); never hard-coded.
///
/// Margin-tier tables and explicit tick/lot are intentionally absent in this Phase-0
/// shape — they are sourced from `meta` `marginTables` (TODO-VERIFY, see `docs/RISK.md`)
/// and price/size granularity is derived from [`Instrument::sz_decimals`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    asset: AssetId,
    coin: String,
    decimals: u8,
    leverage: u8,
}

impl Instrument {
    /// Construct an instrument descriptor. `decimals` is the size-precision exponent
    /// (`szDecimals`); `leverage` is the max integer leverage allowed at entry.
    pub fn new(asset: AssetId, coin: impl Into<String>, decimals: u8, leverage: u8) -> Self {
        Self {
            asset,
            coin: coin.into(),
            decimals,
            leverage,
        }
    }

    /// Venue asset index / order-wire `a` field.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Human-readable coin symbol (e.g. `"BTC"`). Config/metadata only — never read on
    /// the hot path.
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Size-precision exponent: sizes round to `10^-szDecimals`, and price decimal places
    /// are capped at `MAX_DECIMALS - szDecimals`.
    pub fn sz_decimals(&self) -> u8 {
        self.decimals
    }

    /// Maximum integer leverage allowed at entry (`1..=max_leverage`).
    pub fn max_leverage(&self) -> u8 {
        self.leverage
    }

    /// Maximum decimal places a price for this instrument may carry
    /// (`MAX_DECIMALS - szDecimals`, saturating at zero).
    pub fn max_price_decimals(&self) -> u32 {
        MAX_DECIMALS.saturating_sub(self.decimals as u32)
    }
}
