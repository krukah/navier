//! The logging side of CONVENTIONS §5: install the `tracing` subscriber.
//!
//! Structured events go to **stderr**, never stdout — `app` writes data (the signal CSV,
//! the tape, the backtest report) to stdout, and a log line on stdout would corrupt it.
//! Level is governed by `RUST_LOG` (default `info`); format is JSON for prod ingestion,
//! pretty for a dev TTY. Mirrors rbp's `telemetry::init` (`.with_writer(std::io::stderr)`).

use std::io::IsTerminal;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Default `EnvFilter` directive when `RUST_LOG` is unset: info-by-default for everything.
/// Lifecycle (`info`) survives; per-event `debug`/`trace` chatter is dropped. Override with
/// `RUST_LOG=debug` (everything) or `RUST_LOG=hyperliquid=debug` (one crate).
const DEFAULT_FILTER: &str = "info";

/// Log output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Human-readable, single-line-per-event — for a dev TTY.
    Pretty,
    /// One JSON object per event — for prod ingestion (Loki/CloudWatch).
    Json,
}

impl Format {
    /// Resolve the format from the environment: `NAVIER_LOG_FORMAT=json|pretty` wins; absent
    /// that, JSON when stderr is **not** a TTY (piped/prod), pretty when it is (dev).
    pub fn from_env() -> Self {
        match std::env::var("NAVIER_LOG_FORMAT").as_deref() {
            Ok("json") => Self::Json,
            Ok("pretty") => Self::Pretty,
            _ if std::io::stderr().is_terminal() => Self::Pretty,
            _ => Self::Json,
        }
    }
}

/// Install the global `tracing` subscriber in `format`. Idempotent — a second call (e.g. a
/// test that also boots telemetry) is ignored rather than panicking. Honors `RUST_LOG`.
///
/// With the `otlp` feature on, the OpenTelemetry span layer is composed **into** the
/// subscriber here at build time (the global subscriber installs once, so it cannot be added
/// after). The default path is behaviorally identical.
pub fn logs(format: Format) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let registry = tracing_subscriber::registry().with(filter);
    match format {
        Format::Json => {
            let registry = registry.with(fmt::layer().json().with_writer(std::io::stderr));
            #[cfg(feature = "otlp")]
            let registry = registry.with(crate::layer());
            let _ = registry.try_init();
        }
        Format::Pretty => {
            let registry = registry.with(fmt::layer().with_writer(std::io::stderr));
            #[cfg(feature = "otlp")]
            let registry = registry.with(crate::layer());
            let _ = registry.try_init();
        }
    }
}
