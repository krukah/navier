//! A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).

use base::{AssetId, Exec, Side};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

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
    #[must_use]
    pub fn new(stamps: Stamps, asset: AssetId, side: Side, exec: Exec) -> Self {
        Self {
            stamps,
            asset,
            side,
            exec,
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

    /// The aggressor side.
    #[must_use]
    pub fn side(&self) -> Side {
        self.side
    }

    /// The executed price and size.
    #[must_use]
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// Encode to the payload body.
    #[must_use]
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
    #[must_use]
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
