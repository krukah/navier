//! Port of `research/transcode.py` + `lake.py` — the journal → Parquet *lake* transcode
//! (RESEARCH §1.3–1.4) and lazy scans over it.
//!
//! Deterministic and idempotent: re-running over the same journal reproduces the same lake.
//! Shaping and partitioning are plain Rust; polars is used only as the Parquet codec (write)
//! and the lazy reader (scan). Hive layout, so polars globs and pushes down:
//!
//! ```text
//! lake/market_data/stream=<l2|bbo|trades|asset_ctx>/asset=<id>/dt=<UTC date>/part-000.parquet
//! ```
//!
//! `dt` is the UTC date of each event's **wall** clock; `asset=` is the configured symbol when
//! a symbol map is supplied, else the raw `AssetId` index. The `asset`/`dt` keys live in the
//! path only — they are dropped from the columns, exactly as the Python writer did.

use std::fs::{File, create_dir_all};
use std::path::Path;

use anyhow::{Result, bail};
use base::{AssetId, SCALE_DECIMALS, Side};
use polars::prelude::*;

use crate::record::Record;

/// The market-data streams the lake carries, one Parquet dataset each.
pub const STREAMS: [&str; 4] = ["l2", "bbo", "trades", "asset_ctx"];

/// The partition value for an asset: the configured symbol, else the raw index.
fn asset_name(asset: AssetId, symbols: &[String]) -> String {
    let i = asset.index() as usize;
    symbols.get(i).cloned().unwrap_or_else(|| i.to_string())
}

/// `"bid"`/`"ask"` — the side label the Python rows used.
fn side_str(side: Side) -> &'static str {
    match side {
        Side::Bid => "bid",
        Side::Ask => "ask",
    }
}

