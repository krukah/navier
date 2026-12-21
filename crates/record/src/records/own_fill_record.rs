//! A recorded fill of one of our orders ([`kind::OWN_FILL`](crate::kind::OWN_FILL)).

use base::{AssetId, Cloid, Exec, Side};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

/// A recorded fill of one of our orders ([`kind::OWN_FILL`](crate::kind::OWN_FILL)), from
/// `userFills`. `fee` is a signed mantissa scaled by `10^SCALE_DECIMALS`; whether a maker rebate
/// is negative is unverified against the venue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnFillRecord {
    stamps: Stamps,
    asset: AssetId,
    cloid: Cloid,
    side: Side,
    exec: Exec,
    fee: i64,
    maker: bool,
}

impl OwnFillRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An own-fill record.
    #[must_use]
    pub fn new(stamps: Stamps, asset: AssetId, cloid: Cloid, side: Side, exec: Exec, fee: i64, maker: bool) -> Self {
        Self {
            stamps,
            asset,
            cloid,
            side,
            exec,
            fee,
            maker,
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

    /// The filled order's client order id.
    #[must_use]
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The fill side.
    #[must_use]
    pub fn side(&self) -> Side {
        self.side
    }

    /// The fill price and size.
    #[must_use]
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// The fee paid (signed mantissa; sign convention unverified).
    #[must_use]
    pub fn fee(&self) -> i64 {
        self.fee
    }

    /// Whether we were the maker on this fill.
    #[must_use]
    pub fn maker(&self) -> bool {
        self.maker
    }

    /// Encode to the payload body.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .asset(self.asset())
            .cloid(self.cloid())
            .side(self.side())
            .exec(self.exec())
            .i64(self.fee())
            .bool(self.maker());
        buf
    }

    /// Decode from a payload body.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            cloid: r.cloid()?,
            side: r.side()?,
            exec: r.exec()?,
            fee: r.i64()?,
            maker: r.bool()?,
        })
    }
}
