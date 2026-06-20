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
use base::{
    AssetId, Clock, Exec, MonoInstant, Notional, Price, Qty, StrategyId, Universe, WallClock,
};
use engine::{Engine, Pipeline, ingress};
use lz4_flex::frame::FrameDecoder;
use oms::Oms;
use record::{
    AssetCtxRecord, BboRecord, JournalReader, L2SnapshotRecord, Recorder, SegmentHeader,
    TradeRecord, kind,
};
use risk::Limits;
use sim::{
    FeatureRow, FeeModel, Fees, FillKind, JournalSource, Latency, Ledger, Replay, SimVenue,
    SnapshotFold,
};
use strategy::{Budget, MicropriceMaker, MmParams};
use venue::{MarketDataSource, MarketEvent};

mod calibration;
mod mono_clock;
mod system_wall;

use calibration::Calibration;
use mono_clock::MonoClock;
use system_wall::SystemWall;

const HL_WS: &str = "wss://api.hyperliquid.xyz/ws";
const HL_INFO: &str = "https://api.hyperliquid.xyz/info";
const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];

/// The Prometheus scrape address the live subcommands serve `/metrics` on:
/// `NAVIER_METRICS_ADDR` (host:port) or the default `127.0.0.1:9100`.
fn metrics_addr() -> std::net::SocketAddr {
    std::env::var("NAVIER_METRICS_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::net::SocketAddr::from(([127, 0, 0, 1], 9100)))
}

#[tokio::main]
async fn main() -> Result<()> {
    // Structured logging for every subcommand (to stderr, so stdout stays clean for data
    // output). Live subcommands additionally serve the Prometheus endpoint (CONVENTIONS §5,
    // docs/OBSERVABILITY.md). The guard is held for the process lifetime.
    let _telemetry = vitals::init(vitals::Config::logs_only());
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
        Some("backtest") => match args.next() {
            Some(path) => backtest(path, args.collect()).await,
            None => usage(),
        },
        _ => usage(),
    }
}

