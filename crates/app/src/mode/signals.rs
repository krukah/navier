//! The `signals` and `archive` subcommands: replay recorded data through the shared signal
//! `Substrate` and write the Rust signal output as CSV — the parity contract and the calibration
//! input. Both producers share one schema, so `research calibrate` reads one format.

use std::ffi::OsStr;
use std::fs::{DirEntry, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use base::{AssetId, Pxx};
use lz4_flex::frame::FrameDecoder;
use sim::{FeatureRow, JournalSource, Replay, SnapshotFold};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::command::Command;
use crate::session::COINS;

/// `navier signals <file> <csv>` and `navier archive <dir> <csv>`.
pub(crate) struct Signals;

impl Signals {
    /// Replay a recorded journal and write the per-event feature trajectory as CSV. Computing the
    /// stateful accumulators once, in Rust, is the parity contract: research never reimplements them.
    pub(crate) fn replay(args: &CliArgs) -> Result<(), AppError> {
        let [path, out] = args.exactly(Command::Signals, &[])?;
        let mut source = JournalSource::open(BufReader::new(Self::open(Path::new(path))?))?;
        let rows = Replay::new().run(&mut source);
        let mut w = BufWriter::new(Self::create(Path::new(out))?);
        Self::header(&mut w)?;
        for r in &rows {
            Self::row(&mut w, r)?;
        }
        w.flush()?;
        writeln!(std::io::stdout().lock(), "{path} → {out}: {} signal rows", rows.len())?;
        Ok(())
    }

    /// Replay the historical `l2Book` archive under `dir` into the same CSV. The archive is a bare
    /// snapshot stream, so consecutive snapshots are diffed ([`SnapshotFold::Update`]). Each coin
    /// replays alone with a fresh `Replay`, as a `COINS`-indexed `AssetId`; bad lines are skipped.
    pub(crate) fn archive(args: &CliArgs) -> Result<(), AppError> {
        let [dir, out] = args.exactly(Command::Archive, &[])?;
        let mut w = BufWriter::new(Self::create(Path::new(out))?);
        Self::header(&mut w)?;
        let mut stdout = std::io::stdout().lock();
        let mut total = 0u64;
        for (index, coin) in (0u32..).zip(COINS) {
            let asset = AssetId::new(index);
            let mut replay = Replay::new().fold_snapshots(SnapshotFold::Update);
            let mut rows = 0u64;
            for path in Self::archive_files(Path::new(dir), coin)? {
                let reader = BufReader::new(FrameDecoder::new(Self::open(&path)?));
                for line in reader.lines() {
                    if let Ok(event) = hyperliquid::ArchiveLine::decode(&line?, asset) {
                        Self::row(&mut w, &replay.observe(&event))?;
                        rows += 1;
                    }
                }
            }
            writeln!(stdout, "  {coin} (asset {index}): {rows} rows")?;
            total += rows;
        }
        w.flush()?;
        writeln!(stdout, "{dir} → {out}: {total} signal rows")?;
        Ok(())
    }

    fn open(path: &Path) -> Result<File, AppError> {
        File::open(path).map_err(|source| AppError::Read {
            path: path.to_owned(),
            source,
        })
    }

    fn create(path: &Path) -> Result<File, AppError> {
        File::create(path).map_err(|source| AppError::Create {
            path: path.to_owned(),
            source,
        })
    }

    /// Every hourly `l2Book` `.lz4` for `coin` under `dir/{YYYYMMDD}/{hour}/l2Book/{COIN}.lz4`, in
    /// chronological order. Hours sort numerically (`0,1,…,23`), not lexically.
    fn archive_files(dir: &Path, coin: &str) -> Result<Vec<PathBuf>, AppError> {
        let mut dates = Self::subdirs(dir)?;
        dates.sort();
        let mut files = Vec::new();
        for date in &dates {
            let mut hours = Self::subdirs(date)?;
            hours.sort_by_key(|h| {
                h.file_name()
                    .and_then(OsStr::to_str)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(u32::MAX)
            });
            for hour in &hours {
                let f = hour.join("l2Book").join(format!("{coin}.lz4"));
                if f.is_file() {
                    files.push(f);
                }
            }
        }
        Ok(files)
    }

    fn subdirs(dir: &Path) -> Result<Vec<PathBuf>, AppError> {
        let entries = std::fs::read_dir(dir).map_err(|source| AppError::Read {
            path: dir.to_owned(),
            source,
        })?;
        Ok(entries
            .filter_map(|e| e.ok().as_ref().map(DirEntry::path))
            .filter(|p| p.as_path().is_dir())
            .collect())
    }

    /// The signal-output CSV header, shared by both producers.
    fn header<W>(w: &mut W) -> std::io::Result<()>
    where
        W: Write,
    {
        writeln!(
            w,
            "t_mono,asset,best_bid,best_ask,mid,spread,imbalance,microprice,depth_imbalance,cvd,ofi,vpin,sigma_quote,sigma_risk,sigma_carry,oracle,mark"
        )
    }

    /// One [`FeatureRow`] as a CSV line (absent optional features render empty).
    fn row<W>(w: &mut W, r: &FeatureRow) -> std::io::Result<()>
    where
        W: Write,
    {
        writeln!(
            w,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            r.t_mono().nanos(),
            r.asset().index(),
            Self::pxcell(r.best_bid()),
            Self::pxcell(r.best_ask()),
            Self::cell(r.mid()),
            Self::cell(r.spread()),
            Self::cell(r.imbalance()),
            Self::cell(r.microprice()),
            Self::cell(r.depth_imbalance()),
            r.cvd(),
            r.ofi(),
            Self::cell(r.vpin()),
            Self::cell(r.sigma()[0]),
            Self::cell(r.sigma()[1]),
            Self::cell(r.sigma()[2]),
            Self::pxcell(r.oracle()),
            Self::pxcell(r.mark()),
        )
    }

    /// CSV cell for an optional `f64` feature: empty when absent.
    fn cell(x: Option<f64>) -> String {
        x.as_ref().map_or_default(ToString::to_string)
    }

    /// CSV cell for an optional fixed-point price: its `f64` value, empty when absent.
    fn pxcell(p: Option<Pxx>) -> String {
        p.map_or_default(|v| v.as_f64().to_string())
    }
}
