//! The fluent builder behind [`Instrument::builder`].

use crate::instrument::{AssetId, Instrument, MarginTier};

/// Fluent builder for [`Instrument`]: identity is required; venue metadata is set by the setters.
pub struct InstrumentBuilder {
    asset: AssetId,
    coin: String,
    decimals: u8,
    leverage: u8,
    margin_tiers: Vec<MarginTier>,
}

impl InstrumentBuilder {
    /// A builder for `asset`/`coin` with `sz_decimals = 0`, `max_leverage = 1` and no tiers.
    pub(crate) fn new(asset: AssetId, coin: String) -> Self {
        Self {
            asset,
            coin,
            decimals: 0,
            leverage: 1,
            margin_tiers: Vec::new(),
        }
    }

    /// Set the size-precision exponent (`szDecimals`).
    #[must_use]
    pub fn sz_decimals(self, decimals: u8) -> Self {
        Self { decimals, ..self }
    }

    /// Set the flat max leverage allowed at entry (`maxLeverage`).
    #[must_use]
    pub fn max_leverage(self, leverage: u8) -> Self {
        Self { leverage, ..self }
    }

    /// Set the per-asset margin tiers (ascending by lower bound).
    #[must_use]
    pub fn margin_tiers(self, margin_tiers: Vec<MarginTier>) -> Self {
        Self { margin_tiers, ..self }
    }

    /// Finish building.
    #[must_use]
    pub fn build(self) -> Instrument {
        let Self {
            asset,
            coin,
            decimals,
            leverage,
            margin_tiers,
        } = self;
        Instrument::new(asset, coin, decimals, leverage, margin_tiers)
    }
}
