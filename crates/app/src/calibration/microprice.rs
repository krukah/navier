use std::collections::BTreeMap;

use base::Universe;
use serde::Deserialize;
use signal::{Micro, SubstrateConfig};

/// The fitted Stoikov microprice `g(I)` tables: per coin, the adjustment (USDC) for each imbalance
/// bin from low to high. `bins` validates each table's length.
#[derive(Debug, Deserialize)]
pub(crate) struct Microprice {
    bins: u8,
    #[serde(default)]
    g: BTreeMap<String, Vec<f64>>,
}

impl Microprice {
    pub(crate) fn apply(&self, mut config: SubstrateConfig, universe: &Universe) -> SubstrateConfig {
        for (coin, g) in self.g() {
            // A malformed table is skipped, not fed as a partial anchor: that asset falls back to
            // the weighted mid.
            match universe.resolve(coin) {
                Some(asset) if g.len() == usize::from(self.bins()) => {
                    config = config.with_microprice(asset, Micro::new(g.clone()));
                }
                _ => {}
            }
        }
        config
    }

    const fn bins(&self) -> u8 {
        self.bins
    }

    const fn g(&self) -> &BTreeMap<String, Vec<f64>> {
        &self.g
    }
}
