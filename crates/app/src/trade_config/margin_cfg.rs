use serde::Deserialize;

/// The optional `[margin]` section: margin mode and leverage set per coin at startup.
#[derive(Debug, Deserialize)]
pub(crate) struct MarginCfg {
    #[serde(default = "crate::trade_config::TradeConfig::on")]
    cross: bool,
    leverage: u32,
}

impl MarginCfg {
    pub(crate) fn margin(&self) -> (bool, u32) {
        (self.cross(), self.leverage())
    }

    const fn cross(&self) -> bool {
        self.cross
    }

    const fn leverage(&self) -> u32 {
        self.leverage
    }
}
