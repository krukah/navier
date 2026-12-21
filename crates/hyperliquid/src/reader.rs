//! The live market-data WS reader (control plane). It connects, subscribes the universe at full
//! L2 resolution, pings every ~50s (the server idles out at 60s), and reconnects with backoff;
//! since `l2Book` resends a full snapshot each message, the book reseeds itself
//! on reconnect. [`Inbound::handle`] is the pure per-frame core, testable without a socket.

use std::time::Duration;

use base::{AssetId, Clock, WallClock};
use futures_util::{SinkExt, Stream, StreamExt};
use tokio::time::interval;
use tokio_tungstenite::tungstenite::Message;
use venue::MarketEvent;

use crate::*;

const PING: &str = r#"{"method":"ping"}"#;
const PING_PERIOD: Duration = Duration::from_secs(50);
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);

/// The market-data reader: the resolution, clocks, and sink that every read threads,
/// gathered once so the read loop carries no wiring.
pub struct Reader<R, C, W, S> {
    resolve: R,
    clock: C,
    wall: W,
    sink: S,
    user: Option<String>,
}

impl<R, C, W, S> Reader<R, C, W, S> {
    const fn user(&self) -> Option<&String> {
        self.user.as_ref()
    }

    fn user_mut(&mut self) -> &mut Option<String> {
        &mut self.user
    }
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
    #[must_use]
    pub fn with_user(mut self, user: impl Into<String>) -> Self {
        *self.user_mut() = Some(user.into());
        self
    }

    /// Read `endpoint` for `coins` forever, reconnecting with backoff on any disconnect.
    /// Returns only if the task is cancelled. Integration-level glue — exercised against a
    /// live/testnet endpoint, not unit tests.
    pub async fn run(&mut self, endpoint: &str, coins: &[String]) -> ! {
        let mut attempt: u64 = 0;
        loop {
            if attempt > 0 {
                vitals::Metrics::ws_reconnect();
                tracing::debug!(attempt, backoff = ?RECONNECT_BACKOFF, "ws reconnecting");
            }
            attempt += 1;
            match self.session(endpoint, coins).await {
                Ok(()) => tracing::warn!("ws session closed; reconnecting"),
                Err(error) => tracing::warn!(%error, "ws session ended; reconnecting"),
            }
            vitals::Metrics::ws_disconnect();
            tokio::time::sleep(RECONNECT_BACKOFF).await;
        }
    }

    /// Drain a stream of WS messages, handling each text frame. A single malformed frame
    /// is skipped, not fatal. Decoupled from the socket so a fake stream
    /// drives it in tests.
    pub async fn pump<St>(&mut self, mut stream: St) -> Result<(), WsError>
    where
        St: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    {
        while let Some(message) = stream.next().await {
            if let Message::Text(text) = message? {
                self.handle(&text);
            }
        }
        Ok(())
    }

    /// Handle one text frame; a malformed frame is dropped. Destructures `self` so the sink
    /// borrows mutably beside the resolution and clocks.
    fn handle(&mut self, text: &str) {
        let Self {
            resolve,
            clock,
            wall,
            sink,
            ..
        } = self;
        let _ = Inbound::handle(text, resolve, clock.now(), wall.now_unix_ms(), sink);
    }

    /// One connection: subscribe, then read frames while pinging on a timer until the
    /// stream ends or errors. One unsplit `WebSocketStream` driven by `select!` — polling
    /// it for reads also flushes the protocol pongs tokio-tungstenite queues, which a split
    /// read half cannot do (the cause of a silent post-first-frame stall).
    async fn session(&mut self, endpoint: &str, coins: &[String]) -> Result<(), WsError> {
        let (mut ws, _) = tokio_tungstenite::connect_async(endpoint).await?;
        vitals::Metrics::ws_connect();
        tracing::debug!(endpoint, coins = coins.len(), "ws connected; subscribing");
        for coin in coins {
            for sub in [
                Subscription::l2book(coin),
                Subscription::bbo(coin),
                Subscription::trades(coin),
                Subscription::asset_ctx(coin),
            ] {
                ws.send(Message::Text(sub)).await?;
            }
        }
        // Our own order/fill loopback (HYPERLIQUID §3), keyed by the account address — only when
        // configured (market-data-only otherwise).
        if let Some(user) = self.user() {
            for sub in [
                UserSubscription::order_updates(user),
                UserSubscription::user_fills(user),
            ] {
                ws.send(Message::Text(sub)).await?;
            }
        }
        let mut ping = interval(PING_PERIOD);
        loop {
            tokio::select! {
                message = ws.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        self.handle(&text);
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(e.into()),
                    None => return Ok(()),
                },
                _ = ping.tick() => {
                    ws.send(Message::Text(PING.to_string())).await?;
                }
            }
        }
    }
}
