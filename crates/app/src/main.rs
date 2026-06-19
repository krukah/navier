//! `app` — composition root and binaries.
//!
//! Injects a concrete `venue` implementation into the engine and owns config, CLI, and
//! process lifecycle. The **only** crate that depends on `hyperliquid` (ADR-0001).
//!
//! Phase-1 binaries: `tape` (live read→ring→engine, rendered), `record` (capture the feed
//! to a journal), `replay` (read a journal back). The instrument set is validated against
//! the HL `meta` universe at startup (ADR-0005).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use base::{AssetId, Clock, Price, Universe, WallClock};
use engine::{Engine, ingress};
use lz4_flex::frame::FrameDecoder;
use record::{
    AssetCtxRecord, BboRecord, JournalReader, L2SnapshotRecord, Recorder, SegmentHeader,
    TradeRecord, kind,
};
use sim::{FeatureRow, JournalSource, Replay, SnapshotFold};
use venue::MarketEvent;

mod calibration;
mod mono_clock;
mod system_wall;

use calibration::Calibration;
use mono_clock::MonoClock;
use system_wall::SystemWall;

const HL_WS: &str = "wss://api.hyperliquid.xyz/ws";
const HL_INFO: &str = "https://api.hyperliquid.xyz/info";
const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("tape") => tape(args.next().and_then(|s| s.parse().ok())).await,
        Some("record") => match args.next() {
            Some(path) => record(path, args.next().and_then(|s| s.parse().ok())).await,
            None => usage(),
        },
        Some("replay") => match args.next() {
            Some(path) => replay(path),
            None => usage(),
        },
        Some("signals") => match (args.next(), args.next()) {
            (Some(path), Some(out)) => signals(path, out),
            _ => usage(),
        },
        Some("archive-signals") => match (args.next(), args.next()) {
            (Some(dir), Some(out)) => archive_signals(dir, out),
            _ => usage(),
        },
        Some("probe") => match (args.next(), args.next()) {
            (Some(channel), Some(coin)) => probe(channel, coin).await,
            _ => usage(),
        },
        Some("config") => match args.next() {
            Some(path) => show_config(path).await,
            None => usage(),
        },
        _ => usage(),
    }
}

