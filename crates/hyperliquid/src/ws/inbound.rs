//! A decoded inbound WS message, dispatched on the `channel` field.

use base::{AssetId, MonoInstant, WallMs};
use venue::MarketEvent;

use crate::errors::WsError;
use crate::ws::WsAssetCtx;
use crate::ws::WsBbo;
use crate::ws::WsBook;
use crate::ws::WsOrder;
use crate::ws::WsTrade;
use crate::ws::WsUserFills;

/// A decoded inbound message, dispatched on the WS `channel` field. Non-data frames
/// (subscription acks, pongs) decode to [`Inbound::Other`].
#[derive(Clone, Debug, PartialEq)]
pub enum Inbound {
    /// An `l2Book` snapshot.
    Book(WsBook),
    /// A `bbo` update.
    Bbo(WsBbo),
    /// A `trades` batch.
    Trades(Vec<WsTrade>),
    /// An `activeAssetCtx` update (funding/oracle/mark).
    AssetCtx(WsAssetCtx),
    /// An `orderUpdates` batch (own-order state changes).
    OrderUpdates(Vec<WsOrder>),
    /// A `userFills` batch (own fills).
    UserFills(WsUserFills),
    /// Any other channel (subscriptionResponse, pong, ...).
    Other,
}

impl Inbound {
    /// Parse one WS text frame and push its normalized `MarketEvent`s to `sink`. `resolve`
    /// maps the frame's coin to an `AssetId` (frames for unknown coins are dropped). Pure and
    /// synchronous — the parity-relevant core, stamped by the caller.
    pub fn handle<R, S>(
        text: &str,
        resolve: &R,
        t_mono: MonoInstant,
        t_wall: WallMs,
        sink: &mut S,
    ) -> Result<(), WsError>
    where
        R: Fn(&str) -> Option<AssetId>,
        S: FnMut(MarketEvent),
    {
        // Feed throughput by channel; a no-op until a recorder is installed, so tests need no backend.
        match Self::parse(text)? {
            Self::Book(book) => {
                if let Some(asset) = resolve(&book.coin) {
                    vitals::Metrics::feed_event("book");
                    sink(book.normalize(asset, t_mono, t_wall)?);
                }
            }
            Self::Bbo(bbo) => {
                if let Some(asset) = resolve(&bbo.coin) {
                    vitals::Metrics::feed_event("bbo");
                    let bid = bbo.bbo[0].as_ref().and_then(|l| l.px.parse().ok());
                    let ask = bbo.bbo[1].as_ref().and_then(|l| l.px.parse().ok());
                    vitals::Metrics::bbo(&bbo.coin, bid, ask);
                    sink(bbo.normalize(asset, t_mono)?);
                }
            }
            Self::Trades(trades) => {
                if let Some(asset) = trades.first().and_then(|t| resolve(&t.coin)) {
                    WsTrade::normalize_batch(&trades, asset, t_mono)?
                        .into_iter()
                        .for_each(|event| {
                            vitals::Metrics::feed_event("trades");
                            sink(event);
                        });
                }
            }
            Self::AssetCtx(ctx) => {
                if let Some(asset) = resolve(&ctx.coin) {
                    vitals::Metrics::feed_event("asset_ctx");
                    sink(ctx.normalize(asset, t_mono)?);
                }
            }
            Self::OrderUpdates(orders) => {
                for event in WsOrder::normalize_batch(&orders, resolve, t_mono)? {
                    vitals::Metrics::feed_event("order_updates");
                    sink(event);
                }
            }
            Self::UserFills(fills) => {
                for event in fills.normalize(resolve, t_mono)? {
                    vitals::Metrics::feed_event("user_fills");
                    sink(event);
                }
            }
            Self::Other => {}
        }
        Ok(())
    }
}
