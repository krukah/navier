//! A recorded fill of one of our orders ([`kind::OWN_FILL`](crate::kind::OWN_FILL)).

use base::{AssetId, Cloid, Exec, Side};

use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded fill of one of our orders ([`kind::OWN_FILL`](crate::kind::OWN_FILL)), from
/// `userFills`. `fee` is a signed mantissa scaled by `10^SCALE_DECIMALS` (sign convention
/// — maker rebate vs fee — is TODO-VERIFY, HYPERLIQUID §7).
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
    pub fn new(
        stamps: Stamps,
        asset: AssetId,
        cloid: Cloid,
        side: Side,
        exec: Exec,
        fee: i64,
        maker: bool,
    ) -> Self {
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
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The filled order's client order id.
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The fill side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The fill price and size.
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// The fee paid (signed mantissa; sign convention TODO-VERIFY).
    pub fn fee(&self) -> i64 {
        self.fee
    }

    /// Whether we were the maker on this fill.
    pub fn maker(&self) -> bool {
        self.maker
    }

    /// Encode to the payload body.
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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{MonoInstant, Price, Qty, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    fn lvl(px: i64, sz: i64) -> Exec {
        Exec::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    #[test]
    fn own_fill_round_trips() {
        let r = OwnFillRecord::new(
            stamps(),
            AssetId::new(0),
            Cloid::new(7),
            Side::Ask,
            lvl(100, 2),
            -5,
            true,
        );
        assert_eq!(OwnFillRecord::decode(&r.encode()), Some(r));
    }
}
