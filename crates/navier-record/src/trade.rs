//! A worked example of a typed, schema-versioned journal payload: the trade record.
//!
//! Demonstrates the encode/decode pattern every event kind follows — fixed little-endian
//! layout, decoded back into `navier-core` newtypes. The remaining kinds (BBO, L2, asset-
//! ctx, own-order/fill) follow the same shape and land with the recorder wiring.

use navier_core::{AssetId, MonoInstant, Price, Qty, Side, WallMs};

use crate::stamps::Stamps;

/// A recorded public trade: when it happened (three clocks), on what, which way, at what
/// price and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRecord {
    stamps: Stamps,
    asset: AssetId,
    side: Side,
    price: Price,
    qty: Qty,
}

impl TradeRecord {
    /// Payload schema version (the frame's `schema_version` byte for [`kind::TRADE`]).
    ///
    /// [`kind::TRADE`]: crate::kind::TRADE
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

    /// The event's three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument traded.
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

    /// Encode to the fixed little-endian payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(46);
        b.extend_from_slice(&self.stamps.mono().0.to_le_bytes());
        b.extend_from_slice(&self.stamps.wall().0.to_le_bytes());
        b.push(self.stamps.venue().is_some() as u8);
        b.extend_from_slice(&self.stamps.venue().unwrap_or(WallMs(0)).0.to_le_bytes());
        b.extend_from_slice(&self.asset.index().to_le_bytes());
        b.push(matches!(self.side, Side::Ask) as u8);
        b.extend_from_slice(&self.price.mantissa().to_le_bytes());
        b.extend_from_slice(&self.qty.mantissa().to_le_bytes());
        b
    }

    /// Decode from a payload body, or `None` if it is malformed/short.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut cur = Cursor { bytes, at: 0 };
        let mono = MonoInstant(cur.u64()?);
        let wall = WallMs(cur.u64()?);
        let present = cur.u8()? != 0;
        let venue = present.then_some(WallMs(cur.u64()?));
        let asset = AssetId::new(cur.u32()?);
        let side = match cur.u8()? {
            0 => Side::Bid,
            1 => Side::Ask,
            _ => return None,
        };
        let price = Price::from_mantissa(cur.i64()?);
        let qty = Qty::from_mantissa(cur.i64()?);
        Some(Self::new(
            Stamps::new(mono, wall, venue),
            asset,
            side,
            price,
            qty,
        ))
    }
}

/// A forward-only byte cursor over a payload body.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{JournalReader, JournalWriter, SegmentHeader, kind};

    fn sample() -> TradeRecord {
        TradeRecord::new(
            Stamps::new(
                MonoInstant(42),
                WallMs(1_700_000_000_001),
                Some(WallMs(1_700_000_000_000)),
            ),
            AssetId::new(2),
            Side::Ask,
            Price::from_mantissa(101_250_000_000),
            Qty::from_mantissa(150_000_000),
        )
    }

    #[test]
    fn encode_decode_round_trips() {
        let rec = sample();
        assert_eq!(TradeRecord::decode(&rec.encode()), Some(rec));
    }

    #[test]
    fn decode_rejects_short_payload() {
        assert_eq!(TradeRecord::decode(&[0u8; 10]), None);
    }

    #[test]
    fn round_trips_through_a_journal_frame() {
        let rec = sample();
        let mut buf = Vec::new();
        let header = SegmentHeader::new(MonoInstant(0), WallMs(0));
        let mut w = JournalWriter::create(&mut buf, header).unwrap();
        w.append(kind::TRADE, TradeRecord::SCHEMA_VERSION, &rec.encode())
            .unwrap();
        w.flush().unwrap();
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        let frame = r.next_frame().unwrap().unwrap();
        assert_eq!(frame.tag(), kind::TRADE);
        assert_eq!(TradeRecord::decode(frame.payload()), Some(rec));
    }
}
