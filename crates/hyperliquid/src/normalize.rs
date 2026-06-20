//! Normalize parsed HL frames into venue-agnostic `MarketEvent`s in `base`
//! vocabulary. The caller resolves `coin → AssetId` from the universe and stamps the
//! engine receive time; normalization stays pure.

use base::{AssetId, CoreError, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
use venue::{MarketEvent, Trade};

use crate::ws::WsAssetCtx;
use crate::ws::WsBbo;
use crate::ws::WsBook;
use crate::ws::WsLevel;
use crate::ws::WsTrade;

/// Errors normalizing a parsed frame into core types.
#[derive(thiserror::Error, Debug)]
pub enum NormalizeError {
    /// A `px`/`sz` string was not an exact, valid decimal.
    #[error(transparent)]
    Decimal(#[from] CoreError),

    /// A trade `side` was neither `"B"` nor `"A"`.
    #[error("unknown trade side {0:?}")]
    UnknownSide(String),

    /// A funding rate was not a parseable number.
    #[error("malformed funding rate {0:?}")]
    Funding(String),
}

fn level(raw: &WsLevel) -> Result<Level, NormalizeError> {
    Ok(Level::new(
        Pxx::from_decimal_str(&raw.px)?,
        Qty::from_decimal_str(&raw.sz)?,
    ))
}

fn levels(raw: &[WsLevel]) -> Result<Vec<Level>, NormalizeError> {
    raw.iter().map(level).collect()
}

fn side(raw: &str) -> Result<Side, NormalizeError> {
    match raw {
        "B" => Ok(Side::Bid),
        "A" => Ok(Side::Ask),
        other => Err(NormalizeError::UnknownSide(other.to_string())),
    }
}

/// Normalize an `l2Book` snapshot. `t_wall` is the edge wall-clock receive time.
pub fn normalize_book(
    book: &WsBook,
    asset: AssetId,
    t_mono: MonoInstant,
    t_wall: WallMs,
) -> Result<MarketEvent, NormalizeError> {
    Ok(MarketEvent::L2Snapshot {
        asset,
        bids: levels(&book.levels[0])?,
        asks: levels(&book.levels[1])?,
        t_mono,
        t_wall,
    })
}

/// Normalize a `bbo` update (either side may be absent).
pub fn normalize_bbo(
    bbo: &WsBbo,
    asset: AssetId,
    t_mono: MonoInstant,
) -> Result<MarketEvent, NormalizeError> {
    Ok(MarketEvent::Bbo {
        asset,
        bid: bbo.bbo[0].as_ref().map(level).transpose()?,
        ask: bbo.bbo[1].as_ref().map(level).transpose()?,
        t_mono,
    })
}

/// Normalize a `trades` batch into one `MarketEvent::Trade` per print.
pub fn normalize_trades(
    trades: &[WsTrade],
    asset: AssetId,
    t_mono: MonoInstant,
) -> Result<Vec<MarketEvent>, NormalizeError> {
    trades
        .iter()
        .map(|t| {
            Ok(MarketEvent::Trade {
                trade: Trade {
                    asset,
                    aggressor: side(&t.side)?,
                    exec: Exec::new(Pxx::from_decimal_str(&t.px)?, Qty::from_decimal_str(&t.sz)?),
                },
                t_mono,
            })
        })
        .collect()
}

/// Normalize an `activeAssetCtx` update: mark, oracle, and funding kept distinct. The
/// funding rate is scaled to a `10^SCALE_DECIMALS` mantissa (a recorded context value, so
/// the `f64` parse is acceptable; prices stay exact).
pub fn normalize_asset_ctx(
    ctx: &WsAssetCtx,
    asset: AssetId,
    t_mono: MonoInstant,
) -> Result<MarketEvent, NormalizeError> {
    let rate = ctx
        .ctx
        .funding
        .parse::<f64>()
        .map_err(|_| NormalizeError::Funding(ctx.ctx.funding.clone()))?;
    Ok(MarketEvent::FundingCtx {
        asset,
        oracle: Pxx::from_decimal_str(&ctx.ctx.oracle_px)?,
        mark: Pxx::from_decimal_str(&ctx.ctx.mark_px)?,
        funding: (rate * 1e8) as i64, // 10^SCALE_DECIMALS
        t_mono,
    })
}
