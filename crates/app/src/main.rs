//! `app` — composition root and binaries.
//!
//! Injects a concrete `venue` implementation into the engine and owns config, CLI, and
//! process lifecycle. The **only** crate that depends on `hyperliquid` (ADR-0001).
//!
//! Phase-1 binary: `navier tape` wires the live read→ring→engine pipeline and streams our
//! reconstructed BTC top-of-book to the terminal. Subsequent phases add `record`/`replay`
//! and the pinned engine thread; this is the composition those hang off.

use std::io::{BufReader, BufWriter};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use base::{AssetId, Clock, WallClock};
use engine::{Engine, ingress};
use record::{
    BboRecord, JournalReader, L2SnapshotRecord, Recorder, SegmentHeader, TradeRecord, kind,
};
use venue::MarketEvent;

mod mono_clock;
mod system_wall;

use mono_clock::MonoClock;
use system_wall::SystemWall;

const HL_WS: &str = "wss://api.hyperliquid.xyz/ws";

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
        _ => usage(),
    }
}

fn usage() -> Result<()> {
    eprintln!(
        "navier {} — usage:\n  navier tape [secs]            live BTC tape via read→ring→engine\n  navier record <file> [secs]  record the live feed to a journal\n  navier replay <file>         read a journal back and verify every frame",
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

/// Read a journal back, decoding every frame to confirm it round-trips, and print a
/// per-kind tally. The read half of the record→read loop (and the seed of sim replay).
fn replay(path: String) -> Result<()> {
    let (header, mut reader) = JournalReader::open(BufReader::new(std::fs::File::open(&path)?))?;
    let (mut snapshots, mut bbos, mut trades, mut other) = (0u64, 0u64, 0u64, 0u64);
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
        "journal v{} — {snapshots} snapshots, {bbos} bbo, {trades} trades, {other} other (all decoded)",
        header.version()
    );
    Ok(())
}

/// A WS reader that resolves BTC and pushes normalized events to `sink`, spawned on the
/// control plane. Shared by `tape` (sink → ring) and `record` (sink → journal channel).
fn spawn_reader<S>(sink: S)
where
    S: FnMut(MarketEvent) + Send + 'static,
{
    tokio::spawn(async move {
        let resolve = |coin: &str| (coin == "BTC").then(|| AssetId::new(0));
        let coins = vec!["BTC".to_string()];
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, sink)
            .run(HL_WS, &coins)
            .await;
    });
}

/// Record the live feed to a versioned journal at `path`. The reader pushes onto a
/// channel; this task drains it and writes frames — off the engine path (RESEARCH §1).
async fn record(path: String, secs: Option<u64>) -> Result<()> {
    let wall = SystemWall;
    let header = SegmentHeader::new(MonoClock::new().now_mono(), wall.now_unix_ms());
    let mut recorder = Recorder::new(BufWriter::new(std::fs::File::create(&path)?), header)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<MarketEvent>(8192);
    spawn_reader(move |event| {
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
                    if recorded.is_multiple_of(500) {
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

/// Run the full pipeline against the live HL feed and print our reconstructed BTC top-of-
/// book whenever its touch price moves. The WS reader (control plane) pushes onto the
/// ingress ring; this task drains it through the engine and renders.
async fn tape(secs: Option<u64>) -> Result<()> {
    let (mut tx, mut rx) = ingress(8192);
    let btc = AssetId::new(0);
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    // WS reader on the control plane: its sink pushes normalized events onto the ring.
    spawn_reader(move |event| {
        let _ = tx.push(event);
    });
    println!("connecting to {HL_WS} … Ctrl-C to stop");
    let mut engine = Engine::new();
    let mut last = None;
    loop {
        engine.drain(&mut rx);
        if let Some((bid, ask)) = engine
            .book(btc)
            .and_then(|b| b.best_bid().zip(b.best_ask()))
        {
            // Dedupe on exact touch mantissas; render from f64.
            let key = (bid.price().mantissa(), ask.price().mantissa());
            if Some(key) != last {
                last = Some(key);
                let (b, a) = (bid.price().as_f64(), ask.price().as_f64());
                println!(
                    "BTC  bid {b:>10.1} x{:<8.4}  ask {a:>10.1} x{:<8.4}  mid {:>10.2}  spread {:>5.2}  | {} evts",
                    bid.qty().as_f64(),
                    ask.qty().as_f64(),
                    (b + a) / 2.0,
                    a - b,
                    engine.applied(),
                );
            }
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
