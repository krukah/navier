//! Deserialization of the market-data WS frames we consume (HYPERLIQUID §2). Shapes
//! mirror the documented `WsBook`/`WsBbo`/`WsTrade`; prices/sizes stay as strings here
//! and are normalized to `navier-core` newtypes in [`crate::normalize`].

use serde::Deserialize;

/// One aggregated L2 level as sent on the wire (`px`/`sz` are decimal strings; `n` is the
/// number of orders aggregated at the level).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsLevel {
    /// Price, decimal string.
    pub px: String,
    /// Size, decimal string.
    pub sz: String,
    /// Number of orders aggregated at this level.
    pub n: u32,
}

/// `l2Book` frame: `levels` is a two-element array `[bids, asks]`, each best-first.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsBook {
    /// Coin symbol.
    pub coin: String,
    /// Venue-supplied time (ms).
    pub time: u64,
    /// `[bids, asks]`.
    pub levels: [Vec<WsLevel>; 2],
}

/// `bbo` frame: `bbo` is `[bid | null, ask | null]`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsBbo {
    /// Coin symbol.
    pub coin: String,
    /// Venue-supplied time (ms).
    pub time: u64,
    /// `[bid, ask]`, either side possibly absent.
    pub bbo: [Option<WsLevel>; 2],
}

/// `trades` frame element: one public print. `side` is the aggressor (`"B"` buy / `"A"`
/// sell).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsTrade {
    /// Coin symbol.
    pub coin: String,
    /// Aggressor side, `"B"` or `"A"`.
    pub side: String,
    /// Price, decimal string.
    pub px: String,
    /// Size, decimal string.
    pub sz: String,
    /// Venue-supplied time (ms).
    pub time: u64,
}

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
    /// Any other channel (subscriptionResponse, pong, user channels, ...).
    Other,
}

/// Errors decoding a WS frame.
#[derive(thiserror::Error, Debug)]
pub enum ParseError {
    /// The frame was not valid JSON, or the data did not match the channel's schema.
    #[error("malformed WS frame: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Deserialize)]
struct Envelope {
    channel: String,
    data: serde_json::Value,
}

/// Parse one WS text frame, dispatching on its `channel` to the typed payload.
pub fn parse_message(text: &str) -> Result<Inbound, ParseError> {
    let envelope: Envelope = serde_json::from_str(text)?;
    Ok(match envelope.channel.as_str() {
        "l2Book" => Inbound::Book(serde_json::from_value(envelope.data)?),
        "bbo" => Inbound::Bbo(serde_json::from_value(envelope.data)?),
        "trades" => Inbound::Trades(serde_json::from_value(envelope.data)?),
        _ => Inbound::Other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_l2book_frame() {
        let text = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000000,
            "levels":[[{"px":"104250.0","sz":"1.5","n":3}],[{"px":"104251.0","sz":"2.0","n":1}]]}}"#;
        let Inbound::Book(book) = parse_message(text).unwrap() else {
            panic!("expected a book frame");
        };
        assert_eq!(book.coin, "BTC");
        assert_eq!(book.levels[0][0].px, "104250.0");
        assert_eq!(book.levels[1][0].sz, "2.0");
    }

    #[test]
    fn parses_a_one_sided_bbo() {
        let text = r#"{"channel":"bbo","data":{"coin":"ETH","time":1,
            "bbo":[{"px":"3000.0","sz":"5.0","n":2},null]}}"#;
        let Inbound::Bbo(bbo) = parse_message(text).unwrap() else {
            panic!("expected a bbo frame");
        };
        assert!(bbo.bbo[0].is_some());
        assert!(bbo.bbo[1].is_none());
    }

    #[test]
    fn parses_a_trades_batch() {
        let text = r#"{"channel":"trades","data":[
            {"coin":"SOL","side":"B","px":"142.1","sz":"3.0","time":1},
            {"coin":"SOL","side":"A","px":"142.0","sz":"1.0","time":2}]}"#;
        let Inbound::Trades(trades) = parse_message(text).unwrap() else {
            panic!("expected a trades frame");
        };
        assert_eq!(trades.len(), 2);
        assert_eq!(trades[1].side, "A");
    }

    #[test]
    fn unknown_channels_are_other() {
        let text = r#"{"channel":"subscriptionResponse","data":{"whatever":1}}"#;
        assert_eq!(parse_message(text).unwrap(), Inbound::Other);
    }
}
