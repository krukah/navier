//! The crate's one error type: every fallible research path names the failure it hit.

use std::io;
use std::path::PathBuf;

use crate::data::SignalColumn;

/// A failure reading recorded data, writing the lake or a figure, or querying Reservoir.
#[derive(Debug, thiserror::Error)]
pub enum ResearchError {
    /// An input file could not be opened.
    #[error("open {}: {source}", path.display())]
    Open { path: PathBuf, source: io::Error },
    /// An output file could not be written.
    #[error("write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    /// Any other filesystem or stream I/O failure.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The journal was malformed.
    #[error("journal: {0}")]
    Journal(#[from] record::RecordError),
    /// A signal CSV could not be read.
    #[error("signal CSV: {0}")]
    Csv(#[from] csv::Error),
    /// A signal CSV lacks a column the reader needs.
    #[error("signal CSV missing `{0}` column")]
    MissingColumn(SignalColumn),
    /// The `--asset` argument is not an asset index.
    #[error("--asset: {0}")]
    AssetArg(#[from] std::num::ParseIntError),
    /// The requested asset has no rows in the signal CSV.
    #[error("asset {asset} not present in {}", path.display())]
    MissingAsset { asset: u32, path: PathBuf },
    /// The lake has no such stream.
    #[error("unknown stream; expected one of l2, bbo, trades, asset_ctx")]
    UnknownStream,
    /// Building, writing or scanning a Parquet frame failed.
    #[error("parquet: {0}")]
    Polars(#[from] polars::prelude::PolarsError),
    /// `DuckDB` could not open an in-memory database.
    #[error("duckdb open: {0}")]
    DuckdbOpen(duckdb::Error),
    /// `DuckDB` could not load httpfs or enable requester-pays S3.
    #[error("duckdb configure httpfs / requester-pays: {0}")]
    DuckdbConfigure(duckdb::Error),
    /// The Reservoir fills query failed.
    #[error("duckdb query: {0}")]
    DuckdbQuery(duckdb::Error),
    /// A report could not be serialized.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// A figure's SVG did not parse.
    #[error("svg parse: {0}")]
    Svg(#[from] resvg::usvg::Error),
    /// The rasterizer could not allocate a pixmap of this size.
    #[error("pixmap {0}x{1}")]
    Pixmap(u32, u32),
    /// An animation was requested with no frames.
    #[error("no frames to encode")]
    NoFrames,
    /// A frame is larger than GIF's 16-bit dimensions allow.
    #[error("frame {0}x{1} exceeds the GIF size limit")]
    FrameTooLarge(u32, u32),
    /// The GIF encoder failed.
    #[error("gif: {0}")]
    Gif(#[from] gif::EncodingError),
}
