/// One open perp position from `clearinghouseState`. Built via [`AccountPosition::builder`]; the
/// public surface is accessors.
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
    /// Start building from the two always-present fields; the `state` deserializer fills the rest.
    pub(crate) fn builder(coin: String, szi: f64) -> PositionBuilder {
        PositionBuilder(Self {
            coin,
            szi,
            unrealized_pnl: 0.0,
            entry_px: 0.0,
            position_value: 0.0,
            liquidation_px: None,
            leverage: 0.0,
            max_leverage: 0.0,
        })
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

    /// Average entry price.
    pub fn entry_px(&self) -> f64 {
        self.entry_px
    }

    /// Position notional at mark (USDC).
    pub fn position_value(&self) -> f64 {
        self.position_value
    }

    /// Venue-computed liquidation price; `None` when HL reports none (e.g. fully cross-collateralized
    /// with no liquidation in range).
    pub fn liquidation_px(&self) -> Option<f64> {
        self.liquidation_px
    }

    /// The position's configured leverage (the `value` HL applies to this asset).
    pub fn leverage(&self) -> f64 {
        self.leverage
    }

    /// The asset's max leverage at this position's notional (margin-tier reduced).
    pub fn max_leverage(&self) -> f64 {
        self.max_leverage
    }

    /// Fractional distance from mark to liquidation, `|liq − mark| / mark`, derived from `entry_px`,
    /// `unrealized_pnl`, and `szi` (mark = entry + uPnL/szi). `None` when flat or no liquidation price.
    pub fn liquidation_distance(&self) -> Option<f64> {
        let liq = self.liquidation_px?;
        (self.szi != 0.0).then(|| {
            let mark = self.entry_px + self.unrealized_pnl / self.szi;
            (mark != 0.0).then(|| (liq - mark).abs() / mark)
        })?
    }
}

/// Fluent builder for [`AccountPosition`] — keeps the deserializer's per-field wiring readable
/// without an eight-argument constructor.
pub(crate) struct PositionBuilder(AccountPosition);

impl PositionBuilder {
    pub(crate) fn unrealized_pnl(mut self, x: f64) -> Self {
        self.0.unrealized_pnl = x;
        self
    }

    pub(crate) fn entry_px(mut self, x: f64) -> Self {
        self.0.entry_px = x;
        self
    }

    pub(crate) fn position_value(mut self, x: f64) -> Self {
        self.0.position_value = x;
        self
    }

    pub(crate) fn liquidation_px(mut self, x: Option<f64>) -> Self {
        self.0.liquidation_px = x;
        self
    }

    pub(crate) fn leverage(mut self, x: f64) -> Self {
        self.0.leverage = x;
        self
    }

    pub(crate) fn max_leverage(mut self, x: f64) -> Self {
        self.0.max_leverage = x;
        self
    }

    pub(crate) fn build(self) -> AccountPosition {
        self.0
    }
}
