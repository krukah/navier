//! A recorded full L2 snapshot ([`kind::L2_SNAPSHOT`](crate::kind::L2_SNAPSHOT)).

use base::{AssetId, Level};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

/// A recorded full L2 snapshot ([`kind::L2_SNAPSHOT`](crate::kind::L2_SNAPSHOT)); the
/// mandatory segment opener / resync seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L2SnapshotRecord {
    stamps: Stamps,
    asset: AssetId,
    bids: Vec<Level>,
    asks: Vec<Level>,
}

impl L2SnapshotRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An L2 snapshot record (levels best-first).
    #[must_use]
    pub fn new(stamps: Stamps, asset: AssetId, bids: Vec<Level>, asks: Vec<Level>) -> Self {
        Self {
            stamps,
            asset,
            bids,
            asks,
        }
    }

    /// The three clocks.
    #[must_use]
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Bid levels, best first.
    #[must_use]
    pub fn bids(&self) -> &[Level] {
        &self.bids
    }

    /// Ask levels, best first.
    #[must_use]
    pub fn asks(&self) -> &[Level] {
        &self.asks
    }

    /// Encode to the payload body.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .asset(self.asset())
            .levels(self.bids())
            .levels(self.asks());
        buf
    }

    /// Decode from a payload body.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            bids: r.levels()?,
            asks: r.levels()?,
        })
    }
}
