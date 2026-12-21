//! Error decoding a historical archive line.

use crate::errors::NormalizeError;

/// Errors decoding an archive line.
#[derive(thiserror::Error, Debug)]
pub enum ArchiveError {
    /// The line was not the expected `{ raw: { data: <l2Book> } }` JSON.
    #[error("malformed archive line: {0}")]
    Json(#[from] serde_json::Error),

    /// A `px`/`sz` string was not an exact, valid decimal.
    #[error(transparent)]
    Normalize(#[from] NormalizeError),
}
