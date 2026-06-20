//! A recorded funding / asset-context update ([`kind::ASSET_CTX`](crate::kind::ASSET_CTX)).

use base::{AssetId, Pxx};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

/// A recorded funding / asset-context update ([`kind::ASSET_CTX`](crate::kind::ASSET_CTX)).
/// Keeps mark, oracle, and funding distinct — never conflated (CLAUDE.md §5.5). `funding`
/// is the hourly rate as a signed mantissa scaled by `10^SCALE_DECIMALS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetCtxRecord {
    stamps: Stamps,
    asset: AssetId,
    oracle: Pxx,
    mark: Pxx,
    funding: i64,
}

impl AssetCtxRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An asset-context record.
    pub fn new(stamps: Stamps, asset: AssetId, oracle: Pxx, mark: Pxx, funding: i64) -> Self {
        Self {
            stamps,
            asset,
            oracle,
            mark,
            funding,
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

    /// Oracle price (drives funding).
    pub fn oracle(&self) -> Pxx {
        self.oracle
    }

    /// Mark price (drives margin/liquidation/PnL).
    pub fn mark(&self) -> Pxx {
        self.mark
    }

    /// Hourly funding rate, signed mantissa scaled by `10^SCALE_DECIMALS`.
    pub fn funding(&self) -> i64 {
        self.funding
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .asset(self.asset())
            .price(self.oracle())
            .price(self.mark())
            .i64(self.funding());
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            oracle: r.price()?,
            mark: r.price()?,
            funding: r.i64()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{MonoInstant, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    #[test]
    fn asset_ctx_round_trips() {
        let r = AssetCtxRecord::new(
            stamps(),
            AssetId::new(0),
            Pxx::from_mantissa(50),
            Pxx::from_mantissa(51),
            -1234,
        );
        assert_eq!(AssetCtxRecord::decode(&r.encode()), Some(r));
    }
}
