//! A decoded inbound WS message, dispatched on the `channel` field.

use crate::ws_asset_ctx::WsAssetCtx;
use crate::ws_bbo::WsBbo;
use crate::ws_book::WsBook;
use crate::ws_trade::WsTrade;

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
    /// Any other channel (subscriptionResponse, pong, user channels, ...).
    Other,
}
