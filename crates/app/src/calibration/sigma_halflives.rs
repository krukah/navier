use serde::Deserialize;
use signal::SubstrateConfig;

use crate::calibration::Calibration;

/// The `[sigma_halflife_secs]` volatility half-lives, one per horizon.
#[derive(Debug, Deserialize)]
pub(crate) struct SigmaHalflives {
    quote: u64,
    risk: u64,
    carry: u64,
}

impl SigmaHalflives {
    pub(crate) fn apply(&self, config: SubstrateConfig) -> SubstrateConfig {
        let ns = Calibration::NS_PER_SEC;
        config.with_halflives([self.quote() * ns, self.risk() * ns, self.carry() * ns])
    }

    const fn carry(&self) -> u64 {
        self.carry
    }

    const fn quote(&self) -> u64 {
        self.quote
    }

    const fn risk(&self) -> u64 {
        self.risk
    }
}
