//! The `signals` and `archive-signals` subcommands: replay recorded data through the shared
//! signal `Substrate` and write the **recorded Rust signal output** as CSV (SIGNALS §9.3) —
//! the parity contract and the calibration input. Both producers share one schema so
//! `navier-research calibrate` reads one format regardless of source.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;

use anyhow::Result;
use base::{AssetId, Pxx};
use lz4_flex::frame::FrameDecoder;
use sim::{FeatureRow, JournalSource, Replay, SnapshotFold};

use crate::session::COINS;

/// Replay a recorded journal through the shared signal `Substrate` and write the per-event
/// feature trajectory to `out` as CSV. Computing the stateful accumulators once, in Rust, and
/// having research read this is the parity contract: research never reimplements OFI/CVD/VPIN/σ.
pub(crate) fn run(path: String, out: String) -> Result<()> {
    let mut source = JournalSource::open(BufReader::new(std::fs::File::open(&path)?))?;
    let rows = Replay::new().run(&mut source);
    let mut w = BufWriter::new(std::fs::File::create(&out)?);
    header(&mut w)?;
    for r in &rows {
        row(&mut w, r)?;
    }
    w.flush()?;
    println!("{path} → {out}: {} signal rows", rows.len());
    Ok(())
}

/// Replay the historical `l2Book` archive under `dir` through the shared signal `Substrate` and
/// write the same signal-output CSV `run` does — bulk calibration input for OFI `β` (RESEARCH
/// §1.5). The archive is a snapshot stream with no separate BBO/diff feed, so snapshots fold via
/// [`SnapshotFold::Update`] (consecutive snapshots diffed → multi-level OFI). One coin at a time
/// with a fresh `Replay` (per-asset signals are independent and the per-coin clocks differ),
/// `COINS`-indexed `AssetId`. Malformed lines are skipped defensively, never panicked on.
pub(crate) fn archive(dir: String, out: String) -> Result<()> {
    let mut w = BufWriter::new(std::fs::File::create(&out)?);
    header(&mut w)?;
    let mut total = 0u64;
    for (i, coin) in COINS.iter().enumerate() {
        let asset = AssetId::new(i as u32);
        let mut replay = Replay::new().fold_snapshots(SnapshotFold::Update);
        let mut rows = 0u64;
        for path in archive_files(&dir, coin)? {
            let reader = BufReader::new(FrameDecoder::new(std::fs::File::open(&path)?));
            for line in reader.lines() {
                let line = line?;
                if let Ok(event) = hyperliquid::archive_book_event(&line, asset) {
                    row(&mut w, &replay.observe(&event))?;
                    rows += 1;
                }
            }
        }
        println!("  {coin} (asset {i}): {rows} rows");
        total += rows;
    }
    w.flush()?;
    println!("{dir} → {out}: {total} signal rows");
    Ok(())
}

/// Every hourly `l2Book` `.lz4` for `coin` under a pulled archive `dir`, in chronological order.
/// Layout: `dir/{YYYYMMDD}/{hour}/l2Book/{COIN}.lz4` (RESEARCH §1.5). Hours sort numerically
/// (`0,1,…,23`), not lexically.
fn archive_files(dir: &str, coin: &str) -> Result<Vec<PathBuf>> {
    let dirs = |p: &PathBuf| -> Result<Vec<PathBuf>> {
        Ok(std::fs::read_dir(p)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect())
    };
    let mut dates = dirs(&PathBuf::from(dir))?;
    dates.sort();
    let mut files = Vec::new();
    for date in &dates {
        let mut hours = dirs(date)?;
        hours.sort_by_key(|h| {
            h.file_name()
                .and_then(|s| s.to_str())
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

/// The signal-output CSV header (SIGNALS §9.3). Shared by both producers so `navier-research
/// calibrate` reads one schema regardless of source.
fn header<W: Write>(w: &mut W) -> std::io::Result<()> {
    writeln!(
        w,
        "t_mono,asset,best_bid,best_ask,mid,spread,imbalance,microprice,depth_imbalance,cvd,ofi,vpin,sigma_quote,sigma_risk,sigma_carry,oracle,mark"
    )
}

/// One [`FeatureRow`] as a CSV line (absent optional features render empty).
fn row<W: Write>(w: &mut W, r: &FeatureRow) -> std::io::Result<()> {
    writeln!(
        w,
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        r.t_mono.nanos(),
        r.asset.index(),
        pxcell(r.best_bid),
        pxcell(r.best_ask),
        cell(r.mid),
        cell(r.spread),
        cell(r.imbalance),
        cell(r.microprice),
        cell(r.depth_imbalance),
        r.cvd,
        r.ofi,
        cell(r.vpin),
        cell(r.sigma[0]),
        cell(r.sigma[1]),
        cell(r.sigma[2]),
        pxcell(r.oracle),
        pxcell(r.mark),
    )
}

/// CSV cell for an optional `f64` feature: empty when the feature is absent.
fn cell(x: Option<f64>) -> String {
    x.map(|v| v.to_string()).unwrap_or_default()
}

/// CSV cell for an optional fixed-point price: its `f64` value, empty when absent.
fn pxcell(p: Option<Pxx>) -> String {
    p.map(|v| v.as_f64().to_string()).unwrap_or_default()
}
