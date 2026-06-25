/// One open perp position from `clearinghouseState`.
pub struct AccountPosition {
    coin: String,
    szi: f64,
    unrealized_pnl: f64,
}

impl AccountPosition {
    /// Build a position from its parsed fields (the `state` deserializer is the only caller).
    pub(crate) fn new(coin: String, szi: f64, unrealized_pnl: f64) -> Self {
        Self {
            coin,
            szi,
            unrealized_pnl,
        }
    }

    /// The instrument symbol (e.g. `"ETH"`).
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Signed position size (`szi`): positive long, negative short.
    pub fn szi(&self) -> f64 {
        self.szi
    }

    /// Unrealized PnL in USDC.
    pub fn unrealized_pnl(&self) -> f64 {
        self.unrealized_pnl
    }
}
