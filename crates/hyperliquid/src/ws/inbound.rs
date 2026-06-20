//! A decoded inbound WS message, dispatched on the `channel` field.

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
