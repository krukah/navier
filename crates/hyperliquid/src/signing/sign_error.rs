//! Errors from building or signing an exchange action.

use thiserror::Error;

/// A failure constructing or signing an L1/user action (HYPERLIQUID §4). These surface on the
/// control-plane action sender — never the hot path, which only enqueues plans.
#[derive(Debug, Error)]
pub enum SignError {
    /// msgpack encoding of the action failed.
    #[error("msgpack encode: {0}")]
    Msgpack(#[from] rmp_serde::encode::Error),
    /// The key could not sign the digest.
    #[error("sign: {0}")]
    Sign(#[from] alloy_signer::Error),
    /// A private key could not be parsed.
    #[error("key parse: {0}")]
    Key(#[from] alloy_signer_local::LocalSignerError),
    /// An address could not be parsed.
    #[error("address parse: {0}")]
    Address(#[from] alloy_primitives::hex::FromHexError),
}
