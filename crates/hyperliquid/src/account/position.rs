use crate::account::RawPosition;

/// One open perp position from `clearinghouseState`; the public surface is accessors.
pub struct AccountPosition {
    coin: String,
    szi: f64,
    unrealized_pnl: f64,
    entry_px: f64,
    position_value: f64,
    liquidation_px: Option<f64>,
    leverage: f64,
    max_leverage: f64,
}

impl AccountPosition {
    /// The instrument symbol (e.g. `"ETH"`).
    #[must_use]
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Signed position size (`szi`): positive long, negative short.
    #[must_use]
    pub fn szi(&self) -> f64 {
        self.szi
    }

    /// Unrealized `PnL` in USDC.
    #[must_use]
    pub fn unrealized_pnl(&self) -> f64 {
        self.unrealized_pnl
    }

    /// Average entry price.
    #[must_use]
    pub fn entry_px(&self) -> f64 {
        self.entry_px
    }

    /// Position notional at mark (USDC).
    #[must_use]
    pub fn position_value(&self) -> f64 {
        self.position_value
    }

    /// Venue-computed liquidation price; `None` when HL reports none (e.g. fully cross-collateralized
    /// with no liquidation in range).
    #[must_use]
    pub fn liquidation_px(&self) -> Option<f64> {
        self.liquidation_px
    }

    /// The position's configured leverage (the `value` HL applies to this asset).
    #[must_use]
    pub fn leverage(&self) -> f64 {
        self.leverage
    }

    /// The asset's max leverage at this position's notional (margin-tier reduced).
    #[must_use]
    pub fn max_leverage(&self) -> f64 {
        self.max_leverage
    }

    /// Fractional distance from mark to liquidation, `|liq − mark| / mark`, derived from `entry_px`,
    /// `unrealized_pnl`, and `szi` (mark = entry + uPnL/szi). `None` when flat or no liquidation price.
    #[must_use]
    pub fn liquidation_distance(&self) -> Option<f64> {
        let liq = self.liquidation_px()?;
        (self.szi() != 0.0).then(|| {
            let mark = self.entry_px() + self.unrealized_pnl() / self.szi();
            (mark != 0.0).then(|| (liq - mark).abs() / mark)
        })?
    }
}

impl From<RawPosition> for AccountPosition {
    /// Venue strings to `f64`; an unparseable field reads as `0` (no liquidation price as `None`).
    fn from(raw: RawPosition) -> Self {
        let RawPosition {
            coin,
            szi,
            unrealized_pnl,
            entry_px,
            position_value,
            liquidation_px,
            leverage,
            max_leverage,
        } = raw;
        Self {
            szi: szi.parse().unwrap_or(0.0),
            unrealized_pnl: unrealized_pnl.parse().unwrap_or(0.0),
            entry_px: entry_px.parse().unwrap_or(0.0),
            position_value: position_value.parse().unwrap_or(0.0),
            liquidation_px: liquidation_px.and_then(|s| s.parse().ok()),
            leverage: leverage.value,
            max_leverage,
            coin,
        }
    }
}
