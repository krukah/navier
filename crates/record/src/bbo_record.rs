//! A recorded best-bid/offer update ([`kind::BBO`](crate::kind::BBO)).

use base::{AssetId, Level};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded best-bid/offer update ([`kind::BBO`](crate::kind::BBO)); either side may be
/// absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BboRecord {
    stamps: Stamps,
    asset: AssetId,
    bid: Option<Level>,
    ask: Option<Level>,
}

impl BboRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A BBO record.
    pub fn new(stamps: Stamps, asset: AssetId, bid: Option<Level>, ask: Option<Level>) -> Self {
        Self {
            stamps,
            asset,
            bid,
            ask,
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

    /// The best bid, if any.
    pub fn bid(&self) -> Option<Level> {
        self.bid
    }

    /// The best ask, if any.
    pub fn ask(&self) -> Option<Level> {
        self.ask
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .asset(self.asset())
            .opt_level(self.bid())
            .opt_level(self.ask());
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            bid: r.opt_level()?,
            ask: r.opt_level()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::kind;
    use crate::journal_reader::JournalReader;
    use crate::journal_writer::JournalWriter;
    use crate::segment_header::SegmentHeader;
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
    fn bbo_round_trips_with_missing_side() {
        let r = BboRecord::new(stamps(), AssetId::new(0), Some(lvl(100, 2)), None);
        assert_eq!(BboRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn records_round_trip_through_journal_frames() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(0), WallMs::new(0)),
        )
        .unwrap();
        let bbo = BboRecord::new(
            stamps(),
            AssetId::new(0),
            Some(lvl(100, 2)),
            Some(lvl(101, 3)),
        );
        w.append(kind::BBO, BboRecord::SCHEMA_VERSION, &bbo.encode())
            .unwrap();
        w.flush().unwrap();
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        let frame = r.next_frame().unwrap().unwrap();
        assert_eq!(frame.tag(), kind::BBO);
        assert_eq!(BboRecord::decode(frame.payload()), Some(bbo));
    }
}
