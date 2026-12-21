use serde::Deserialize;
use signal::SubstrateConfig;

/// The `[multi_level]` depth-imbalance priors.
#[derive(Debug, Deserialize)]
pub(crate) struct MultiLevel {
    levels: u8,
    rho: f64,
}

impl MultiLevel {
    pub(crate) fn apply(&self, config: SubstrateConfig) -> SubstrateConfig {
        config.with_levels(self.levels()).with_rho(self.rho())
    }

    const fn levels(&self) -> u8 {
        self.levels
    }

    const fn rho(&self) -> f64 {
        self.rho
    }
}
