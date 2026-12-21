//! The `record` subcommand: record the live feed to a versioned journal. The reader pushes onto
//! a channel; this task drains it and writes frames — off the engine path (RESEARCH §1).

use std::io::BufWriter;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use base::{Clock, WallClock};
use record::{Recorder, SegmentHeader};
use venue::MarketEvent;

use crate::clock::MonoClock;
use crate::clock::SystemWall;
use crate::session::{configured_universe, metrics_addr, spawn_reader, take_network};

/// `navier record [testnet|mainnet] <path> [secs]` — record the live feed to a versioned journal
/// at `path`, stopping after `secs` (or on Ctrl-C).
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, rest) = take_network(args);
    let mut rest = rest.into_iter();
    let path = rest
        .next()
        .context("usage: navier record [testnet|mainnet] <path> [secs]")?;
    let secs = rest.next().and_then(|s| s.parse::<u64>().ok());
    vitals::Prometheus::serve(metrics_addr());
    let universe = configured_universe(network).await?;
    let wall = SystemWall;
    let header = SegmentHeader::new(MonoClock::new().now(), wall.now_unix_ms());
    let mut recorder = Recorder::new(BufWriter::new(std::fs::File::create(&path)?), header)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<MarketEvent>(8192);
    spawn_reader(network, universe.clone(), move |event| {
        let _ = tx.try_send(event);
    });
    tracing::info!(endpoint = network.ws_url(), path, coins = ?universe.coins(), "recording to journal; Ctrl-C to stop");
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut recorded = 0u64;
    loop {
        tokio::select! {
            event = rx.recv() => match event {
                Some(event) => {
                    recorder.record(&event, wall.now_unix_ms())?;
                    vitals::Metrics::recorded_event();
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
