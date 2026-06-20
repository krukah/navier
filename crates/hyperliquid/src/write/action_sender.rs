//! The action sender — drains the egress channel and sends to the venue (HYPERLIQUID §3.3).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc::Receiver;
use tokio::time::interval;
use tokio_tungstenite::tungstenite::Message;
use venue::VenueError;

use crate::write::ExchangeRequest;
use crate::write::Network;
use crate::write::PostRequest;

const PING: &str = r#"{"method":"ping"}"#;
const PING_PERIOD: Duration = Duration::from_secs(50);
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);
/// HL caps inflight `post` messages at 100 (HYPERLIQUID §3.3); hold strictly under it.
const MAX_INFLIGHT: u32 = 100;

/// Drains the egress channel of signed [`ExchangeRequest`]s — produced by
/// [`Execution`](crate::Execution) on the control plane — and sends each to the venue over the WS
/// `post` channel (HYPERLIQUID §3.3), correlating responses by id and holding ≤100 inflight. On any
/// disconnect it reconnects with backoff; queued actions wait in the bounded channel (backpressure),
/// so the decision path never blocks on the wire. REST `/exchange` ([`submit_rest`](Self::submit_rest))
/// is the documented fallback when the `post` channel is unhealthy — wiring it as the automatic
/// degrade is a follow-up. Live glue, exercised against testnet; only the pure framing/correlation
/// (`post_frame`/`post_response_id`) is unit-tested, mirroring the read-path [`Reader`](crate::Reader).
pub struct ActionSender {
    egress: Receiver<ExchangeRequest>,
    network: Network,
    rest: reqwest::Client,
    next_id: u64,
    inflight: u32,
}

impl ActionSender {
    /// Wire the sender to the `egress` channel [`Execution`](crate::Execution) feeds and the target
    /// `network`.
    pub fn new(egress: Receiver<ExchangeRequest>, network: Network) -> Self {
        Self {
            egress,
            network,
            rest: reqwest::Client::new(),
            next_id: 1,
            inflight: 0,
        }
    }

    /// Drain and send forever, reconnecting with backoff on disconnect. Returns only when the egress
    /// channel closes (every `Execution` dropped → clean shutdown).
    pub async fn run(&mut self) -> Result<(), VenueError> {
        loop {
            match self.session().await {
                Ok(()) => return Ok(()),
                Err(error) => {
                    vitals::metrics::ws_disconnect();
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
        let (mut ws, _) = tokio_tungstenite::connect_async(self.network.ws_url())
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        vitals::metrics::ws_connect();
        let mut ping = interval(PING_PERIOD);
        loop {
            tokio::select! {
                request = self.egress.recv(), if self.inflight < MAX_INFLIGHT => match request {
                    Some(request) => {
                        let frame = post_frame(self.next_id, &request);
                        self.next_id += 1;
                        ws.send(Message::Text(frame))
                            .await
                            .map_err(|e| VenueError::Transport(e.to_string()))?;
                        self.inflight += 1;
                    }
                    None => return Ok(()),
                },
                message = ws.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        self.inflight = self.inflight.saturating_sub(1);
                        match post_response_id(&text) {
                            Some(id) => tracing::debug!(id, "post response"),
                            None => tracing::debug!(frame = %text, "post response (unparsed)"),
                        }
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(VenueError::Transport(e.to_string())),
                    None => return Err(VenueError::Transport("ws closed".into())),
                },
                _ = ping.tick() => {
                    ws.send(Message::Text(PING.to_string()))
                        .await
                        .map_err(|e| VenueError::Transport(e.to_string()))?;
                }
            }
        }
    }

    /// POST a request to the REST `/exchange` endpoint — the fallback when the WS `post` channel is
    /// unhealthy (HYPERLIQUID §3.3). Returns the venue's response body.
    pub async fn submit_rest(&self, request: &ExchangeRequest) -> Result<String, VenueError> {
        let response = self
            .rest
            .post(format!("{}/exchange", self.network.rest_url()))
            .json(request)
            .send()
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        response
            .text()
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))
    }
}

/// Wrap a signed request in the WS `post` frame under correlation `id`:
/// `{method:"post", id, request:{type:"action", payload:<ExchangeRequest>}}` (HYPERLIQUID §3.3).
fn post_frame(id: u64, request: &ExchangeRequest) -> String {
    serde_json::to_string(&PostRequest::new(id, request.clone())).unwrap_or_default()
}

/// The `id` of a WS `post`-channel response, for inflight correlation. The frame is
/// `{"channel":"post","data":{"id":n,"response":{…}}}` — **TODO-VERIFY** the exact response shape and
/// the accept/reject payload against the live venue; the authoritative order state still arrives via
/// `orderUpdates` on the read path.
fn post_response_id(text: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value.get("data")?.get("id")?.as_u64()
}

// Leaf-private helpers (`post_frame`/`post_response_id`) are tested inline — the `src/tests/` tree
// reaches only the public/`pub(crate)` surface (CONVENTIONS), so these stay here.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::{AgentWallet, L1Action, ScheduleCancelAction};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn request() -> ExchangeRequest {
        let wallet = AgentWallet::from_hex(KEY, Network::Testnet).unwrap();
        let action = L1Action::ScheduleCancel(ScheduleCancelAction::new(None));
        ExchangeRequest::sign(&wallet, action, 0, None, None).unwrap()
    }

    #[test]
    fn post_frame_wraps_the_action_under_a_correlation_id() {
        let value: serde_json::Value = serde_json::from_str(&post_frame(7, &request())).unwrap();
        assert_eq!(value["method"], "post");
        assert_eq!(value["id"], 7);
        assert_eq!(value["request"]["type"], "action");
        assert_eq!(
            value["request"]["payload"]["action"]["type"],
            "scheduleCancel"
        );
    }

    #[test]
    fn post_response_id_extracts_the_correlation_id() {
        let response = r#"{"channel":"post","data":{"id":42,"response":{"type":"action"}}}"#;
        assert_eq!(post_response_id(response), Some(42));
        assert_eq!(post_response_id("not json"), None);
        assert_eq!(
            post_response_id(r#"{"channel":"subscriptionResponse"}"#),
            None
        );
    }
}
