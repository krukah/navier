use serde::Deserialize;
use signal::SubstrateConfig;

use crate::calibration::Calibration;

/// The `[windows]` VPIN and OFI window lengths.
#[derive(Debug, Deserialize)]
pub(crate) struct Windows {
    vpin_buckets: u8,
    ofi_window_secs: u64,
}

impl Windows {
    pub(crate) fn apply(&self, config: SubstrateConfig) -> SubstrateConfig {
        config
            .with_vpin_window(self.vpin_buckets)
            .with_ofi_window(self.ofi_window_secs * Calibration::NS_PER_SEC)
    }
}