fn usage() -> Result<()> {
    eprintln!(
        "navier {} — usage:\n  navier tape [secs]            live tape via read→ring→engine\n  navier record <file> [secs]  record the live feed to a journal\n  navier replay <file>         read a journal back and verify every frame\n  navier signals <file> <csv>  replay a journal → signal-output CSV (calibration input)\n  navier archive-signals <dir> <csv>  replay the l2Book archive → signal-output CSV\n  navier config <toml>         load a calibration TOML → resolved SubstrateConfig (against live meta)",
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

/// Build the session universe: fetch the HL `meta` perp list and validate the configured
/// coins against it (ADR-0005). Fails fast if a configured coin is not listed.
async fn configured_universe() -> Result<Universe> {
    let meta = hyperliquid::fetch_universe(HL_INFO).await?;
    let selected = COINS
        .iter()
        .map(|coin| {
            meta.iter()
                .find(|i| i.coin() == *coin)
                .cloned()
                .ok_or_else(|| anyhow!("{coin} not in HL meta universe"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Universe::new(selected))
}

/// Spawn the WS reader on the control plane, resolving and subscribing `universe`'s coins
/// and pushing normalized events to `sink`.
fn spawn_reader<S>(universe: Universe, sink: S)
where
    S: FnMut(MarketEvent) + Send + 'static,
{
    tokio::spawn(async move {
        let coins = universe.coins();
        let resolve = move |coin: &str| universe.resolve(coin);
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, sink)
            .run(HL_WS, &coins)
            .await;
    });
}

/// Dump the first few raw frames of a WS `channel` for `coin` — for verifying wire shapes
/// against the live venue.
async fn probe(channel: String, coin: String) -> Result<()> {
    for frame in hyperliquid::probe_frames(HL_WS, &channel, &coin, 3).await? {
        println!("{frame}");
    }
    Ok(())
}

/// Load a calibration TOML, resolve its per-asset VPIN buckets against the live HL universe, and
/// print the `SubstrateConfig` the engine `Pipeline` would run with — the calibration-wiring check
/// (there is no live `Pipeline` binary yet; this exercises the loader end-to-end). RESEARCH §1.5.
async fn show_config(path: String) -> Result<()> {
    let universe = configured_universe().await?;
    let calibration = Calibration::load(&path)?;
    let config = calibration.to_substrate_config(&universe);
    println!("{path} → SubstrateConfig (universe {:?})", universe.coins());
    println!(
        "  levels {}  rho {}  vpin_window {}  ofi_window {}ns  halflives {:?}ns",
        config.levels(),
        config.rho(),
        config.vpin_window(),
        config.ofi_window(),
        config.halflives(),
    );
    for coin in calibration.vpin_buckets().keys() {
        match universe.resolve(coin) {
            Some(asset) => println!(
                "  vpin_bucket {coin:<5} (asset {:>2}) = ${:.0}",
                asset.index(),
                config.vpin_bucket(asset).as_f64()
            ),
            None => println!("  vpin_bucket {coin:<5}  — skipped (not in universe)"),
        }
    }
    Ok(())
}

/// Read a journal back, decoding every frame to confirm it round-trips, and print a
/// per-kind tally. The read half of the record→read loop (and the seed of sim replay).
fn replay(path: String) -> Result<()> {
    let (header, mut reader) = JournalReader::open(BufReader::new(std::fs::File::open(&path)?))?;
    let (mut snapshots, mut bbos, mut trades, mut ctxs, mut other) = (0u64, 0u64, 0u64, 0u64, 0u64);
    while let Some(frame) = reader.next_frame()? {
        let ok = match frame.tag() {
            kind::L2_SNAPSHOT => {
                snapshots += 1;
                L2SnapshotRecord::decode(frame.payload()).is_some()
            }
            kind::BBO => {
                bbos += 1;
                BboRecord::decode(frame.payload()).is_some()
            }
            kind::TRADE => {
                trades += 1;
                TradeRecord::decode(frame.payload()).is_some()
            }
            kind::ASSET_CTX => {
                ctxs += 1;
                AssetCtxRecord::decode(frame.payload()).is_some()
            }
            _ => {
                other += 1;
                true
            }
        };
        if !ok {
            bail!(
                "frame (tag {}) failed to decode — journal corrupt or format drift",
                frame.tag()
            );
        }
    }
    println!(
        "journal v{} — {snapshots} snapshots, {bbos} bbo, {trades} trades, {ctxs} asset-ctx, {other} other (all decoded)",
        header.version()
    );
    Ok(())
}

/// CSV cell for an optional `f64` feature: empty when the feature is absent.
fn cell(x: Option<f64>) -> String {
    x.map(|v| v.to_string()).unwrap_or_default()
}

/// CSV cell for an optional fixed-point price: its `f64` value, empty when absent.
fn pxcell(p: Option<Price>) -> String {
    p.map(|v| v.as_f64().to_string()).unwrap_or_default()
}

/// The signal-output CSV header (SIGNALS §9.3). Shared by every producer so `calibrate.py`
/// reads one schema regardless of source.
fn signal_header<W: Write>(w: &mut W) -> std::io::Result<()> {
    writeln!(
        w,
        "t_mono,asset,best_bid,best_ask,mid,spread,imbalance,microprice,depth_imbalance,cvd,ofi,vpin,sigma_quote,sigma_risk,sigma_carry,oracle,mark"
    )
}

/// One [`FeatureRow`] as a CSV line (absent optional features render empty).
fn signal_row<W: Write>(w: &mut W, r: &FeatureRow) -> std::io::Result<()> {
    writeln!(
        w,
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        r.t_mono.0,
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

/// Replay a recorded journal through the shared signal `Substrate` and write the per-event
/// feature trajectory to `out` as CSV — the **recorded Rust signal output** (SIGNALS §9.3).
/// Computing the stateful accumulators once, in Rust, and having research read this is the
/// parity contract: Python never reimplements OFI/CVD/VPIN/σ. `research/calibrate.py` regresses
/// Δmid on OFI over this file for the price-impact slope `β`/R² (§4.4).
fn signals(path: String, out: String) -> Result<()> {
    let mut source = JournalSource::open(BufReader::new(std::fs::File::open(&path)?))?;
    let rows = Replay::new().run(&mut source);
    let mut w = BufWriter::new(std::fs::File::create(&out)?);
    signal_header(&mut w)?;
    for r in &rows {
        signal_row(&mut w, r)?;
    }
    w.flush()?;
    println!("{path} → {out}: {} signal rows", rows.len());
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

/// Replay the historical `l2Book` archive under `dir` through the shared signal `Substrate` and
/// write the same signal-output CSV `signals` does — bulk calibration input for OFI `β`
/// (RESEARCH §1.5). The archive is a snapshot stream with no separate BBO/diff feed, so snapshots
/// fold via [`SnapshotFold::Update`] (consecutive snapshots diffed → multi-level OFI). One coin at
/// a time with a fresh `Replay` (per-asset signals are independent and the per-coin clocks differ),
/// `COINS`-indexed `AssetId`. Malformed lines are skipped defensively, never panicked on.
fn archive_signals(dir: String, out: String) -> Result<()> {
    let mut w = BufWriter::new(std::fs::File::create(&out)?);
    signal_header(&mut w)?;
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
                    signal_row(&mut w, &replay.observe(&event))?;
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

/// Record the live feed to a versioned journal at `path`. The reader pushes onto a
/// channel; this task drains it and writes frames — off the engine path (RESEARCH §1).
async fn record(path: String, secs: Option<u64>) -> Result<()> {
    let universe = configured_universe().await?;
    println!("universe: {:?}", universe.coins());
    let wall = SystemWall;
    let header = SegmentHeader::new(MonoClock::new().now_mono(), wall.now_unix_ms());
    let mut recorder = Recorder::new(BufWriter::new(std::fs::File::create(&path)?), header)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<MarketEvent>(8192);
    spawn_reader(universe, move |event| {
        let _ = tx.try_send(event);
    });
    println!("recording {HL_WS} → {path} … Ctrl-C to stop");
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut recorded = 0u64;
    loop {
        tokio::select! {
            event = rx.recv() => match event {
                Some(event) => {
                    recorder.record(&event, wall.now_unix_ms())?;
                    recorded += 1;
                    if recorded.is_multiple_of(1000) {
                        println!("  {recorded} events");
                    }
                }
                None => break,
            },
            _ = tick.tick() => {
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    break;
                }
            }
        }
    }
    recorder.flush()?;
    println!("recorded {recorded} events to {path}");
    Ok(())
}

/// Run the full pipeline against the live feed and print each instrument's reconstructed
/// top-of-book whenever its touch price moves.
async fn tape(secs: Option<u64>) -> Result<()> {
    let universe = configured_universe().await?;
    let (mut tx, mut rx) = ingress(8192);
    spawn_reader(universe.clone(), move |event| {
        let _ = tx.push(event);
    });
    println!(
        "connecting to {HL_WS} for {:?} … Ctrl-C to stop",
        universe.coins()
    );
    let mut engine = Engine::new();
    let mut last: HashMap<AssetId, (i64, i64)> = HashMap::new();
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    loop {
        engine.drain(&mut rx);
        for inst in universe.instruments() {
            let Some((bid, ask)) = engine
                .book(inst.asset())
                .and_then(|b| b.best_bid().zip(b.best_ask()))
            else {
                continue;
            };
            let key = (bid.price().mantissa(), ask.price().mantissa());
            if last.get(&inst.asset()) != Some(&key) {
                last.insert(inst.asset(), key);
                // Per-instrument price precision so a sub-cent spread doesn't read as locked.
                let prec = inst.max_price_decimals() as usize;
                let coin = inst.coin();
                let (b, a) = (bid.price().as_f64(), ask.price().as_f64());
                let (bq, aq, spread, n) = (
                    bid.qty().as_f64(),
                    ask.qty().as_f64(),
                    a - b,
                    engine.applied(),
                );
                println!(
                    "{coin:<5} bid {b:>12.prec$} x{bq:<9.4}  ask {a:>12.prec$} x{aq:<9.4}  spread {spread:>8.prec$}  | {n} evts"
                );
            }
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
