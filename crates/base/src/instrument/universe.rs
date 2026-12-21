//! The tradable instrument set: config-driven, validated against the venue `meta` at
//! startup. Resolves `coin → AssetId` for the WS reader and names assets back
//! for display/telemetry. Small (a curated handful), so lookups scan.

use crate::instrument::{AssetId, Instrument};

/// The validated set of instruments navier trades/records this session.
#[derive(Clone, Debug, Default)]
pub struct Universe {
    instruments: Vec<Instrument>,
}

impl Universe {
    /// Build a universe from a validated instrument set.
    #[must_use]
    pub fn new(instruments: Vec<Instrument>) -> Self {
        Self { instruments }
    }

    /// The instruments in the universe, in venue-index order.
    #[must_use]
    pub fn instruments(&self) -> &[Instrument] {
        &self.instruments
    }

    /// The asset id for a coin symbol, if it is in the universe.
    pub fn resolve(&self, coin: &str) -> Option<AssetId> {
        self.instruments()
            .iter()
            .find(|i| i.coin() == coin)
            .map(Instrument::asset)
    }

    /// The coin symbol for an asset id, if it is in the universe.
    pub fn name(&self, asset: AssetId) -> Option<&str> {
        self.instruments()
            .iter()
            .find(|i| i.asset() == asset)
            .map(Instrument::coin)
    }

    /// The coin symbols, for subscribing.
    #[must_use]
    pub fn coins(&self) -> Vec<String> {
        self.instruments().iter().map(|i| i.coin().to_string()).collect()
    }
}
