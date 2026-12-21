//! Per-instrument venue metadata and the venue rounding constants.

use crate::instrument::{AssetId, InstrumentBuilder, MarginTier};
use crate::notional::Notional;

/// Maximum decimal places in a perp price *before* the `szDecimals` deduction: a valid price has
/// `<= MAX_SIG_FIGS` significant figures and `<= MAX_DECIMALS - szDecimals` decimal places.
pub const MAX_DECIMALS: u32 = 6;

/// Maximum significant figures in a non-integer perp price; integer prices are always valid.
pub const MAX_SIG_FIGS: u32 = 5;

/// A tradable market plus the venue metadata that makes prices/sizes valid. No explicit tick/lot:
/// granularity derives from [`Instrument::sz_decimals`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    asset: AssetId,
    coin: String,
    decimals: u8,
    leverage: u8,
    margin_tiers: Vec<MarginTier>,
}

impl Instrument {
    /// Start building from identity; defaults are `sz_decimals = 0`, `max_leverage = 1`, no tiers.
    pub fn builder(asset: AssetId, coin: impl Into<String>) -> InstrumentBuilder {
        InstrumentBuilder::new(asset, coin.into())
    }

    /// Assemble an instrument; reached through [`InstrumentBuilder::build`].
    pub(crate) fn new(asset: AssetId, coin: String, decimals: u8, leverage: u8, margin_tiers: Vec<MarginTier>) -> Self {
        Self {
            asset,
            coin,
            decimals,
            leverage,
            margin_tiers,
        }
    }

    /// Venue asset index.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Human-readable coin symbol (e.g. `"BTC"`); never read on the hot path.
    #[must_use]
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Size-precision exponent: sizes round to `10^-szDecimals`.
    #[must_use]
    pub fn sz_decimals(&self) -> u8 {
        self.decimals
    }

    /// Maximum leverage at entry for the smallest position; see [`Instrument::max_leverage_at`].
    #[must_use]
    pub fn max_leverage(&self) -> u8 {
        self.leverage
    }

    /// The margin tiers, ascending by lower bound.
    #[must_use]
    pub fn margin_tiers(&self) -> &[MarginTier] {
        &self.margin_tiers
    }

    /// Max leverage at a position `notional`: the highest tier whose `lower_bound ≤ notional`, else
    /// the flat [`Instrument::max_leverage`].
    pub fn max_leverage_at(&self, notional: Notional) -> u8 {
        self.margin_tiers()
            .iter()
            .rfind(|t| t.lower_bound() <= notional)
            .map_or(self.leverage(), MarginTier::max_leverage)
    }

    /// Maximum price decimal places (`MAX_DECIMALS - szDecimals`, saturating at zero).
    #[must_use]
    pub fn max_price_decimals(&self) -> u32 {
        MAX_DECIMALS.saturating_sub(u32::from(self.decimals()))
    }

    const fn decimals(&self) -> u8 {
        self.decimals
    }

    const fn leverage(&self) -> u8 {
        self.leverage
    }
}
