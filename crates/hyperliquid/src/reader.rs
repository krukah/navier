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
                let bid = bbo.bbo[0].as_ref().and_then(|l| l.px.parse().ok());
                let ask = bbo.bbo[1].as_ref().and_then(|l| l.px.parse().ok());
                vitals::metrics::bbo(&bbo.coin, bid, ask);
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
        Inbound::OrderUpdates(orders) => {
            for event in normalize_order_updates(&orders, resolve, t_mono)? {
                vitals::metrics::feed_event("order_updates");
                sink(event);
            }
        }
        Inbound::UserFills(fills) => {
            for event in normalize_user_fills(&fills, resolve, t_mono)? {
                vitals::metrics::feed_event("user_fills");
                sink(event);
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
    user: Option<String>,
}

impl<R, C, W, S> Reader<R, C, W, S>
where
    R: Fn(&str) -> Option<AssetId>,
    C: Clock,
    W: WallClock,
    S: FnMut(MarketEvent),
{
    /// Gather the reader's context (market-data only until [`with_user`](Self::with_user)).
    pub fn new(resolve: R, clock: C, wall: W, sink: S) -> Self {
        Self {
            resolve,
            clock,
            wall,
            sink,
            user: None,
        }
    }

    /// Also subscribe the user channels (`orderUpdates`/`userFills`) for the account `user`
    /// address — our own order/fill loopback (HYPERLIQUID §3). Without it the reader is
    /// market-data only.
    pub fn with_user(mut self, user: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self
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
        // Our own order/fill loopback (HYPERLIQUID §3), keyed by the account address — only when
        // configured (market-data-only otherwise).
        if let Some(user) = &self.user {
            for sub in [subscribe_order_updates(user), subscribe_user_fills(user)] {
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
