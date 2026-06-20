//! Errors from building or signing an exchange action.

use thiserror::Error;

/// A failure constructing or signing an L1/user action (HYPERLIQUID §4). These surface on the
/// control-plane action sender — never the hot path, which only enqueues plans.
#[derive(Debug, Error)]
pub enum SignError {
    /// msgpack encoding of the action failed.
    #[error("msgpack encode: {0}")]
    Msgpack(String),
    /// The agent key could not sign the digest.
    #[error("sign: {0}")]
    Sign(String),
    /// An agent key or address could not be parsed.
    #[error("key/address parse: {0}")]
    Parse(String),
}

impl SignError {
    pub(crate) fn msgpack(e: rmp_serde::encode::Error) -> Self {
        Self::Msgpack(e.to_string())
    }

    pub(crate) fn sign(e: impl ToString) -> Self {
        Self::Sign(e.to_string())
    }

    pub(crate) fn parse(e: impl ToString) -> Self {
        Self::Parse(e.to_string())
    }
}
