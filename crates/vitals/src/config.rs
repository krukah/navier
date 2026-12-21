use std::net::SocketAddr;

use crate::format::Format;

/// Telemetry configuration, resolved from the environment by the composition root. The metrics
/// address is `Some` for binaries that serve a Prometheus scrape endpoint, `None` for logs-only.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    format: Format,
    metrics_addr: Option<SocketAddr>,
}

impl Config {
    /// A logs-only configuration with the format auto-detected from the environment.
    #[must_use]
    pub fn logs_only() -> Self {
        Self {
            format: Format::from_env(),
            metrics_addr: None,
        }
    }

    /// As [`Config::logs_only`], but also serve the Prometheus endpoint at `addr`.
    #[must_use]
    pub fn with_metrics(addr: SocketAddr) -> Self {
        Self {
            format: Format::from_env(),
            metrics_addr: Some(addr),
        }
    }

    /// Log output format: pretty for a dev TTY, JSON for ingestion.
    #[must_use]
    pub fn format(&self) -> Format {
        self.format
    }

    /// Address of the Prometheus `/metrics` endpoint, or `None` for logs-only.
    #[must_use]
    pub fn metrics_addr(&self) -> Option<SocketAddr> {
        self.metrics_addr
    }
}
