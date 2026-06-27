//! The `tape` subcommand: run the full pipeline against the live feed and print each instrument's
//! reconstructed top-of-book whenever its touch price moves.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::Result;
use base::{AssetId, Clock};
use engine::{Engine, ingress};

use crate::clock::MonoClock;
use crate::session::{configured_universe, metrics_addr, spawn_reader, take_network};

/// `navier tape [testnet|mainnet] [secs]` — tape the live feed through the engine for `secs` (or
/// until Ctrl-C), printing touch-price moves.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, rest) = take_network(args);
    let secs = rest.iter().find_map(|a| a.parse::<u64>().ok());
    vitals::serve(metrics_addr());
    let universe = configured_universe(network).await?;
    let (mut tx, mut rx) = ingress(8192);
    spawn_reader(network, universe.clone(), move |event| {
        let _ = tx.push(event);
    });
    tracing::info!(endpoint = network.ws_url(), coins = ?universe.coins(), "tape connecting; Ctrl-C to stop");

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
