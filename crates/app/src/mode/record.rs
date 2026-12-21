//! The `record` subcommand: record the live feed to a versioned journal. The reader pushes onto a
//! channel; this task drains it and writes frames, off the engine path.

use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base::{Clock, WallClock};
use record::{Recorder, SegmentHeader};
use venue::MarketEvent;

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::clock::{MonoClock, SystemWall};
use crate::command::Command;
use crate::session::Session;

/// `navier record [testnet|mainnet] <path> [secs]`: record until `secs` elapse (or Ctrl-C).
pub(crate) struct Record;

impl Record {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let positional = args.positional(&[]);
        let path = PathBuf::from(*positional.first().ok_or(AppError::Usage(Command::Record))?);
        let secs = positional.get(1).and_then(|s| s.parse::<u64>().ok());
        vitals::Prometheus::serve(Session::metrics_addr());
        let universe = session.universe().await?;
        let wall = SystemWall;
        let header = SegmentHeader::new(MonoClock::new().now(), wall.now_unix_ms());
        let file = std::fs::File::create(&path).map_err(|source| AppError::Create {
            path: path.clone(),
            source,
        })?;
        let mut recorder = Recorder::new(BufWriter::new(file), header)?;
        let (tx, mut rx) = tokio::sync::mpsc::channel::<MarketEvent>(8192);
        session.spawn_reader(universe.clone(), move |event| {
            let _ = tx.try_send(event);
        });
        tracing::debug!(endpoint = session.network().ws_url(), path = %path.display(), coins = ?universe.coins(), "recording");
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
        writeln!(std::io::stdout().lock(), "{}: {recorded} events recorded", path.display())?;
        Ok(())
    }
}
