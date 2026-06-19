//! The tradable instrument set: config-driven, validated against the venue `meta` at
//! startup (ADR-0005). Resolves `coin → AssetId` for the WS reader and names assets back
//! for display/telemetry. Small (a curated handful), so lookups scan.

use crate::asset_id::AssetId;
use crate::instrument::Instrument;

/// The validated set of instruments navier trades/records this session.
#[derive(Clone, Debug, Default)]
pub struct Universe {
    instruments: Vec<Instrument>,
}

impl Universe {
    /// Build a universe from a validated instrument set.
    pub fn new(instruments: Vec<Instrument>) -> Self {
        Self { instruments }
    }

    /// The instruments in the universe, in venue-index order.
    pub fn instruments(&self) -> &[Instrument] {
        &self.instruments
    }

    /// The asset id for a coin symbol, if it is in the universe.
    pub fn resolve(&self, coin: &str) -> Option<AssetId> {
        self.instruments
            .iter()
            .find(|i| i.coin() == coin)
            .map(Instrument::asset)
    }

    /// The coin symbol for an asset id, if it is in the universe.
    pub fn name(&self, asset: AssetId) -> Option<&str> {
        self.instruments
            .iter()
            .find(|i| i.asset() == asset)
            .map(Instrument::coin)
    }

    /// The coin symbols, for subscribing.
    pub fn coins(&self) -> Vec<String> {
        self.instruments
            .iter()
            .map(|i| i.coin().to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn universe() -> Universe {
        Universe::new(vec![
            Instrument::new(AssetId::new(0), "BTC", 5, 50),
            Instrument::new(AssetId::new(2), "SOL", 2, 20),
        ])
    }

    #[test]
    fn resolves_both_directions() {
        let u = universe();
        assert_eq!(u.resolve("SOL"), Some(AssetId::new(2)));
        assert_eq!(u.resolve("DOGE"), None);
        assert_eq!(u.name(AssetId::new(0)), Some("BTC"));
        assert_eq!(u.name(AssetId::new(9)), None);
        assert_eq!(u.coins(), vec!["BTC".to_string(), "SOL".to_string()]);
    }
}
