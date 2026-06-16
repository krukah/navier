//! A recorded update to one of our own orders ([`kind::OWN_ORDER`](crate::kind::OWN_ORDER)).

use base::{AssetId, Cloid, Oid, Price, Qty, Side};

use crate::order_status::OrderStatus;
use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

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
    price: Price,
    qty: Qty,
}

impl OwnOrderRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An own-order record.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stamps: Stamps,
        asset: AssetId,
        cloid: Cloid,
        oid: Option<Oid>,
        status: OrderStatus,
        side: Side,
        price: Price,
        qty: Qty,
    ) -> Self {
        Self {
            stamps,
            asset,
            cloid,
            oid,
            status,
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

    /// Our client order id.
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The venue order id, once assigned.
    pub fn oid(&self) -> Option<Oid> {
        self.oid
    }

    /// The order's lifecycle status.
    pub fn status(&self) -> OrderStatus {
        self.status
    }

    /// The order side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The order price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The order size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .cloid(self.cloid)
            .opt_oid(self.oid)
            .u8(self.status.code())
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
            cloid: r.cloid()?,
            oid: r.opt_oid()?,
            status: OrderStatus::from_code(r.u8()?)?,
            side: r.side()?,
            price: r.price()?,
            qty: r.qty()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn own_order_round_trips() {
        let r = OwnOrderRecord::new(
            stamps(),
            AssetId::new(0),
            Cloid::new(0xdead_beef),
            Some(Oid::new(99)),
            OrderStatus::Resting,
            Side::Bid,
            lvl(100, 0).price(),
            lvl(0, 3).qty(),
        );
        assert_eq!(OwnOrderRecord::decode(&r.encode()), Some(r));
    }
}
