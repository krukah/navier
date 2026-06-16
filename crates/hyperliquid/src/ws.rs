//! The live market-data WS reader (control plane).
//!
//! Connects to the HL WebSocket, subscribes the universe at full L2 resolution, keeps the
//! link alive with a ~50s ping (server idles out at 60s, HYPERLIQUID §10), and on every
//! text frame parses → normalizes → pushes a `MarketEvent` to a sink. Reconnects with
//! backoff; because `l2Book` resends a full snapshot each message, the book reseeds itself
//! on reconnect (user-channel resync lands with the write path, Phase 3).
//!
//! The sink is a plain `FnMut(MarketEvent)` — the control plane pushes synchronously onto
//! the ingress ring (engine slice). The message handler ([`handle_message`]) and the read
//! loop ([`pump`]) are decoupled from the socket so they unit-test without a connection;
//! `coin → AssetId` resolution and the clocks are injected.

use std::time::Duration;

use base::{AssetId, Clock, MonoInstant, WallClock, WallMs};
use futures_util::{SinkExt, Stream, StreamExt};
use tokio::time::interval;
use tokio_tungstenite::tungstenite::Message;
use venue::MarketEvent;

use crate::*;

const PING: &str = r#"{"method":"ping"}"#;
const PING_PERIOD: Duration = Duration::from_secs(50);
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);

