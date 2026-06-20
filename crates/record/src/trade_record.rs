//! A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).

use base::{AssetId, Exec, Side};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRecord {
    stamps: Stamps,
    asset: AssetId,
    side: Side,
    exec: Exec,
}

impl TradeRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A trade record.
    pub fn new(stamps: Stamps, asset: AssetId, side: Side, exec: Exec) -> Self {
        Self {
            stamps,
            asset,
            side,
            exec,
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

    /// The executed price and size.
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .asset(self.asset())
            .side(self.side())
            .exec(self.exec());
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            side: r.side()?,
            exec: r.exec()?,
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
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    #[test]
    fn trade_round_trips() {
        let exec = Exec::new(Price::from_mantissa(101), Qty::from_mantissa(9));
        let r = TradeRecord::new(stamps(), AssetId::new(2), Side::Ask, exec);
        assert_eq!(TradeRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn short_payloads_decode_to_none() {
        assert_eq!(TradeRecord::decode(&[0u8; 4]), None);
        assert_eq!(L2SnapshotRecord::decode(&[0u8; 2]), None);
        assert_eq!(OwnOrderRecord::decode(&[0u8; 8]), None);
    }
}
