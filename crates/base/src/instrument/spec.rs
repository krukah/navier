//! Per-instrument venue metadata and the venue rounding constants.

use crate::instrument::{AssetId, MarginTier};
use crate::notional::Notional;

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
/// startup (ADR-0005); never hard-coded. Built via [`Instrument::builder`].
///
/// Explicit tick/lot is intentionally absent — price/size granularity is derived from
/// [`Instrument::sz_decimals`]. Margin tiers, when known, come from `meta` `marginTables`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    asset: AssetId,
    coin: String,
    decimals: u8,
    leverage: u8,
    margin_tiers: Vec<MarginTier>,
}

impl Instrument {
    /// Start building an instrument from its identity; metadata defaults (`sz_decimals = 0`,
    /// `max_leverage = 1`, no margin tiers) are overridden via the builder setters.
    pub fn builder(asset: AssetId, coin: impl Into<String>) -> InstrumentBuilder {
        InstrumentBuilder(Self {
            asset,
            coin: coin.into(),
            decimals: 0,
            leverage: 1,
            margin_tiers: Vec::new(),
        })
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

    /// Maximum integer leverage allowed at entry (`1..=max_leverage`), at the smallest position
    /// size. Larger notionals may be tier-reduced — see [`Instrument::max_leverage_at`].
    pub fn max_leverage(&self) -> u8 {
        self.leverage
    }

    /// The margin tiers (ascending by lower bound); empty when not sourced from `meta`.
    pub fn margin_tiers(&self) -> &[MarginTier] {
        &self.margin_tiers
    }

    /// Max leverage allowed at a given position `notional`, applying the margin-tier step-down.
    /// The applicable tier is the highest whose `lower_bound ≤ notional`; with no tiers this is the
    /// flat [`Instrument::max_leverage`].
    pub fn max_leverage_at(&self, notional: Notional) -> u8 {
        self.margin_tiers
            .iter()
            .rfind(|t| t.lower_bound() <= notional)
            .map_or(self.leverage, MarginTier::max_leverage)
    }

    /// Maximum decimal places a price for this instrument may carry
    /// (`MAX_DECIMALS - szDecimals`, saturating at zero).
    pub fn max_price_decimals(&self) -> u32 {
        MAX_DECIMALS.saturating_sub(u32::from(self.decimals))
    }
}

/// Fluent builder for [`Instrument`] — identity is required; venue metadata is set via the chained
/// setters.
pub struct InstrumentBuilder(Instrument);

impl InstrumentBuilder {
    /// Set the size-precision exponent (`szDecimals`).
    pub fn sz_decimals(mut self, decimals: u8) -> Self {
        self.0.decimals = decimals;
        self
    }

    /// Set the flat max leverage allowed at entry (`maxLeverage`).
    pub fn max_leverage(mut self, leverage: u8) -> Self {
        self.0.leverage = leverage;
        self
    }

    /// Set the per-asset margin tiers (ascending by lower bound).
    pub fn margin_tiers(mut self, tiers: Vec<MarginTier>) -> Self {
        self.0.margin_tiers = tiers;
        self
    }

    /// Finish building.
    pub fn build(self) -> Instrument {
        self.0
    }
}