/// Errors from the WS reader. Per-frame parse/normalize failures are handled defensively
/// in [`pump`] (logged-and-skipped, never fatal — CONVENTIONS §2); these surface only for
/// the connection lifecycle.
#[derive(thiserror::Error, Debug)]
pub enum WsError {
    /// A frame failed to parse.
    #[error(transparent)]
    Parse(#[from] ParseError),

    /// A parsed frame failed to normalize.
    #[error(transparent)]
    Normalize(#[from] NormalizeError),

    /// The WebSocket transport failed; the caller reconnects.
    #[error("websocket transport: {0}")]
    Transport(String),
}

/// Parse one WS text frame and push its normalized `MarketEvent`s to `sink`. `resolve`
/// maps the frame's coin to an `AssetId` (frames for unknown coins are dropped). Pure and
/// synchronous — the unit-testable core of the reader.
pub fn handle_message<R, S>(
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
    match parse_message(text)? {
        Inbound::Book(book) => {
            if let Some(asset) = resolve(&book.coin) {
                sink(normalize_book(&book, asset, t_mono, t_wall)?);
            }
        }
        Inbound::Bbo(bbo) => {
            if let Some(asset) = resolve(&bbo.coin) {
                sink(normalize_bbo(&bbo, asset, t_mono)?);
            }
        }
        Inbound::Trades(trades) => {
            if let Some(asset) = trades.first().and_then(|t| resolve(&t.coin)) {
                normalize_trades(&trades, asset, t_mono)?
                    .into_iter()
                    .for_each(sink);
            }
        }
        Inbound::Other => {}
    }
    Ok(())
}

/// Drain a stream of WS messages, handling each text frame. A single malformed frame is
/// skipped, not fatal (CONVENTIONS §2); the stream ending (clean or transport error) ends
/// the pump. Decoupled from the socket so a fake stream drives it in tests.
pub async fn pump<St, R, C, W, S>(
    mut stream: St,
    resolve: &R,
    clock: &C,
    wall: &W,
    sink: &mut S,
) -> Result<(), WsError>
where
    St: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    R: Fn(&str) -> Option<AssetId>,
    C: Clock,
    W: WallClock,
    S: FnMut(MarketEvent),
{
    while let Some(message) = stream.next().await {
        if let Message::Text(text) = message.map_err(|e| WsError::Transport(e.to_string()))? {
            // Defensive: one bad frame must not kill the feed (CONVENTIONS §2).
            let _ = handle_message(&text, resolve, clock.now_mono(), wall.now_unix_ms(), sink);
        }
    }
    Ok(())
}

/// Run the market-data reader forever: connect, subscribe `coins`, ping, pump, and
/// reconnect with backoff on any disconnect. Returns only if the task is cancelled.
///
/// Integration-level glue — exercised against a live/testnet endpoint, not unit tests.
pub async fn run<R, C, W, S>(
    endpoint: String,
    coins: Vec<String>,
    resolve: R,
    clock: C,
    wall: W,
    mut sink: S,
) where
    R: Fn(&str) -> Option<AssetId>,
    C: Clock,
    W: WallClock,
    S: FnMut(MarketEvent),
{
    loop {
        if let Err(e) = session(&endpoint, &coins, &resolve, &clock, &wall, &mut sink).await {
            // No tracing dep yet; surface on stderr until telemetry lands (CONVENTIONS §5).
            eprintln!("ws session ended: {e}; reconnecting in {RECONNECT_BACKOFF:?}");
        }
        tokio::time::sleep(RECONNECT_BACKOFF).await;
    }
}

/// One connection: subscribe, then read frames while pinging on a timer until the stream
/// ends or errors. Uses one unsplit `WebSocketStream` driven by `select!` — polling it for
/// reads also flushes the protocol pongs tokio-tungstenite queues, which a split read half
/// cannot do (the cause of a silent post-first-frame stall).
async fn session<R, C, W, S>(
    endpoint: &str,
    coins: &[String],
    resolve: &R,
    clock: &C,
    wall: &W,
    sink: &mut S,
) -> Result<(), WsError>
where
    R: Fn(&str) -> Option<AssetId>,
    C: Clock,
    W: WallClock,
    S: FnMut(MarketEvent),
{
    let (mut ws, _) = tokio_tungstenite::connect_async(endpoint)
        .await
        .map_err(|e| WsError::Transport(e.to_string()))?;
    for coin in coins {
        for sub in [
            subscribe_l2book(coin),
            subscribe_bbo(coin),
            subscribe_trades(coin),
        ] {
            ws.send(Message::Text(sub))
                .await
                .map_err(|e| WsError::Transport(e.to_string()))?;
        }
    }
    let mut ping = interval(PING_PERIOD);
    loop {
        tokio::select! {
            message = ws.next() => match message {
                // One bad frame is skipped, not fatal (CONVENTIONS §2).
                Some(Ok(Message::Text(text))) => {
                    let _ = handle_message(&text, resolve, clock.now_mono(), wall.now_unix_ms(), sink);
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(WsError::Transport(e.to_string())),
                None => return Ok(()),
            },
            _ = ping.tick() => {
                ws.send(Message::Text(PING.to_string())).await.map_err(|e| WsError::Transport(e.to_string()))?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{ManualClock, Side};

    struct FixedWall(u64);
    impl WallClock for FixedWall {
        fn now_unix_ms(&self) -> WallMs {
            WallMs(self.0)
        }
    }

    fn resolver(coin: &str) -> Option<AssetId> {
        match coin {
            "BTC" => Some(AssetId::new(0)),
            "SOL" => Some(AssetId::new(2)),
            _ => None,
        }
    }

    #[test]
    fn handle_message_pushes_normalized_events() {
        let mut out = Vec::new();
        let trades = r#"{"channel":"trades","data":[
            {"coin":"SOL","side":"B","px":"142.1","sz":"3.0","time":1},
            {"coin":"SOL","side":"A","px":"142.0","sz":"1.0","time":2}]}"#;
        handle_message(trades, &resolver, MonoInstant(7), WallMs(9), &mut |e| {
            out.push(e)
        })
        .unwrap();
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], MarketEvent::Trade { trade, .. } if trade.aggressor == Side::Bid));
    }

    #[test]
    fn handle_message_drops_unknown_coins() {
        let mut out = Vec::new();
        let bbo = r#"{"channel":"bbo","data":{"coin":"DOGE","time":1,"bbo":[{"px":"1.0","sz":"1.0","n":1},null]}}"#;
        handle_message(bbo, &resolver, MonoInstant(0), WallMs(0), &mut |e| {
            out.push(e)
        })
        .unwrap();
        assert!(out.is_empty());
    }

    #[tokio::test]
    async fn pump_drains_a_stream_and_skips_garbage() {
        let frames = vec![
            Ok(Message::Text(
                r#"{"channel":"bbo","data":{"coin":"BTC","time":1,"bbo":[{"px":"104250.0","sz":"1.5","n":3},null]}}"#
                    .to_string(),
            )),
            Ok(Message::Text("not json".to_string())), // skipped, not fatal
            Ok(Message::Ping(Vec::new())),             // non-text, ignored
        ];
        let mut out = Vec::new();
        pump(
            futures_util::stream::iter(frames),
            &resolver,
            &ManualClock::new(0),
            &FixedWall(0),
            &mut |e| out.push(e),
        )
        .await
        .unwrap();
        assert_eq!(out.len(), 1);
        assert!(matches!(out[0], MarketEvent::Bbo { .. }));
    }

    // Hits the live Hyperliquid WS (read-only public data). Excluded from the normal
    // suite; run explicitly: `cargo test -p hyperliquid -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "live network: connects to wss://api.hyperliquid.xyz"]
    async fn smoke_live_btc_feed() {
        let (stream, _) = tokio_tungstenite::connect_async("wss://api.hyperliquid.xyz/ws")
            .await
            .expect("connect to Hyperliquid");
        let (mut write, read) = stream.split();
        for sub in [
            subscribe_l2book("BTC"),
            subscribe_bbo("BTC"),
            subscribe_trades("BTC"),
        ] {
            write.send(Message::Text(sub)).await.expect("subscribe");
        }
        let mut count = 0usize;
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            pump(
                read,
                &resolver,
                &ManualClock::new(0),
                &FixedWall(0),
                &mut |_| count += 1,
            ),
        )
        .await;
        println!("smoke: received {count} normalized BTC events in 10s");
        assert!(count > 0, "expected >0 events from the live BTC feed");
    }
}
