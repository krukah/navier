//! Error from the WS reader. Per-frame parse/normalize failures are skipped in the read loop,
//! never fatal; these surface only for the connection lifecycle.

use crate::errors::NormalizeError;
use crate::errors::ParseError;

/// What can go wrong while reading the market-data feed.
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
    Transport(#[from] tokio_tungstenite::tungstenite::Error),
}
