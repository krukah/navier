//! Error from the WS reader. Per-frame parse/normalize failures are handled defensively
//! in the read loop (skipped, never fatal — CONVENTIONS §2); these surface only for the
//! connection lifecycle.

use crate::normalize::NormalizeError;
use crate::parse_error::ParseError;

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
    Transport(String),
}
