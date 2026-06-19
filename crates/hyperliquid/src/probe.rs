//! A development probe: connect, subscribe one channel, and return its first few raw text
//! frames. For verifying wire shapes against the live venue before committing a parser
//! (CONVENTIONS §9, HYPERLIQUID TODO-VERIFY) — not used on any hot or production path.

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use crate::ws_error::WsError;

/// Subscribe `channel`/`coin` at `endpoint` and collect up to `max` raw frames on that
/// channel (subscription acks and other channels are skipped).
pub async fn probe_frames(
    endpoint: &str,
    channel: &str,
    coin: &str,
    max: usize,
) -> Result<Vec<String>, WsError> {
    let (mut ws, _) = tokio_tungstenite::connect_async(endpoint)
        .await
        .map_err(|e| WsError::Transport(e.to_string()))?;
    let sub = format!(
        r#"{{"method":"subscribe","subscription":{{"type":"{channel}","coin":"{coin}"}}}}"#
    );
    ws.send(Message::Text(sub))
        .await
        .map_err(|e| WsError::Transport(e.to_string()))?;
    let marker = format!(r#""channel":"{channel}""#);
    let mut frames = Vec::new();
    while frames.len() < max {
        match ws.next().await {
            Some(Ok(Message::Text(text))) if text.contains(&marker) => {
                frames.push(text.to_string())
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(WsError::Transport(e.to_string())),
            None => break,
        }
    }
    Ok(frames)
}
