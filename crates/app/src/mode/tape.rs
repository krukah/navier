//! The `tape` subcommand: run the full pipeline against the live feed and print each instrument's
//! reconstructed top-of-book whenever its touch price moves.

use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, Instant};

use base::{AssetId, Clock};
use engine::{Engine, IngressTx};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::clock::MonoClock;
use crate::session::Session;

/// `navier tape [testnet|mainnet] [secs]`: tape the live feed for `secs` (or until Ctrl-C).
pub(crate) struct Tape;

impl Tape {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let secs = args.positional(&[]).iter().find_map(|a| a.parse::<u64>().ok());
        vitals::Prometheus::serve(Session::metrics_addr());
        let universe = session.universe().await?;
        let (mut tx, mut rx) = IngressTx::ring(8192);
        session.spawn_reader(universe.clone(), move |event| {
            let _ = tx.push(event);
        });
        tracing::debug!(endpoint = session.network().ws_url(), coins = ?universe.coins(), "tape connecting");
        // Hot-path telemetry: each drain pushes an IterSample onto an SPSC ring, and a low-priority
        // task folds them into HDR histograms and publishes the percentiles.
        let clock = MonoClock::new();
        let (mut samples, sample_rx) = vitals::SampleTx::ring(4096);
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

        let mut out = std::io::stdout().lock();
        let mut engine = Engine::new();
        let mut last: HashMap<AssetId, (i64, i64)> = HashMap::new();
        let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
        loop {
            let occupancy = u16::try_from(rx.occupancy()).unwrap_or(u16::MAX);
            let t0 = clock.now();
            let batch = u16::try_from(engine.drain(&mut rx)).unwrap_or(u16::MAX);
            let t1 = clock.now();
            samples.push(vitals::IterSample::new(t0, t1, batch, occupancy, 0));
            for inst in universe.instruments() {
                let Some((bid, ask)) = engine.book(inst.asset()).and_then(|b| b.best_bid().zip(b.best_ask())) else {
                    continue;
                };
                let key = (bid.price().mantissa(), ask.price().mantissa());
                if last.get(&inst.asset()) != Some(&key) {
                    last.insert(inst.asset(), key);
                    // Per-instrument price precision so a sub-cent spread doesn't read as locked.
                    let prec = inst.max_price_decimals() as usize;
                    let coin = inst.coin();
                    let (b, a) = (bid.price().as_f64(), ask.price().as_f64());
                    let (bq, aq, spread, n) = (bid.qty().as_f64(), ask.qty().as_f64(), a - b, engine.applied());
                    writeln!(
                        out,
                        "{coin:<5} bid {b:>12.prec$} x{bq:<9.4}  ask {a:>12.prec$} x{aq:<9.4}  spread {spread:>8.prec$}  | {n} evts"
                    )?;
                }
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}
