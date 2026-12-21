//! A recorded update to one of our own orders ([`kind::OWN_ORDER`](crate::kind::OWN_ORDER)).

use base::{AssetId, Cloid, Exec, Oid, Side};

use crate::control::OrderStatus;
use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

/// A recorded update to one of our own orders ([`kind::OWN_ORDER`](crate::kind::OWN_ORDER)),
/// from `orderUpdates` or our own emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnOrderRecord {
    stamps: Stamps,
    asset: AssetId,
    cloid: Cloid,
    oid: Option<Oid>,
    status: OrderStatus,
    side: Side,
    exec: Exec,
}

impl OwnOrderRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An own-order record.
    #[must_use]
    pub fn new(
        stamps: Stamps,
        asset: AssetId,
        cloid: Cloid,
        oid: Option<Oid>,
        status: OrderStatus,
        side: Side,
        exec: Exec,
    ) -> Self {
        Self {
            stamps,
            asset,
            cloid,
            oid,
            status,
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

    /// Our client order id.
    #[must_use]
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The venue order id, once assigned.
    #[must_use]
    pub fn oid(&self) -> Option<Oid> {
        self.oid
    }

    /// The order's lifecycle status.
    #[must_use]
    pub fn status(&self) -> OrderStatus {
        self.status
    }

    /// The order side.
    #[must_use]
    pub fn side(&self) -> Side {
        self.side
    }

    /// The order price and size.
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
            .cloid(self.cloid())
            .opt_oid(self.oid())
            .u8(self.status().code())
            .side(self.side())
            .exec(self.exec());
        buf
    }

    /// Decode from a payload body.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let (stamps, asset, cloid) = (r.stamps()?, r.asset()?, r.cloid()?);
        let (has_oid, oid) = (r.bool()?, r.oid()?);
        Some(Self {
            stamps,
            asset,
            cloid,
            oid: has_oid.then_some(oid),
            status: OrderStatus::from_code(r.u8()?)?,
            side: r.side()?,
            exec: r.exec()?,
        })
    }
}
