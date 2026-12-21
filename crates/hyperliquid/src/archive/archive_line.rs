//! Decode the historical `l2Book` archive (`s3://hyperliquid-archive`) into the same normalized
//! snapshot events the live feed produces, reusing the live `WsBook` normalization (parity, not a
//! parallel decoder).

use base::{AssetId, MonoInstant, WallMs};
use serde::Deserialize;
use venue::MarketEvent;

use crate::archive::ArchiveRaw;
use crate::errors::ArchiveError;

/// One archive line: the live `l2Book` payload is nested under `raw.data`; the other fields
/// (`time`, `ver_num`, `channel`) are ignored.
#[derive(Deserialize)]
pub struct ArchiveLine {
    raw: ArchiveRaw,
}

impl ArchiveLine {
    /// Decode one archive line into a normalized [`MarketEvent::L2Snapshot`] for `asset`. The venue
    /// ms `time` is the replay clock (ns for `t_mono`, ms for `t_wall`): no engine monotonic clock
    /// exists historically, which suffices for calibration but not for parity.
    pub fn decode(line: &str, asset: AssetId) -> Result<MarketEvent, ArchiveError> {
        let book = serde_json::from_str::<Self>(line)?.raw().into_data();
        let t_mono = MonoInstant::new(book.time.saturating_mul(1_000_000));
        let t_wall = WallMs::new(book.time);
        Ok(book.normalize(asset, t_mono, t_wall)?)
    }

    fn raw(self) -> ArchiveRaw {
        self.raw
    }
}
