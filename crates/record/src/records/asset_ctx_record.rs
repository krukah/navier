//! A recorded funding / asset-context update ([`kind::ASSET_CTX`](crate::kind::ASSET_CTX)).

use base::{AssetId, Pxx};

use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

/// A recorded funding / asset-context update ([`kind::ASSET_CTX`](crate::kind::ASSET_CTX)).
/// Keeps mark, oracle, and funding distinct — never conflated. `funding`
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
    #[must_use]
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
    #[must_use]
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Oracle price (drives funding).
    #[must_use]
    pub fn oracle(&self) -> Pxx {
        self.oracle
    }

    /// Mark price (drives margin/liquidation/PnL).
    #[must_use]
    pub fn mark(&self) -> Pxx {
        self.mark
    }

    /// Hourly funding rate, signed mantissa scaled by `10^SCALE_DECIMALS`.
    #[must_use]
    pub fn funding(&self) -> i64 {
        self.funding
    }

    /// Encode to the payload body.
    #[must_use]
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
    #[must_use]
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
