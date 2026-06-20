//! Normalize parsed HL frames into venue-agnostic `MarketEvent`s in `base`
//! vocabulary. The caller resolves `coin → AssetId` from the universe and stamps the
//! engine receive time; normalization stays pure.

use base::{AssetId, CoreError, Exec, Level, MonoInstant, Price, Qty, Side, WallMs};
use venue::{MarketEvent, Trade};

use crate::ws_asset_ctx::WsAssetCtx;
use crate::ws_bbo::WsBbo;
use crate::ws_book::WsBook;
use crate::ws_level::WsLevel;
use crate::ws_trade::WsTrade;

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
        Price::from_decimal_str(&raw.px)?,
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
                    exec: Exec::new(
                        Price::from_decimal_str(&t.px)?,
                        Qty::from_decimal_str(&t.sz)?,
                    ),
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
        oracle: Price::from_decimal_str(&ctx.ctx.oracle_px)?,
        mark: Price::from_decimal_str(&ctx.ctx.mark_px)?,
        funding: (rate * 1e8) as i64, // 10^SCALE_DECIMALS
        t_mono,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::parse_message;
    use crate::inbound::Inbound;
    use book::Book;

    #[test]
    fn book_frame_normalizes_and_reconstructs() {
        let text = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000000,
            "levels":[[{"px":"104250.0","sz":"1.5","n":3},{"px":"104249.0","sz":"4.0","n":2}],
                      [{"px":"104251.0","sz":"2.0","n":1},{"px":"104252.0","sz":"1.0","n":1}]]}}"#;
        let Inbound::Book(frame) = parse_message(text).unwrap() else {
            panic!("book")
        };
        let event = normalize_book(
            &frame,
            AssetId::new(0),
            MonoInstant::new(10),
            WallMs::new(1),
        )
        .unwrap();
        let MarketEvent::L2Snapshot { bids, asks, .. } = event else {
            panic!("snapshot")
        };
        let mut book = Book::new();
        book.apply_snapshot(&bids, &asks);
        assert_eq!(
            book.best_bid().unwrap().price(),
            Price::from_decimal_str("104250.0").unwrap()
        );
        assert_eq!(
            book.best_ask().unwrap().price(),
            Price::from_decimal_str("104251.0").unwrap()
        );
        assert_eq!(book.mid(), Some(104_250.5));
    }

    #[test]
    fn trades_normalize_with_aggressor_side() {
        let raw = [
            WsTrade {
                coin: "SOL".into(),
                side: "B".into(),
                px: "142.1".into(),
                sz: "3.0".into(),
                time: 1,
            },
            WsTrade {
                coin: "SOL".into(),
                side: "A".into(),
                px: "142.0".into(),
                sz: "1.0".into(),
                time: 2,
            },
        ];
        let events = normalize_trades(&raw, AssetId::new(2), MonoInstant::new(5)).unwrap();
        let sides: Vec<_> = events
            .iter()
            .map(|e| match e {
                MarketEvent::Trade { trade, .. } => trade.aggressor,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(sides, vec![Side::Bid, Side::Ask]);
    }

    #[test]
    fn asset_ctx_normalizes_mark_oracle_funding() {
        let text = r#"{"channel":"activeAssetCtx","data":{"coin":"BTC",
            "ctx":{"funding":"0.0000125","oraclePx":"62500.0","markPx":"62501.0"}}}"#;
        let Inbound::AssetCtx(ctx) = parse_message(text).unwrap() else {
            panic!("asset ctx")
        };
        let event = normalize_asset_ctx(&ctx, AssetId::new(0), MonoInstant::new(3)).unwrap();
        let MarketEvent::FundingCtx {
            oracle,
            mark,
            funding,
            ..
        } = event
        else {
            panic!("funding")
        };
        assert_eq!(oracle, Price::from_decimal_str("62500.0").unwrap());
        assert_eq!(mark, Price::from_decimal_str("62501.0").unwrap());
        assert_eq!(funding, 1250); // 0.0000125 * 1e8
    }

    #[test]
    fn unknown_trade_side_is_rejected() {
        let raw = [WsTrade {
            coin: "X".into(),
            side: "Z".into(),
            px: "1.0".into(),
            sz: "1.0".into(),
            time: 0,
        }];
        assert!(matches!(
            normalize_trades(&raw, AssetId::new(0), MonoInstant::new(0)),
            Err(NormalizeError::UnknownSide(_))
        ));
    }
}
