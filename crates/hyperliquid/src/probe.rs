//! A development probe: connect, subscribe one channel, and return its first few raw text frames.
//! For checking wire shapes against the live venue before committing a parser; not used on any
//! hot or production path.

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use crate::Network;
use crate::errors::WsError;

impl Network {
    /// Subscribe `channel`/`coin` on this network's WS and collect up to `max` raw frames on that
    /// channel (subscription acks and other channels are skipped).
    pub async fn probe_frames(self, channel: &str, coin: &str, max: usize) -> Result<Vec<String>, WsError> {
        let (mut ws, _) = tokio_tungstenite::connect_async(self.ws_url()).await?;
        let sub = format!(r#"{{"method":"subscribe","subscription":{{"type":"{channel}","coin":"{coin}"}}}}"#);
        ws.send(Message::Text(sub)).await?;
        let marker = format!(r#""channel":"{channel}""#);
        let mut frames = Vec::new();
        while frames.len() < max {
            match ws.next().await {
                Some(Ok(Message::Text(text))) if text.contains(&marker) => frames.push(text.clone()),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
                None => break,
            }
        }
        Ok(frames)
    }
}
