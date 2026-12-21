use std::time::Duration;

use serde::Deserialize;

/// The `[dead_man]` switch: a venue-side `scheduleCancel` re-armed on a timer, on by default.
#[derive(Debug, Deserialize)]
pub(crate) struct DeadMan {
    #[serde(default = "crate::trade_config::TradeConfig::on")]
    enabled: bool,
    lead_ms: u64,
    refresh_secs: u64,
}

impl DeadMan {
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn lead_ms(&self) -> u64 {
        self.lead_ms
    }

    pub(crate) fn refresh(&self) -> Duration {
        Duration::from_secs(self.refresh_secs())
    }

    const fn refresh_secs(&self) -> u64 {
        self.refresh_secs
    }
}
