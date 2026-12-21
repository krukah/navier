//! The market-data streams the Parquet lake carries, one dataset each.

use std::fmt;
use std::str::FromStr;

use crate::ResearchError;

/// A lake stream: the `stream=` partition of the Hive layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// L2 book snapshots, one row per level.
    L2,
    /// Best bid/offer updates.
    Bbo,
    /// Public trade prints.
    Trades,
    /// Funding / asset-context updates.
    AssetCtx,
}

impl Stream {
    /// Every stream, in the lake's listing order.
    pub const ALL: [Self; 4] = [Self::L2, Self::Bbo, Self::Trades, Self::AssetCtx];

    /// The partition name, as it appears in `stream=<name>`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::L2 => "l2",
            Self::Bbo => "bbo",
            Self::Trades => "trades",
            Self::AssetCtx => "asset_ctx",
        }
    }
}

impl fmt::Display for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Stream {
    type Err = ResearchError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|stream| stream.name() == s)
            .ok_or(ResearchError::UnknownStream)
    }
}
