//! The action sender — drains the egress channel and sends to the venue (HYPERLIQUID §3.3).

use std::collections::HashMap;
use std::time::Duration;

use base::Cloid;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc::Receiver;
use tokio::time::interval;
use tokio_tungstenite::tungstenite::Message;
use venue::VenueError;

use crate::ExchangeRequest;
use crate::Network;
use crate::Outcome;
use crate::PostRequest;

const PING: &str = r#"{"method":"ping"}"#;
const PING_PERIOD: Duration = Duration::from_secs(50);
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);
/// HL caps inflight `post` messages at 100 (HYPERLIQUID §3.3); hold strictly under it.
const MAX_INFLIGHT: u32 = 100;

/// Drains the egress channel of signed [`ExchangeRequest`]s from [`Execution`](crate::Execution) and
/// sends each over the WS `post` channel (HYPERLIQUID §3.3), correlating responses by id and holding
/// ≤100 inflight. It reconnects with backoff on disconnect while queued actions wait in the bounded
/// channel. [`submit_rest`](Self::submit_rest) is the REST fallback; automatic degrade is not wired.
pub struct ActionSender {
    egress: Receiver<ExchangeRequest>,
    network: Network,
    rest: reqwest::Client,
    next_id: u64,
    inflight: u32,
    /// Loops a rejected order's cloid back to the engine OMS (via the feedback ring) so it re-places
    /// the rung — supplied by the composition root, since the DAG forbids `hyperliquid` naming `engine`.
    on_reject: Box<dyn FnMut(Cloid) + Send>,
    /// Cloids sent under each inflight post `id`, to map a per-order rejection back to its order.
    inflight_cloids: HashMap<u64, Vec<Cloid>>,
}

impl ActionSender {
    /// Wire the sender to the `egress` channel [`Execution`](crate::Execution) feeds, the target
    /// `network`, and the `on_reject` callback (the composition root points it at the engine feedback
    /// ring, so a venue rejection reconciles the OMS — OMS §6).
    pub fn new(
        egress: Receiver<ExchangeRequest>,
        network: Network,
        on_reject: impl FnMut(Cloid) + Send + 'static,
    ) -> Self {
        Self {
            egress,
            network,
            rest: reqwest::Client::new(),
            next_id: 1,
            inflight: 0,
            on_reject: Box::new(on_reject),
            inflight_cloids: HashMap::new(),
        }
    }

    /// Drain and send forever, reconnecting with backoff on disconnect. Returns only when the egress
    /// channel closes (every `Execution` dropped → clean shutdown).
    pub async fn run(&mut self) -> Result<(), VenueError> {
        loop {
            match self.session().await {
                Ok(()) => return Ok(()),
                Err(error) => {
                    vitals::Metrics::ws_disconnect();
                    tracing::warn!(%error, "action ws session ended; reconnecting");
                    tokio::time::sleep(RECONNECT_BACKOFF).await;
                }
            }
        }
    }

    /// One connection: send queued actions while reading `post` responses and pinging, until the
    /// stream ends/errors (→ reconnect) or the egress channel closes (→ shutdown). The recv branch
    /// is gated on the inflight cap, so a full window pauses sending — not the engine — until
    /// responses free slots (HYPERLIQUID §3.3).
    async fn session(&mut self) -> Result<(), VenueError> {
        let (mut ws, _) = tokio_tungstenite::connect_async(self.network().ws_url())
            .await
            .map_err(|e| VenueError::Transport(e.into()))?;
        vitals::Metrics::ws_connect();
        // A fresh socket has no inflight posts — old id↔cloid correlations are lost with it.
        *self.inflight_mut() = 0;
        self.inflight_cloids_mut().clear();
        let mut ping = interval(PING_PERIOD);
        loop {
            tokio::select! {
                request = self.egress_mut().recv(), if self.inflight() < MAX_INFLIGHT => match request {
                    Some(request) => {
                        let id = self.next_id();
                        ws.send(Message::Text(PostRequest::frame(id, &request)))
                            .await
                            .map_err(|e| VenueError::Transport(e.into()))?;
                        self.inflight_cloids_mut().insert(id, request.cloids().to_vec());
                        *self.next_id_mut() += 1;
                        *self.inflight_mut() += 1;
                        tracing::debug!(id, "post sent");
                    }
                    None => return Ok(()),
                },
                message = ws.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        *self.inflight_mut() = self.inflight().saturating_sub(1);
                        self.handle_response(&text);
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(VenueError::Transport(e.into())),
                    None => return Err(VenueError::Transport("ws closed".into())),
                },
                _ = ping.tick() => {
                    ws.send(Message::Text(PING.to_string()))
                        .await
                        .map_err(|e| VenueError::Transport(e.into()))?;
                }
            }
        }
    }

    /// POST a request to the REST `/exchange` endpoint — the fallback when the WS `post` channel is
    /// unhealthy (HYPERLIQUID §3.3). Returns the venue's response body.
    pub async fn submit_rest(&self, request: &ExchangeRequest) -> Result<String, VenueError> {
        let response = self
            .rest()
            .post(format!("{}/exchange", self.network().rest_url()))
            .json(request)
            .send()
            .await
            .map_err(|e| VenueError::Transport(e.into()))?;
        response.text().await.map_err(|e| VenueError::Transport(e.into()))
    }

    /// Handle one `post` response: log each order outcome (rejections at `warn`, the rest at
    /// `debug`) and, for a rejection, loop the refused order's `cloid` back to the OMS via the
    /// reject callback so the rung is re-placed (OMS §6). The response `id` maps to the cloids
    /// recorded when the action was sent; statuses align with the orders in wire order.
    fn handle_response(&mut self, text: &str) {
        let (id, outcomes) = Outcome::parse_response(text);
        let cloids = id
            .and_then(|i| self.inflight_cloids_mut().remove(&i))
            .unwrap_or_default();
        if outcomes.is_empty() {
            tracing::debug!(?id, frame = %text, "post response (unclassified)");
            return;
        }
        for (i, outcome) in outcomes.into_iter().enumerate() {
            match outcome {
                Outcome::Resting(oid) => {
                    vitals::Metrics::order_resting();
                    tracing::debug!(?id, oid, "order resting");
                }
                Outcome::Filled => tracing::debug!(?id, "order filled (post ack)"),
                Outcome::Rejected(reason) => {
                    vitals::Metrics::order_rejected();
                    if let Some(cloid) = cloids.get(i).copied() {
                        tracing::warn!(?id, %reason, ?cloid, "venue rejected order");
                        (self.on_reject_mut())(cloid);
                    } else {
                        tracing::warn!(?id, %reason, "venue rejected order");
                    }
                }
            }
        }
    }

    fn egress_mut(&mut self) -> &mut Receiver<ExchangeRequest> {
        &mut self.egress
    }

    const fn inflight(&self) -> u32 {
        self.inflight
    }

    fn inflight_mut(&mut self) -> &mut u32 {
        &mut self.inflight
    }

    fn inflight_cloids_mut(&mut self) -> &mut HashMap<u64, Vec<Cloid>> {
        &mut self.inflight_cloids
    }

    const fn network(&self) -> Network {
        self.network
    }

    const fn next_id(&self) -> u64 {
        self.next_id
    }

    fn next_id_mut(&mut self) -> &mut u64 {
        &mut self.next_id
    }

    fn on_reject_mut(&mut self) -> &mut Box<dyn FnMut(Cloid) + Send> {
        &mut self.on_reject
    }

    const fn rest(&self) -> &reqwest::Client {
        &self.rest
    }
}
