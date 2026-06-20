//! A recorded full L2 snapshot ([`kind::L2_SNAPSHOT`](crate::kind::L2_SNAPSHOT)).

use base::{AssetId, Level};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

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
    pub fn new(stamps: Stamps, asset: AssetId, bids: Vec<Level>, asks: Vec<Level>) -> Self {
        Self {
            stamps,
            asset,
            bids,
            asks,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Bid levels, best first.
    pub fn bids(&self) -> &[Level] {
        &self.bids
    }

    /// Ask levels, best first.
    pub fn asks(&self) -> &[Level] {
        &self.asks
    }

    /// Encode to the payload body.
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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{MonoInstant, Price, Qty, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    #[test]
    fn l2_snapshot_round_trips() {
        let r = L2SnapshotRecord::new(
            stamps(),
            AssetId::new(1),
            vec![lvl(100, 1), lvl(99, 5)],
            vec![lvl(101, 2)],
        );
        assert_eq!(L2SnapshotRecord::decode(&r.encode()), Some(r.clone()));
        assert_eq!(r.bids().len(), 2);
    }
}
