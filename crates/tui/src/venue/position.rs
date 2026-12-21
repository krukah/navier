//! One open position row.

/// One open position from the account snapshot.
#[derive(Clone, Debug)]
pub struct Position {
    coin: String,
    szi: f64,
    entry_px: f64,
    upnl: f64,
}

impl Position {
    /// Build a position row.
    pub fn new(coin: impl Into<String>, szi: f64, entry_px: f64, upnl: f64) -> Self {
        Self {
            coin: coin.into(),
            szi,
            entry_px,
            upnl,
        }
    }

    /// The instrument symbol (e.g. `"ETH"`).
    #[must_use]
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Signed position size — positive long, negative short.
    #[must_use]
    pub fn szi(&self) -> f64 {
        self.szi
    }

    /// Average entry price.
    #[must_use]
    pub fn entry_px(&self) -> f64 {
        self.entry_px
    }

    /// Unrealized `PnL` in USDC.
    #[must_use]
    pub fn upnl(&self) -> f64 {
        self.upnl
    }
}
