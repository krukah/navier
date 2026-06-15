//! Errors decoding a WS frame.

/// Errors decoding a WS frame.
#[derive(thiserror::Error, Debug)]
pub enum ParseError {
    /// The frame was not valid JSON, or the data did not match the channel's schema.
    #[error("malformed WS frame: {0}")]
    Json(#[from] serde_json::Error),
}
