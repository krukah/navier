//! The journal → Parquet *lake* transcode and lazy scans over it, ported from `transcode.py` +
//! `lake.py`. Deterministic and idempotent; polars is only the Parquet codec and lazy reader.
//!
//! Hive layout: `lake/market_data/stream=<l2|bbo|trades|asset_ctx>/asset=<id>/dt=<UTC date>/`.
//! `dt` is each event's wall-clock UTC date; `asset` is the configured symbol, else the raw
//! index. Both keys live in the path only, dropped from the columns as the Python writer did.

use std::fs::{File, create_dir_all};
use std::path::{Path, PathBuf};

use polars::prelude::*;

use crate::ResearchError;
use crate::data::Record;
use crate::data::Rows;
use crate::data::Stream;

/// A Hive-partitioned Parquet lake rooted at a directory.
pub struct Lake {
    dir: PathBuf,
}

impl Lake {
    /// The lake rooted at `dir` (created on first write).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Transcode the records into the lake. Returns the number of part files written (one per
    /// non-empty `(stream, asset, dt)`).
    pub fn transcode(&self, records: &[Record], symbols: &[String]) -> Result<usize, ResearchError> {
        let mut written = 0;
        for (stream, frame) in [
            (Stream::Trades, Rows::trades(records, symbols)?),
            (Stream::Bbo, Rows::bbo(records, symbols)?),
            (Stream::AssetCtx, Rows::asset_ctx(records, symbols)?),
            (Stream::L2, Rows::l2(records, symbols)?),
        ] {
            written += self.write_stream(stream, frame)?;
        }
        Ok(written)
    }

    /// Partition one stream's frame by `(asset, dt)` and write a part file per group, dropping the
    /// partition keys from the columns (they live in the path). `None` (no rows) writes nothing.
    fn write_stream(&self, stream: Stream, frame: Option<DataFrame>) -> Result<usize, ResearchError> {
        let Some(frame) = frame else {
            return Ok(0);
        };
        let mut written = 0;
        for part in frame.partition_by(["asset", "dt"], true)? {
            let asset = part.column("asset")?.str()?.get(0).unwrap_or_default();
            let dt = part.column("dt")?.str()?.get(0).unwrap_or_default();
            let dir = self
                .stream_dir(stream)
                .join(format!("asset={asset}"))
                .join(format!("dt={dt}"));
            create_dir_all(&dir)?;
            let mut out = part.drop_many(["asset", "dt"]);
            let path = dir.join("part-000.parquet");
            let file = File::create(&path).map_err(|source| ResearchError::Write { path, source })?;
            ParquetWriter::new(file).finish(&mut out)?;
            written += 1;
        }
        Ok(written)
    }

    fn stream_dir(&self, stream: Stream) -> PathBuf {
        self.dir().join("market_data").join(format!("stream={stream}"))
    }

    /// Lazily scan a stream, with the `asset`/`dt` partition columns restored from the Hive path.
    /// Unpinned dimensions match all partitions (`*`). Mirrors `lake.scan`.
    pub fn scan(&self, stream: Stream, asset: Option<&str>, dt: Option<&str>) -> Result<LazyFrame, ResearchError> {
        let glob = self
            .stream_dir(stream)
            .join(format!("asset={}", asset.unwrap_or("*")))
            .join(format!("dt={}", dt.unwrap_or("*")))
            .join("*.parquet");
        // `ScanArgsParquet::default()` enables Hive partitioning, restoring `asset`/`dt` from the path.
        let frame = LazyFrame::scan_parquet(PlPath::new(&glob.to_string_lossy()), ScanArgsParquet::default())?;
        Ok(frame)
    }

    /// The lake's root directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dt_utc_matches_known_dates() {
        assert_eq!(Rows::dt_utc(0), "1970-01-01");
        assert_eq!(Rows::dt_utc(1_700_000_000_000), "2023-11-14");
    }

    #[test]
    fn transcode_round_trips_the_reference_lake() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
        let recs = Record::load(format!("{fixtures}/reference.journal")).unwrap();
        let lake = Lake::new(std::env::temp_dir().join(format!("navier-lake-test-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(lake.dir());
        let symbols = vec!["BTC".to_string()];
        // A 3×3 snapshot (6 level rows) + 1 trade + 1 BBO + 1 asset-ctx ⇒ 4 non-empty parts,
        // all asset=BTC, dt=2023-11-14.
        let parts = lake.transcode(&recs, &symbols).unwrap();
        assert_eq!(parts, 4);
        let trades = lake.scan(Stream::Trades, Some("BTC"), None).unwrap().collect().unwrap();
        assert_eq!(trades.height(), 1);
        assert_eq!(trades.column("asset").unwrap().str().unwrap().get(0), Some("BTC"));
        let px = trades.column("px").unwrap().f64().unwrap().get(0).unwrap();
        assert!((px - 100.5).abs() < 1e-9);
        let l2 = lake.scan(Stream::L2, None, None).unwrap().collect().unwrap();
        assert_eq!(l2.height(), 6);
        std::fs::remove_dir_all(lake.dir()).ok();
    }
}
