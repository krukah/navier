//! A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).

use base::{AssetId, Price, Qty, Side};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRecord {
    stamps: Stamps,
    asset: AssetId,
    side: Side,
    price: Price,
    qty: Qty,
}

impl TradeRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A trade record.
    pub fn new(stamps: Stamps, asset: AssetId, side: Side, price: Price, qty: Qty) -> Self {
        Self {
            stamps,
            asset,
            side,
            price,
            qty,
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

    /// The execution price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The execution size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .side(self.side)
            .price(self.price)
            .qty(self.qty);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            side: r.side()?,
            price: r.price()?,
            qty: r.qty()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{L2SnapshotRecord, OwnOrderRecord};
    use base::{Level, MonoInstant, WallMs};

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
        let r = TradeRecord::new(
            stamps(),
            AssetId::new(2),
            Side::Ask,
            lvl(1, 1).price(),
            lvl(1, 9).qty(),
        );
        assert_eq!(TradeRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn short_payloads_decode_to_none() {
        assert_eq!(TradeRecord::decode(&[0u8; 4]), None);
        assert_eq!(L2SnapshotRecord::decode(&[0u8; 2]), None);
        assert_eq!(OwnOrderRecord::decode(&[0u8; 8]), None);
    }
}
