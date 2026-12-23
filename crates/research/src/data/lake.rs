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
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}
