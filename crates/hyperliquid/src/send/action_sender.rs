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
use crate::PostRequest;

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
/// (`post_frame`/`post_outcomes`) is unit-tested, mirroring the read-path [`Reader`](crate::Reader).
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
        // A fresh socket has no inflight posts — old id↔cloid correlations are lost with it.
        self.inflight = 0;
        self.inflight_cloids.clear();
        let mut ping = interval(PING_PERIOD);
        loop {
            tokio::select! {
                request = self.egress.recv(), if self.inflight < MAX_INFLIGHT => match request {
                    Some(request) => {
                        let id = self.next_id;
                        ws.send(Message::Text(post_frame(id, &request)))
                            .await
                            .map_err(|e| VenueError::Transport(e.to_string()))?;
                        self.inflight_cloids.insert(id, request.cloids().to_vec());
                        self.next_id += 1;
                        self.inflight += 1;
                        tracing::debug!(id, "post sent");
                    }
                    None => return Ok(()),
                },
                message = ws.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        self.inflight = self.inflight.saturating_sub(1);
                        self.handle_response(&text);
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

    /// Handle one `post` response: log each order outcome (rejections at `warn`, rests at `debug`,
    /// fills at `info`) and, for a rejection, loop the refused order's `cloid` back to the OMS via the
    /// reject callback so the rung is re-placed (OMS §6). The response `id` maps to the cloids
    /// recorded when the action was sent; statuses align with the orders in wire order.
    fn handle_response(&mut self, text: &str) {
        let (id, outcomes) = post_outcomes(text);
        let cloids = id
            .and_then(|i| self.inflight_cloids.remove(&i))
            .unwrap_or_default();
        if outcomes.is_empty() {
            tracing::debug!(?id, frame = %text, "post response (unclassified)");
            return;
        }
        for (i, outcome) in outcomes.into_iter().enumerate() {
            match outcome {
                Outcome::Resting(oid) => {
                    vitals::metrics::order_resting();
                    tracing::debug!(?id, oid, "order resting");
                }
                Outcome::Filled => tracing::info!(?id, "order filled (post ack)"),
                Outcome::Rejected(reason) => {
                    vitals::metrics::order_rejected();
                    match cloids.get(i).copied() {
                        Some(cloid) => {
                            tracing::warn!(?id, %reason, ?cloid, "venue rejected order");
                            (self.on_reject)(cloid);
                        }
                        None => tracing::warn!(?id, %reason, "venue rejected order"),
                    }
                }
            }
        }
    }
}

/// Wrap a signed request in the WS `post` frame under correlation `id`:
/// `{method:"post", id, request:{type:"action", payload:<ExchangeRequest>}}` (HYPERLIQUID §3.3).
fn post_frame(id: u64, request: &ExchangeRequest) -> String {
    serde_json::to_string(&PostRequest::new(id, request.clone())).unwrap_or_default()
}

/// One order's outcome parsed from a `post` response. The exact envelope is **TODO-VERIFY**, so the
/// parse is defensive: it recurses to the `statuses` array (order action) and also catches a
/// top-level `{"status":"err",…}`. Authoritative order state still arrives via `orderUpdates`.
#[derive(Debug, PartialEq)]
enum Outcome {
    Resting(u64),
    Filled,
    Rejected(String),
}

/// The correlation id and per-order outcomes of a WS `post`-channel response
/// (`{"channel":"post","data":{"id":n,"response":{…}}}`).
fn post_outcomes(text: &str) -> (Option<u64>, Vec<Outcome>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return (None, Vec::new());
    };
    let id = value
        .pointer("/data/id")
        .and_then(serde_json::Value::as_u64);
    let mut outcomes = Vec::new();
    collect(&value, &mut outcomes);
    (id, outcomes)
}

/// Walk the response to the order `statuses` (or a top-level error), pushing each outcome.
fn collect(value: &serde_json::Value, out: &mut Vec<Outcome>) {
    if let Some(statuses) = value.get("statuses").and_then(serde_json::Value::as_array) {
        for status in statuses {
            if let Some(oid) = status
                .pointer("/resting/oid")
                .and_then(serde_json::Value::as_u64)
            {
                out.push(Outcome::Resting(oid));
            } else if status.get("filled").is_some() {
                out.push(Outcome::Filled);
            } else if let Some(error) = status.get("error").and_then(serde_json::Value::as_str) {
                out.push(Outcome::Rejected(error.to_string()));
            }
        }
        return;
    }
    if value.get("status").and_then(serde_json::Value::as_str) == Some("err")
        && let Some(error) = value.get("response").and_then(serde_json::Value::as_str)
    {
        out.push(Outcome::Rejected(error.to_string()));
        return;
    }
    match value {
        serde_json::Value::Object(map) => map.values().for_each(|c| collect(c, out)),
        serde_json::Value::Array(items) => items.iter().for_each(|c| collect(c, out)),
        _ => {}
    }
}

// Leaf-private helpers (`post_frame`/`post_outcomes`) are tested inline — the `src/tests/` tree
// reaches only the public/`pub(crate)` surface (CONVENTIONS), so these stay here.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentWallet, L1Action, ScheduleCancelAction};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn request() -> ExchangeRequest {
        let wallet = AgentWallet::from_hex(KEY, Network::Testnet).unwrap();
        let action = L1Action::ScheduleCancel(ScheduleCancelAction::new(None));
        ExchangeRequest::sign(&wallet, action, 0, None, None, Vec::new()).unwrap()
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
    fn post_outcomes_extracts_id_and_classifies_each_status() {
        let resting = r#"{"channel":"post","data":{"id":42,"response":{"type":"action","payload":{"status":"ok","response":{"type":"order","data":{"statuses":[{"resting":{"oid":777}}]}}}}}}"#;
        assert_eq!(
            post_outcomes(resting),
            (Some(42), vec![Outcome::Resting(777)])
        );

        let rejected = r#"{"channel":"post","data":{"id":7,"response":{"payload":{"status":"ok","response":{"type":"order","data":{"statuses":[{"error":"Price must be divisible by tick size."}]}}}}}}"#;
        assert_eq!(
            post_outcomes(rejected),
            (
                Some(7),
                vec![Outcome::Rejected(
                    "Price must be divisible by tick size.".to_string()
                )]
            )
        );

        assert_eq!(post_outcomes("not json"), (None, Vec::new()));
    }
}
