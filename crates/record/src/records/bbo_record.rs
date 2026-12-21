//! A recorded best-bid/offer update ([`kind::BBO`](crate::kind::BBO)).

use base::{AssetId, Level};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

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
        let (stamps, asset) = (r.stamps()?, r.asset()?);
        let (has_bid, bid) = (r.bool()?, r.level()?);
        let (has_ask, ask) = (r.bool()?, r.level()?);
        Some(Self {
            stamps,
            asset,
            bid: has_bid.then_some(bid),
            ask: has_ask.then_some(ask),
        })
    }
}
