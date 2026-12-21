//! Error from a `meta` info query.

/// What can go wrong fetching/parsing the HL `meta` universe.
#[derive(thiserror::Error, Debug)]
pub enum MetaError {
    /// The HTTP request to the info endpoint failed.
    #[error("meta request failed: {0}")]
    Http(#[from] reqwest::Error),

    /// The response was not the expected `meta` JSON shape.
    #[error("meta parse failed: {0}")]
    Parse(#[from] serde_json::Error),

    /// The universe listed more assets than a `u32` asset index can name.
    #[error("meta universe index overflows u32: {0}")]
    AssetIndex(#[from] std::num::TryFromIntError),
}
