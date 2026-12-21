//! Structured logs go to **stderr**, never stdout: `app` writes data (CSV, tapes, reports) to
//! stdout. `RUST_LOG` sets the level (default `info`).

use std::io::IsTerminal;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::export::Otlp;

/// `EnvFilter` directive when `RUST_LOG` is unset: lifecycle `info` survives, per-event chatter
/// is dropped.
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
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("NAVIER_LOG_FORMAT").as_deref() {
            Ok("json") => Self::Json,
            Ok("pretty") => Self::Pretty,
            _ if std::io::stderr().is_terminal() => Self::Pretty,
            _ => Self::Json,
        }
    }

    /// Install the global `tracing` subscriber in this format, honoring `RUST_LOG`. A second call
    /// is ignored. The OTLP span layer composes in here because the subscriber installs once.
    pub fn install(self) {
        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
        let registry = tracing_subscriber::registry().with(filter);
        match self {
            Self::Json => {
                let registry = registry
                    .with(fmt::layer().json().with_writer(std::io::stderr))
                    .with(Otlp::layer());
                let _ = registry.try_init();
            }
            Self::Pretty => {
                let registry = registry
                    .with(fmt::layer().with_writer(std::io::stderr))
                    .with(Otlp::layer());
                let _ = registry.try_init();
            }
        }
    }
}