/// UTC `YYYY-MM-DD` from a wall-clock millisecond stamp (Hinnant's civil-from-days; no calendar
/// dep). Matches `datetime.fromtimestamp(wall/1000, tz=utc).strftime("%Y-%m-%d")`.
fn dt_utc(wall_ms: u64) -> String {
    let days = (wall_ms / 86_400_000) as i64 + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = era * 400 + yoe + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Transcode the records into the Hive-partitioned Parquet lake under `lake_dir`. Returns the
/// number of part files written (one per non-empty `(stream, asset, dt)`).
pub fn transcode(records: &[Record], lake_dir: &Path, symbols: &[String]) -> Result<usize> {
    let mut written = 0;
    for (stream, frame) in [
        ("trades", trades_frame(records, symbols)?),
        ("bbo", bbo_frame(records, symbols)?),
        ("asset_ctx", asset_ctx_frame(records, symbols)?),
        ("l2", l2_frame(records, symbols)?),
    ] {
        written += write_stream(lake_dir, stream, frame)?;
    }
    Ok(written)
}

/// Partition one stream's frame by `(asset, dt)` and write a part file per group, dropping the
/// partition keys from the columns (they live in the path). `None` (no rows) writes nothing.
fn write_stream(lake_dir: &Path, stream: &str, frame: Option<DataFrame>) -> Result<usize> {
    let Some(frame) = frame else {
        return Ok(0);
    };
    let mut written = 0;
    for part in frame.partition_by(["asset", "dt"], true)? {
        let asset = part.column("asset")?.str()?.get(0).unwrap_or_default();
        let dt = part.column("dt")?.str()?.get(0).unwrap_or_default();
        let dir = lake_dir
            .join("market_data")
            .join(format!("stream={stream}"))
            .join(format!("asset={asset}"))
            .join(format!("dt={dt}"));
        create_dir_all(&dir)?;
        let mut out = part.drop_many(["asset", "dt"]);
        ParquetWriter::new(File::create(dir.join("part-000.parquet"))?).finish(&mut out)?;
        written += 1;
    }
    Ok(written)
}

/// The base partition + clock columns every row carries.
struct Base {
    asset: Vec<String>,
    dt: Vec<String>,
    mono: Vec<u64>,
    wall: Vec<u64>,
    venue: Vec<Option<u64>>,
}

impl Base {
    fn new() -> Self {
        Self {
            asset: vec![],
            dt: vec![],
            mono: vec![],
            wall: vec![],
            venue: vec![],
        }
    }

    fn push(&mut self, asset: AssetId, symbols: &[String], r: &Record) {
        let s = match r {
            Record::Trade(t) => t.stamps(),
            Record::Bbo(b) => b.stamps(),
            Record::Snapshot(x) => x.stamps(),
            Record::Ctx(c) => c.stamps(),
        };
        self.asset.push(asset_name(asset, symbols));
        self.dt.push(dt_utc(s.wall().millis()));
        self.mono.push(s.mono().nanos());
        self.wall.push(s.wall().millis());
        self.venue.push(s.venue().map(|v| v.millis()));
    }

    fn columns(self) -> Vec<Column> {
        vec![
            Column::new("asset".into(), self.asset),
            Column::new("dt".into(), self.dt),
            Column::new("mono".into(), self.mono),
            Column::new("wall".into(), self.wall),
            Column::new("venue".into(), self.venue),
        ]
    }
}

/// Build a frame from the base columns plus the stream's own, or `None` if no rows.
fn frame(base: Base, mut cols: Vec<Column>) -> Result<Option<DataFrame>> {
    if base.asset.is_empty() {
        return Ok(None);
    }
    let mut all = base.columns();
    all.append(&mut cols);
    Ok(Some(DataFrame::new(all)?))
}

fn trades_frame(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>> {
    let mut base = Base::new();
    let (mut side, mut px, mut sz) = (Vec::new(), Vec::new(), Vec::new());
    for r in records {
        if let Record::Trade(t) = r {
            base.push(t.asset(), symbols, r);
            side.push(side_str(t.side()));
            px.push(t.exec().price().as_f64());
            sz.push(t.exec().qty().as_f64());
        }
    }
    frame(
        base,
        vec![
            Column::new("side".into(), side),
            Column::new("px".into(), px),
            Column::new("sz".into(), sz),
        ],
    )
}

fn bbo_frame(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>> {
    let mut base = Base::new();
    let (mut bid_px, mut bid_sz, mut ask_px, mut ask_sz) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for r in records {
        if let Record::Bbo(b) = r {
            base.push(b.asset(), symbols, r);
            bid_px.push(b.bid().map(|l| l.price().as_f64()));
            bid_sz.push(b.bid().map(|l| l.qty().as_f64()));
            ask_px.push(b.ask().map(|l| l.price().as_f64()));
            ask_sz.push(b.ask().map(|l| l.qty().as_f64()));
        }
    }
    frame(
        base,
        vec![
            Column::new("bid_px".into(), bid_px),
            Column::new("bid_sz".into(), bid_sz),
            Column::new("ask_px".into(), ask_px),
            Column::new("ask_sz".into(), ask_sz),
        ],
    )
}

fn asset_ctx_frame(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>> {
    let scale = 10f64.powi(SCALE_DECIMALS as i32);
    let mut base = Base::new();
    let (mut oracle, mut mark, mut funding) = (Vec::new(), Vec::new(), Vec::new());
    for r in records {
        if let Record::Ctx(c) = r {
            base.push(c.asset(), symbols, r);
            oracle.push(c.oracle().as_f64());
            mark.push(c.mark().as_f64());
            funding.push(c.funding() as f64 / scale);
        }
    }
    frame(
        base,
        vec![
            Column::new("oracle".into(), oracle),
            Column::new("mark".into(), mark),
            Column::new("funding".into(), funding),
        ],
    )
}

fn l2_frame(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>> {
    let mut base = Base::new();
    let (mut side, mut level, mut px, mut sz) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for r in records {
        if let Record::Snapshot(s) = r {
            for (label, levels) in [("bid", s.bids()), ("ask", s.asks())] {
                for (rank, l) in levels.iter().enumerate() {
                    base.push(s.asset(), symbols, r);
                    side.push(label);
                    level.push(rank as u32);
                    px.push(l.price().as_f64());
                    sz.push(l.qty().as_f64());
                }
            }
        }
    }
    frame(
        base,
        vec![
            Column::new("side".into(), side),
            Column::new("level".into(), level),
            Column::new("px".into(), px),
            Column::new("sz".into(), sz),
        ],
    )
}

/// Lazily scan a stream from the lake, with the `asset`/`dt` partition columns restored from
/// the Hive path. Unpinned dimensions match all partitions (`*`). Mirrors `lake.scan`.
pub fn scan(
    lake_dir: &Path,
    stream: &str,
    asset: Option<&str>,
    dt: Option<&str>,
) -> Result<LazyFrame> {
    if !STREAMS.contains(&stream) {
        bail!("unknown stream {stream:?}; expected one of {STREAMS:?}");
    }
    let glob = lake_dir
        .join("market_data")
        .join(format!("stream={stream}"))
        .join(format!("asset={}", asset.unwrap_or("*")))
        .join(format!("dt={}", dt.unwrap_or("*")))
        .join("*.parquet");
    // `ScanArgsParquet::default()` enables Hive partitioning, restoring `asset`/`dt` from the path.
    let frame = LazyFrame::scan_parquet(
        PlPath::new(&glob.to_string_lossy()),
        ScanArgsParquet::default(),
    )?;
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dt_utc_matches_known_dates() {
        assert_eq!(dt_utc(0), "1970-01-01");
        assert_eq!(dt_utc(1_700_000_000_000), "2023-11-14");
    }

    #[test]
    fn transcode_round_trips_the_reference_lake() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
        let recs = crate::record::load(format!("{fixtures}/reference.journal")).unwrap();
        let lake = std::env::temp_dir().join(format!("navier-lake-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lake);
        let symbols = vec!["BTC".to_string()];
        // The reference session: a 3×3 snapshot (6 level rows) + 1 trade + 1 BBO + 1 asset-ctx
        // ⇒ 4 non-empty (stream, asset, dt) parts, all asset=BTC, dt=2023-11-14.
        let parts = transcode(&recs, &lake, &symbols).unwrap();
        assert_eq!(parts, 4);
        let trades = scan(&lake, "trades", Some("BTC"), None)
            .unwrap()
            .collect()
            .unwrap();
        assert_eq!(trades.height(), 1);
        assert_eq!(
            trades.column("asset").unwrap().str().unwrap().get(0),
            Some("BTC")
        );
        let px = trades.column("px").unwrap().f64().unwrap().get(0).unwrap();
        assert!((px - 100.5).abs() < 1e-9);
        let l2 = scan(&lake, "l2", None, None).unwrap().collect().unwrap();
        assert_eq!(l2.height(), 6);
        std::fs::remove_dir_all(&lake).ok();
    }
}
