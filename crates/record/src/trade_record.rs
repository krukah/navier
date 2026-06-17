//! A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).

use base::{AssetId, Level, Side};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRecord {
    stamps: Stamps,
    asset: AssetId,
    side: Side,
    level: Level,
}

impl TradeRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A trade record.
    pub fn new(stamps: Stamps, asset: AssetId, side: Side, level: Level) -> Self {
        Self {
            stamps,
            asset,
            side,
            level,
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

    /// The aggressor side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The execution price and size.
    pub fn level(&self) -> Level {
        self.level
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .side(self.side)
            .level(self.level);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            side: r.side()?,
            level: r.level()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{L2SnapshotRecord, OwnOrderRecord};
    use base::{MonoInstant, Price, Qty, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant(42),
            WallMs(1_700_000_000_001),
            Some(WallMs(1_700_000_000_000)),
        )
    }

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    #[test]
    fn trade_round_trips() {
        let r = TradeRecord::new(stamps(), AssetId::new(2), Side::Ask, lvl(101, 9));
        assert_eq!(TradeRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn short_payloads_decode_to_none() {
        assert_eq!(TradeRecord::decode(&[0u8; 4]), None);
        assert_eq!(L2SnapshotRecord::decode(&[0u8; 2]), None);
        assert_eq!(OwnOrderRecord::decode(&[0u8; 8]), None);
    }
}
