//! Normalize parsed HL frames into venue-agnostic `MarketEvent`s in `base` vocabulary. The caller
//! resolves `coin → AssetId` from the universe and stamps the engine receive time; normalization
//! stays pure.

use base::{AssetId, Cloid, Exec, Level, MonoInstant, Notional, Oid, Pxx, Qty, Side, WallMs};
use venue::{MarketEvent, Trade};

use crate::errors::NormalizeError;
use crate::ws::{WsAssetCtx, WsBbo, WsBook, WsLevel, WsOrder, WsTrade, WsUserFills};

/// One raw wire token (a side, cloid, or float decimal) awaiting normalization.
struct WireToken<'a>(&'a str);

impl WireToken<'_> {
    /// `"B"` → bid, `"A"` → ask.
    fn side(&self) -> Result<Side, NormalizeError> {
        match self.0 {
            "B" => Ok(Side::Bid),
            "A" => Ok(Side::Ask),
            other => Err(NormalizeError::UnknownSide(other.to_string())),
        }
    }

    /// A `0x`-prefixed 128-bit hex client order id.
    fn cloid(&self) -> Result<Cloid, NormalizeError> {
        Ok(Cloid::new(u128::from_str_radix(self.0.strip_prefix("0x").unwrap_or(self.0), 16)?))
    }

    /// A float decimal as a `10^SCALE_DECIMALS` mantissa. Only for recorded context values (fees,
    /// funding) that never re-enter the order path, so the `f64` parse is acceptable.
    fn mantissa(&self) -> Result<i64, std::num::ParseFloatError> {
        // Truncating the scaled float to fixed point is the intent; telemetry values sit far inside i64.
        #[allow(clippy::cast_possible_truncation)]
        Ok((self.0.parse::<f64>()? * 1e8) as i64)
    }
}

impl WsLevel {
    /// The level as exact `base` price and size.
    pub fn to_level(&self) -> Result<Level, NormalizeError> {
        Ok(Level::new(Pxx::from_decimal_str(&self.px)?, Qty::from_decimal_str(&self.sz)?))
    }

    fn to_levels(raw: &[Self]) -> Result<Vec<Level>, NormalizeError> {
        raw.iter().map(Self::to_level).collect()
    }
}

impl WsBook {
    /// Normalize an `l2Book` snapshot. `t_wall` is the edge wall-clock receive time.
    pub fn normalize(
        &self,
        asset: AssetId,
        t_mono: MonoInstant,
        t_wall: WallMs,
    ) -> Result<MarketEvent, NormalizeError> {
        Ok(MarketEvent::L2Snapshot {
            asset,
            bids: WsLevel::to_levels(&self.levels[0])?,
            asks: WsLevel::to_levels(&self.levels[1])?,
            t_mono,
            t_wall,
        })
    }
}

impl WsBbo {
    /// Normalize a `bbo` update (either side may be absent).
    pub fn normalize(&self, asset: AssetId, t_mono: MonoInstant) -> Result<MarketEvent, NormalizeError> {
        Ok(MarketEvent::Bbo {
            asset,
            bid: self.bbo[0].as_ref().map(WsLevel::to_level).transpose()?,
            ask: self.bbo[1].as_ref().map(WsLevel::to_level).transpose()?,
            t_mono,
        })
    }
}

impl WsTrade {
    /// Normalize one print into a `MarketEvent::Trade`.
    pub fn normalize(&self, asset: AssetId, t_mono: MonoInstant) -> Result<MarketEvent, NormalizeError> {
        Ok(MarketEvent::Trade {
            trade: Trade {
                asset,
                aggressor: WireToken(&self.side).side()?,
                exec: Exec::new(Pxx::from_decimal_str(&self.px)?, Qty::from_decimal_str(&self.sz)?),
            },
            t_mono,
        })
    }

    /// Normalize a `trades` batch into one `MarketEvent::Trade` per print.
    pub fn normalize_batch(
        trades: &[Self],
        asset: AssetId,
        t_mono: MonoInstant,
    ) -> Result<Vec<MarketEvent>, NormalizeError> {
        trades.iter().map(|t| t.normalize(asset, t_mono)).collect()
    }
}

impl WsAssetCtx {
    /// Normalize an `activeAssetCtx` update: mark, oracle, and funding kept distinct. Funding is
    /// scaled to a `10^SCALE_DECIMALS` mantissa; prices stay exact.
    pub fn normalize(&self, asset: AssetId, t_mono: MonoInstant) -> Result<MarketEvent, NormalizeError> {
        Ok(MarketEvent::FundingCtx {
            asset,
            oracle: Pxx::from_decimal_str(&self.ctx.oracle_px)?,
            mark: Pxx::from_decimal_str(&self.ctx.mark_px)?,
            funding: WireToken(&self.ctx.funding)
                .mantissa()
                .map_err(NormalizeError::Funding)?,
            t_mono,
        })
    }
}

impl WsUserFills {
    /// Normalize a `userFills` batch into [`MarketEvent::OwnFill`]s. Fills for coins `resolve`
    /// doesn't know, or lacking our `cloid` (e.g. manual trades), are skipped. Pure.
    pub fn normalize<R>(&self, resolve: &R, t_mono: MonoInstant) -> Result<Vec<MarketEvent>, NormalizeError>
    where
        R: Fn(&str) -> Option<AssetId>,
    {
        // The first batch is an `isSnapshot` backfill of historical fills; folding it would
        // double-count inventory on every (re)connect, so only post-subscribe batches are live.
        if self.is_snapshot {
            return Ok(Vec::new());
        }
        let mut events = Vec::new();
        for fill in &self.fills {
            let (Some(asset), Some(raw)) = (resolve(&fill.coin), fill.cloid.as_deref()) else {
                continue;
            };
            let fee = WireToken(&fill.fee).mantissa().map_err(NormalizeError::Fee)?;
            events.push(MarketEvent::OwnFill {
                asset,
                cloid: WireToken(raw).cloid()?,
                side: WireToken(&fill.side).side()?,
                price: Pxx::from_decimal_str(&fill.px)?,
                qty: Qty::from_decimal_str(&fill.sz)?,
                fee: Notional::from_mantissa(i128::from(fee)),
                t_mono,
            });
        }
        Ok(events)
    }
}

impl WsOrder {
    /// Normalize an `orderUpdates` batch into [`MarketEvent::OwnOrderUpdate`]s — the oid-discovery
    /// loopback. Entries for unknown coins or lacking our `cloid` are skipped; `status` is not
    /// modeled yet. Pure.
    pub fn normalize_batch<R>(
        orders: &[Self],
        resolve: &R,
        t_mono: MonoInstant,
    ) -> Result<Vec<MarketEvent>, NormalizeError>
    where
        R: Fn(&str) -> Option<AssetId>,
    {
        let mut events = Vec::new();
        for update in orders {
            let (Some(asset), Some(raw)) = (resolve(&update.order.coin), update.order.cloid.as_deref()) else {
                continue;
            };
            events.push(MarketEvent::OwnOrderUpdate {
                asset,
                cloid: WireToken(raw).cloid()?,
                oid: Some(Oid::new(update.order.oid)),
                t_mono,
            });
        }
        Ok(events)
    }
}
