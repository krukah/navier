//! The live market-data WS reader (control plane).
//!
//! [`Reader`] bundles the things every read threads — coin→`AssetId` resolution, the edge
//! clocks, and the event sink — so `run`/`pump` read as prose instead of re-threading four
//! generics. It connects, subscribes the universe at full L2 resolution, keeps the link
//! alive with a ~50s ping (server idles out at 60s, HYPERLIQUID §10), and reconnects with
//! backoff; because `l2Book` resends a full snapshot each message, the book reseeds itself
//! on reconnect (user-channel resync lands with the write path, Phase 3).
//!
//! [`handle_message`] is the pure per-frame core (parse → resolve → normalize → push); it
//! stays a free function so it unit-tests without a socket and stamps explicitly.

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

/// Parse one WS text frame and push its normalized `MarketEvent`s to `sink`. `resolve`
/// maps the frame's coin to an `AssetId` (frames for unknown coins are dropped). Pure and
/// synchronous — the parity-relevant core, stamped by the caller.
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
    // Feed throughput by channel (CONVENTIONS §5). A no-op until the recorder is installed,
    // so the pure per-frame core stays drivable in tests without a telemetry backend.
    match parse_message(text)? {
        Inbound::Book(book) => {
            if let Some(asset) = resolve(&book.coin) {
                vitals::metrics::feed_event("book");
                sink(normalize_book(&book, asset, t_mono, t_wall)?);
            }
        }
        Inbound::Bbo(bbo) => {
            if let Some(asset) = resolve(&bbo.coin) {
                vitals::metrics::feed_event("bbo");
                sink(normalize_bbo(&bbo, asset, t_mono)?);
            }
        }
        Inbound::Trades(trades) => {
            if let Some(asset) = trades.first().and_then(|t| resolve(&t.coin)) {
                let events = normalize_trades(&trades, asset, t_mono)?;
                events.into_iter().for_each(|e| {
                    vitals::metrics::feed_event("trades");
                    sink(e);
                });
            }
        }
        Inbound::AssetCtx(ctx) => {
            if let Some(asset) = resolve(&ctx.coin) {
                vitals::metrics::feed_event("asset_ctx");
                sink(normalize_asset_ctx(&ctx, asset, t_mono)?);
            }
        }
        Inbound::Other => {}
    }
    Ok(())
}

/// The market-data reader: the resolution, clocks, and sink that every read threads,
/// gathered once so the read loop carries no wiring.
pub struct Reader<R, C, W, S> {
    resolve: R,
    clock: C,
    wall: W,
    sink: S,
}

impl<R, C, W, S> Reader<R, C, W, S>
where
    R: Fn(&str) -> Option<AssetId>,
    C: Clock,
    W: WallClock,
    S: FnMut(MarketEvent),
{
    /// Gather the reader's context.
    pub fn new(resolve: R, clock: C, wall: W, sink: S) -> Self {
        Self {
            resolve,
            clock,
            wall,
            sink,
        }
    }

    /// Read `endpoint` for `coins` forever, reconnecting with backoff on any disconnect.
    /// Returns only if the task is cancelled. Integration-level glue — exercised against a
    /// live/testnet endpoint, not unit tests.
    pub async fn run(&mut self, endpoint: &str, coins: &[String]) -> ! {
        let mut attempt: u64 = 0;
        loop {
            if attempt > 0 {
                vitals::metrics::ws_reconnect();
                tracing::info!(attempt, backoff = ?RECONNECT_BACKOFF, "ws reconnecting");
            }
            attempt += 1;
            match self.session(endpoint, coins).await {
                Ok(()) => tracing::warn!("ws session closed; reconnecting"),
                Err(error) => tracing::warn!(%error, "ws session ended; reconnecting"),
            }
            vitals::metrics::ws_disconnect();
            tokio::time::sleep(RECONNECT_BACKOFF).await;
        }
    }

    /// Drain a stream of WS messages, handling each text frame. A single malformed frame
    /// is skipped, not fatal (CONVENTIONS §2). Decoupled from the socket so a fake stream
    /// drives it in tests.
    pub async fn pump<St>(&mut self, mut stream: St) -> Result<(), WsError>
    where
        St: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    {
        while let Some(message) = stream.next().await {
            if let Message::Text(text) = message.map_err(|e| WsError::Transport(e.to_string()))? {
                let _ = handle_message(
                    &text,
                    &self.resolve,
                    self.clock.now(),
                    self.wall.now_unix_ms(),
                    &mut self.sink,
                );
            }
        }
        Ok(())
    }

    /// One connection: subscribe, then read frames while pinging on a timer until the
    /// stream ends or errors. One unsplit `WebSocketStream` driven by `select!` — polling
    /// it for reads also flushes the protocol pongs tokio-tungstenite queues, which a split
    /// read half cannot do (the cause of a silent post-first-frame stall).
    async fn session(&mut self, endpoint: &str, coins: &[String]) -> Result<(), WsError> {
        let (mut ws, _) = tokio_tungstenite::connect_async(endpoint)
            .await
            .map_err(|e| WsError::Transport(e.to_string()))?;
        vitals::metrics::ws_connect();
        tracing::info!(endpoint, coins = coins.len(), "ws connected; subscribing");
        for coin in coins {
            for sub in [
                subscribe_l2book(coin),
                subscribe_bbo(coin),
                subscribe_trades(coin),
                subscribe_asset_ctx(coin),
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
                    Some(Ok(Message::Text(text))) => {
                        let _ = handle_message(
                            &text,
                            &self.resolve,
                            self.clock.now(),
                            self.wall.now_unix_ms(),
                            &mut self.sink,
                        );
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{ManualClock, Side};

    struct FixedWall(u64);
    impl WallClock for FixedWall {
        fn now_unix_ms(&self) -> WallMs {
            WallMs::new(self.0)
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
        handle_message(
            trades,
            &resolver,
            MonoInstant::new(7),
            WallMs::new(9),
            &mut |e| out.push(e),
        )
        .unwrap();
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], MarketEvent::Trade { trade, .. } if trade.aggressor == Side::Bid));
    }

    #[test]
    fn handle_message_drops_unknown_coins() {
        let mut out = Vec::new();
        let bbo = r#"{"channel":"bbo","data":{"coin":"DOGE","time":1,"bbo":[{"px":"1.0","sz":"1.0","n":1},null]}}"#;
        handle_message(
            bbo,
            &resolver,
            MonoInstant::new(0),
            WallMs::new(0),
            &mut |e| out.push(e),
        )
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
            Ok(Message::Text("not json".to_string())),
            Ok(Message::Ping(Vec::new())),
        ];
        let mut out = Vec::new();
        Reader::new(resolver, ManualClock::new(0), FixedWall(0), |e| out.push(e))
            .pump(futures_util::stream::iter(frames))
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
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        let mut reader = Reader::new(resolver, ManualClock::new(0), FixedWall(0), move |_| {
            seen.fetch_add(1, Relaxed);
        });
        let _ = tokio::time::timeout(
            Duration::from_secs(10),
            reader.run("wss://api.hyperliquid.xyz/ws", &["BTC".to_string()]),
        )
        .await;
        let n = count.load(Relaxed);
        println!("smoke: received {n} normalized BTC events in 10s");
        assert!(n > 0, "expected >0 events from the live BTC feed");
    }
}
