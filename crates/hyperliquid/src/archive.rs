//! Decode the historical `l2Book` archive (`s3://hyperliquid-archive`, RESEARCH §1.5) into the
//! same normalized snapshot events the live feed produces — reusing [`normalize_book`] so the
//! archive and the live WS share one normalization (parity, not a parallel decoder).

use base::{AssetId, MonoInstant, WallMs};
use serde::Deserialize;
use venue::MarketEvent;

use crate::normalize::{NormalizeError, normalize_book};
use crate::ws_book::WsBook;

/// One archive line: the live `l2Book` payload is nested under `raw.data` (a [`WsBook`]); the
/// other fields (`time`, `ver_num`, `channel`) are ignored.
#[derive(Deserialize)]
struct ArchiveLine {
    raw: ArchiveRaw,
}

#[derive(Deserialize)]
struct ArchiveRaw {
    data: WsBook,
}

/// Errors decoding an archive line.
#[derive(thiserror::Error, Debug)]
pub enum ArchiveError {
    /// The line was not the expected `{ raw: { data: <l2Book> } }` JSON.
    #[error("malformed archive line: {0}")]
    Json(#[from] serde_json::Error),

    /// A `px`/`sz` string was not an exact, valid decimal.
    #[error(transparent)]
    Normalize(#[from] NormalizeError),
}

/// Decode one archive line into a normalized [`MarketEvent::L2Snapshot`] for `asset`. The venue
/// millisecond `time` is the replay clock — nanoseconds for `t_mono` (the substrate's windows
/// are ns) and milliseconds for `t_wall`. No engine monotonic clock exists historically; the
/// venue time is the sole ordering key, sufficient for calibration (not for parity, RESEARCH §1.5).
pub fn archive_book_event(line: &str, asset: AssetId) -> Result<MarketEvent, ArchiveError> {
    let book = serde_json::from_str::<ArchiveLine>(line)?.raw.data;
    let t_mono = MonoInstant::new(book.time.saturating_mul(1_000_000));
    let t_wall = WallMs::new(book.time);
    Ok(normalize_book(&book, asset, t_mono, t_wall)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use book::Book;

    #[test]
    fn decodes_a_line_into_a_snapshot_reusing_live_normalization() {
        let line = r#"{"time":"2026-06-01T12:00:00","ver_num":42,"raw":{"channel":"l2Book",
            "data":{"coin":"BTC","time":1780315200000,
            "levels":[[{"px":"72454.0","sz":"43.0","n":366}],[{"px":"72455.0","sz":"0.5","n":1}]]}}}"#;
        let event = archive_book_event(line, AssetId::new(0)).unwrap();
        let MarketEvent::L2Snapshot {
            bids, asks, t_mono, ..
        } = event
        else {
            panic!("expected a snapshot");
        };
        assert_eq!(t_mono, MonoInstant::new(1780315200000 * 1_000_000)); // ms → ns
        let mut b = Book::new();
        b.apply_snapshot(&bids, &asks);
        assert_eq!(b.mid(), Some(72_454.5));
    }

    #[test]
    fn a_malformed_line_is_an_error_not_a_panic() {
        assert!(archive_book_event("{not json", AssetId::new(0)).is_err());
        assert!(archive_book_event(r#"{"raw":{}}"#, AssetId::new(0)).is_err());
    }
}