fn usage() -> Result<()> {
    eprintln!(
        "navier {} — usage:\n  navier tape [secs]            live tape via read→ring→engine\n  navier record <file> [secs]  record the live feed to a journal\n  navier replay <file>         read a journal back and verify every frame\n  navier signals <file> <csv>  replay a journal → signal-output CSV (calibration input)\n  navier archive-signals <dir> <csv>  replay the l2Book archive → signal-output CSV\n  navier config <toml>         load a calibration TOML → resolved SubstrateConfig (against live meta)\n  navier backtest <journal> [--fills maker|immediate] [--out csv]  replay a journal through the full pipeline → P&L",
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

/// The monotonic ordering key carried by every market event.
fn event_mono(event: &MarketEvent) -> MonoInstant {
    match event {
        MarketEvent::L2Snapshot { t_mono, .. }
        | MarketEvent::Bbo { t_mono, .. }
        | MarketEvent::Trade { t_mono, .. }
        | MarketEvent::FundingCtx { t_mono, .. }
        | MarketEvent::OwnOrderUpdate { t_mono, .. }
        | MarketEvent::OwnFill { t_mono, .. } => *t_mono,
    }
}

/// Drive the closed backtest loop over `source`, folding fills/funding/marks into `ledger`, and
/// return the event count. The per-event sequence keeps causality: previous-step fills feed the
/// pipeline first, then this event's reaction is placed (live strictly after `now`), then this
/// event is matched — so an order can never fill the trade it reacted to.
fn run_backtest<S>(
    pipeline: &mut Pipeline<MicropriceMaker>,
    venue: &mut SimVenue<Latency>,
    ledger: &mut Ledger,
    fees: &Fees,
    source: &mut S,
) -> u64
where
    S: MarketDataSource,
{
    let mut pending: Vec<MarketEvent> = Vec::new();
    let mut events = 0u64;
    while let Some(event) = source.poll() {
        let t = event_mono(&event);
        if !pending.is_empty() {
            let plans = pipeline.on_events(&pending, t);
            venue.apply_plan(&plans, t);
            pending.clear();
        }
        let plans = pipeline.on_events(std::slice::from_ref(&event), t);
        venue.apply_plan(&plans, t);
        let fills = venue.on_event(&event, t);
        for f in &fills {
            if let MarketEvent::OwnFill {
                asset,
                side,
                price,
                qty,
                ..
            } = f
            {
                let fee = fees.maker_fee(Exec::new(*price, *qty));
                ledger.on_fill(*asset, *side, *price, *qty, fee);
            }
        }
        if let MarketEvent::FundingCtx {
            asset,
            oracle,
            mark,
            funding,
            t_mono,
        } = &event
        {
            ledger.accrue_funding(*asset, *oracle, *funding, *t_mono);
            ledger.mark(*asset, *mark);
        }
        ledger.sample_equity(t);
        pending = fills;
        events += 1;
    }
    events
}

/// Replay a recorded journal through the **full** engine `Pipeline` against the `sim` venue and
/// report P&L (RESEARCH §2–3). The Pipeline is the same one live runs, so a strategy proven here
/// behaves identically live (parity). v1 uses the reference `MicropriceMaker` (a placeholder) to
/// prove the loop; the calibrated MM replaces it. Needs a recorded **WS journal** — the l2Book
/// archive has no trade tape, so it cannot drive fills.
///
/// The per-event sequence keeps causality: fills from the previous step feed the pipeline first,
/// then this event's reaction is placed (live at `now + action_latency`, strictly after `now`),
/// then this event is matched — so an order can never fill the trade it reacted to.
async fn backtest(path: String, flags: Vec<String>) -> Result<()> {
    let mut fill = FillKind::Maker;
    let mut out: Option<String> = None;
    let mut rest = flags.into_iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--fills" => {
                fill = match rest.next().as_deref() {
                    Some("immediate") => FillKind::Immediate,
                    Some("maker") | None => FillKind::Maker,
                    Some(other) => bail!("unknown --fills {other:?} (maker|immediate)"),
                }
            }
            "--out" => out = rest.next(),
            other => bail!("unknown backtest flag {other:?}"),
        }
    }

    let universe = configured_universe().await?;
    let config = Calibration::load("config/calibration.toml")?.to_substrate_config(&universe);
    let assets: Vec<AssetId> = universe.instruments().iter().map(|i| i.asset()).collect();

    // Placeholder ladder + risk/budget/oms — proves the loop, not a calibrated strategy.
    let px = |v: f64| Price::from_mantissa((v * 1e8) as i64);
    let qty = |v: f64| Qty::from_mantissa((v * 1e8) as i64);
    let usd = |v: f64| Notional::of(px(v), qty(1.0));
    let params = MmParams::new(px(0.5), px(0.5), 3, qty(0.01));
    let maker = MicropriceMaker::new(StrategyId::new(1), assets, params);
    let budget = Budget::new(8, usd(1_000_000.0));
    let limits = Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0));
    let oms = Oms::new(px(0.01), qty(0.001));
    let mut pipeline = Pipeline::with_config(vec![maker], budget, limits, oms, config);

    // Placeholder fees (maker SIGN is TODO-VERIFY vs HL) + a 5ms-each-way action/feed latency.
    let maker_rate = 0.0001;
    let fees = Fees::new(maker_rate, 0.000_35);
    let mut venue = SimVenue::new(fill, Latency::new(5_000_000, 5_000_000));
    let mut ledger = Ledger::new();

    let mut source = JournalSource::open(BufReader::new(std::fs::File::open(&path)?))?;
    let events = run_backtest(&mut pipeline, &mut venue, &mut ledger, &fees, &mut source);

    println!(
        "backtest {path} — {events} events, fills {fill:?}, universe {:?}",
        universe.coins()
    );
    println!("{}", ledger.report(venue.placed(), maker_rate));
    if let Some(out) = out {
        let mut w = BufWriter::new(std::fs::File::create(&out)?);
        writeln!(w, "t_mono,equity")?;
        for (t, e) in ledger.equity_curve() {
            writeln!(w, "{},{e}", t.nanos())?;
        }
        w.flush()?;
        println!("equity curve → {out}");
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

/// The signal-output CSV header (SIGNALS §9.3). Shared by every producer so `navier-research
/// calibrate` reads one schema regardless of source.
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

/// Replay a recorded journal through the shared signal `Substrate` and write the per-event
/// feature trajectory to `out` as CSV — the **recorded Rust signal output** (SIGNALS §9.3).
/// Computing the stateful accumulators once, in Rust, and having research read this is the
/// parity contract: research never reimplements OFI/CVD/VPIN/σ. `navier-research calibrate`
/// regresses Δmid on OFI over this file for the price-impact slope `β`/R² (§4.4).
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
    vitals::serve(metrics_addr());
    let universe = configured_universe().await?;
    let wall = SystemWall;
    let header = SegmentHeader::new(MonoClock::new().now(), wall.now_unix_ms());
    let mut recorder = Recorder::new(BufWriter::new(std::fs::File::create(&path)?), header)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<MarketEvent>(8192);
    spawn_reader(universe.clone(), move |event| {
        let _ = tx.try_send(event);
    });
    tracing::info!(endpoint = HL_WS, path, coins = ?universe.coins(), "recording to journal; Ctrl-C to stop");
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut recorded = 0u64;
    loop {
        tokio::select! {
            event = rx.recv() => match event {
                Some(event) => {
                    recorder.record(&event, wall.now_unix_ms())?;
                    vitals::metrics::recorded_event();
                    recorded += 1;
                    if recorded.is_multiple_of(1000) {
                        tracing::info!(recorded, "recording progress");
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
    tracing::info!(recorded, path, "recording complete");
    Ok(())
}

/// Run the full pipeline against the live feed and print each instrument's reconstructed
/// top-of-book whenever its touch price moves.
async fn tape(secs: Option<u64>) -> Result<()> {
    vitals::serve(metrics_addr());
    let universe = configured_universe().await?;
    let (mut tx, mut rx) = ingress(8192);
    spawn_reader(universe.clone(), move |event| {
        let _ = tx.push(event);
    });
    tracing::info!(endpoint = HL_WS, coins = ?universe.coins(), "tape connecting; Ctrl-C to stop");

    // Hot-path telemetry (RUNTIME §10): the loop measures each batched drain and pushes a
    // fixed-size IterSample onto an SPSC ring; a low-priority drain task folds them into HDR
    // histograms and publishes p50/p99/p999 + ring occupancy through the metrics facade. This
    // is the read-only Phase-1 stand-in for the pinned spin loop's in-loop sample push.
    let clock = MonoClock::new();
    let (mut samples, sample_rx) = vitals::telemetry_ring(4096);
    tokio::spawn(async move {
        let mut drain = vitals::Drain::new(sample_rx);
        let mut collect = tokio::time::interval(Duration::from_millis(50));
        let mut publish = tokio::time::interval(Duration::from_secs(5));
        loop {
            tokio::select! {
                _ = collect.tick() => { drain.collect(); }
                _ = publish.tick() => { drain.collect(); drain.publish(); }
            }
        }
    });

    let mut engine = Engine::new();
    let mut last: HashMap<AssetId, (i64, i64)> = HashMap::new();
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    loop {
        let occupancy = rx.occupancy() as u16;
        let t0 = clock.now();
        let batch = engine.drain(&mut rx);
        let t1 = clock.now();
        samples.push(vitals::IterSample::new(t0, t1, batch as u16, occupancy, 0));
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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Level, Side, WallMs};
    use record::{JournalWriter, Stamps};
    use signal::SubstrateConfig;

    fn p(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn q(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(price: f64, size: f64) -> Level {
        Level::new(p(price), q(size))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    const BTC: AssetId = AssetId::new(0);

    /// A synthetic session: snapshot (microprice 100.3) → asset-ctx (unlocks quoting, mark 100.25)
    /// → a sell crossing the maker's quoted bid (100.2, inside the spread ⇒ no queue ahead).
    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(0), WallMs::new(0)),
        )
        .unwrap();
        let snap =
            L2SnapshotRecord::new(stamps(1), BTC, vec![lvl(100.0, 3.0)], vec![lvl(100.5, 2.0)]);
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        let ctx = AssetCtxRecord::new(stamps(2), BTC, p(100.25), p(100.25), 0);
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        let trade = TradeRecord::new(stamps(3), BTC, Side::Ask, Exec::new(p(100.2), q(1.0)));
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    #[test]
    fn the_full_loop_quotes_then_fills_against_a_crossing_trade() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let usd = Notional::of(p(1_000_000.0), q(1.0));
        let maker = MicropriceMaker::new(
            StrategyId::new(1),
            vec![BTC],
            MmParams::new(p(0.1), p(0.1), 1, q(1.0)),
        );
        let mut pipeline = Pipeline::with_config(
            vec![maker],
            Budget::new(8, usd),
            Limits::new(500, q(100.0), usd, q(100.0)),
            Oms::new(p(0.01), q(0.001)),
            SubstrateConfig::default(),
        );
        // Zero latency: an order placed at t=2 is live for the t=3 trade (strict > gate still holds).
        let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
        let mut ledger = Ledger::new();
        let fees = Fees::new(0.0001, 0.000_35);

        let events = run_backtest(&mut pipeline, &mut venue, &mut ledger, &fees, &mut source);

        assert_eq!(events, 3);
        let report = ledger.report(venue.placed(), 0.0001);
        assert!(report.placed > 0, "the maker should have quoted");
        assert_eq!(
            report.fills, 1,
            "the sell crosses our resting bid exactly once"
        );
        assert_eq!(report.per_asset[0].position, 1.0, "a filled bid ⇒ long 1");
    }
}
