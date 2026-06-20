//! `vitals` — navier's observability foundation.
//!
//! Two telemetry tiers (CONVENTIONS §5, RUNTIME §10, `docs/OBSERVABILITY.md`):
//!
//! 1. **Control plane** — structured [`tracing`] logs + the [`metrics`] facade, exported
//!    over a Prometheus scrape endpoint. Library crates call the typed helpers in
//!    [`metrics`] (this module's [`mod@metrics`]); they never write a raw metric string,
//!    so names can't drift and cardinality stays bounded (rbp's central-registry
//!    discipline, expressed over the facade navier chose).
//! 2. **Hot path** — the engine spin loop must never call a `tracing`/`metrics` macro
//!    (alloc/lock/syscall free, §3). Its only telemetry act is a wait-free
//!    [`SampleTx::push`] of an [`IterSample`] onto an SPSC ring; a low-priority [`Drain`]
//!    off the control plane folds those into HDR histograms (true p50/p99/p999) and
//!    publishes them via the facade.
//!
//! Typical wiring (the composition root, `app`):
//! ```ignore
//! let _guard = vitals::init(vitals::Config::from_env());   // logs + (live) /metrics
//! let (tx, rx) = vitals::telemetry_ring(4096);             // engine producer / drain consumer
//! let mut drain = vitals::Drain::new(rx);                  // spawn on a low-priority task
//! ```

mod drain;
mod init;
pub mod metrics;
#[cfg(feature = "otlp")]
mod otlp;
mod sample;
mod serve;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;

pub use drain::Drain;
pub use init::{Format, logs};
pub use sample::{IterSample, SampleRx, SampleTx, telemetry_ring};
pub use serve::serve;

/// Telemetry configuration, resolved from the environment by the composition root.
///
/// `metrics_addr` is `Some` for the live/record/tape binaries (which serve a Prometheus
/// scrape endpoint) and `None` for the offline subcommands (signals/replay/config), which
/// only need logging.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Log output format (pretty for a dev TTY, JSON for prod/ingestion).
    pub format: Format,
    /// Address to serve the Prometheus `/metrics` endpoint on, or `None` for logs-only.
    pub metrics_addr: Option<SocketAddr>,
}

impl Config {
    /// A logs-only configuration with the format auto-detected from the environment.
    pub fn logs_only() -> Self {
        Self {
            format: Format::from_env(),
            metrics_addr: None,
        }
    }

    /// As [`Config::logs_only`], but also serve the Prometheus endpoint at `addr`.
    pub fn with_metrics(addr: SocketAddr) -> Self {
        Self {
            format: Format::from_env(),
            metrics_addr: Some(addr),
        }
    }
}

/// Install the telemetry stack and return a [`Guard`] that flushes on drop.
///
/// Installs the `tracing` subscriber (always) and, when `config.metrics_addr` is set, the
/// Prometheus recorder + scrape endpoint. Must be called inside a tokio runtime when a
/// metrics address is given (the scrape listener spawns a task). Hold the returned guard for
/// the process lifetime — mirrors rbp's `TelemetryGuard`.
pub fn init(config: Config) -> Guard {
    logs(config.format);
    if let Some(addr) = config.metrics_addr {
        serve(addr);
    }
    #[cfg(feature = "otlp")]
    otlp::attach();
    Guard { _private: () }
}

/// Telemetry lifetime handle. Hold it in `main` for the full binary lifetime; dropping it
/// flushes any buffered exporters.
///
/// With the pull-based Prometheus exporter there is nothing to flush, so `Drop` is a no-op
/// today. It becomes meaningful when the `otlp` seam is enabled (push exporters flush on
/// shutdown), which is why the guard exists now — the API seam is reserved.
pub struct Guard {
    _private: (),
}

impl Drop for Guard {
    fn drop(&mut self) {
        #[cfg(feature = "otlp")]
        otlp::flush();
    }
}
