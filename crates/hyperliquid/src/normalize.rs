//! Normalize parsed HL frames into venue-agnostic `MarketEvent`s in `base`
//! vocabulary. The caller resolves `coin → AssetId` from the universe and stamps the
//! engine receive time; normalization stays pure.

use base::{
    AssetId, Cloid, CoreError, Exec, Level, MonoInstant, Notional, Oid, Pxx, Qty, Side, WallMs,
};
use venue::{MarketEvent, Trade};

use crate::ws::WsAssetCtx;
use crate::ws::WsBbo;
use crate::ws::WsBook;
use crate::ws::WsLevel;
use crate::ws::WsOrder;
use crate::ws::WsTrade;
use crate::ws::WsUserFills;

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

    /// A fill fee was not a parseable number.
    #[error("malformed fee {0:?}")]
    Fee(String),

    /// A `cloid` was not valid `0x`-prefixed 128-bit hex.
    #[error("invalid cloid {0:?}")]
    Cloid(String),
}

/// Parse a `0x`-prefixed 128-bit hex client order id into a [`Cloid`].
fn cloid(raw: &str) -> Result<Cloid, NormalizeError> {
    u128::from_str_radix(raw.strip_prefix("0x").unwrap_or(raw), 16)
        .map(Cloid::new)
        .map_err(|_| NormalizeError::Cloid(raw.to_string()))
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

/// Parse a fill fee (USDC decimal string, possibly signed) into a [`Notional`] mantissa. Fee is an
/// accounting/telemetry value — never re-enters the order path — so the `f64` parse is acceptable
/// (CONVENTIONS §1), mirroring the funding-rate scaling.
fn fee(raw: &str) -> Result<Notional, NormalizeError> {
    raw.parse::<f64>()
        .map(|f| Notional::from_mantissa((f * 1e8) as i128))
        .map_err(|_| NormalizeError::Fee(raw.to_string()))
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

/// Normalize a `userFills` batch into [`MarketEvent::OwnFill`]s. Each fill carries its own coin
/// (`resolve` maps it; unknown coins skipped) and our `cloid` (fills lacking one — e.g. manual
/// trades — are skipped, since the inventory loop keys on it). Pure; the caller stamps `t_mono`.
pub fn normalize_user_fills<R>(
    data: &WsUserFills,
    resolve: &R,
    t_mono: MonoInstant,
) -> Result<Vec<MarketEvent>, NormalizeError>
where
    R: Fn(&str) -> Option<AssetId>,
{
    // The first `userFills` message is an `isSnapshot` backfill of *historical* fills (HYPERLIQUID
    // §3.2). Folding it would double-count inventory on every (re)connect and collide its old cloids
    // with this session's — so skip it; only post-subscribe batches are live deltas. Initial-position
    // seeding (if ever needed) comes from `clearinghouseState`, not replaying this history.
    if data.is_snapshot {
        return Ok(Vec::new());
    }
    let mut events = Vec::new();
    for fill in &data.fills {
        let (Some(asset), Some(raw)) = (resolve(&fill.coin), fill.cloid.as_deref()) else {
            continue;
        };
        events.push(MarketEvent::OwnFill {
            asset,
            cloid: cloid(raw)?,
            side: side(&fill.side)?,
            price: Pxx::from_decimal_str(&fill.px)?,
            qty: Qty::from_decimal_str(&fill.sz)?,
            fee: fee(&fill.fee)?,
            t_mono,
        });
    }
    Ok(events)
}

/// Normalize an `orderUpdates` batch into [`MarketEvent::OwnOrderUpdate`]s — the oid-discovery
/// loopback (OMS §6). Each entry carries its coin (`resolve`d; unknown skipped) and our `cloid`
/// (entries lacking one are skipped); the engine learns the `oid` for that `cloid`. The `status`
/// string is not modeled yet. Pure; the caller stamps `t_mono`.
pub fn normalize_order_updates<R>(
    orders: &[WsOrder],
    resolve: &R,
    t_mono: MonoInstant,
) -> Result<Vec<MarketEvent>, NormalizeError>
where
    R: Fn(&str) -> Option<AssetId>,
{
    let mut events = Vec::new();
    for update in orders {
        let (Some(asset), Some(raw)) = (resolve(&update.order.coin), update.order.cloid.as_deref())
        else {
            continue;
        };
        events.push(MarketEvent::OwnOrderUpdate {
            asset,
            cloid: cloid(raw)?,
            oid: Some(Oid::new(update.order.oid)),
            t_mono,
        });
    }
    Ok(events)
}
