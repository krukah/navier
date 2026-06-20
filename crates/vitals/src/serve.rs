//! The metrics-export side of CONVENTIONS §5: install the Prometheus recorder + scrape
//! endpoint.
//!
//! Pull-based — `metrics-exporter-prometheus` serves the rendered registry on `GET
//! /metrics` over `addr`; a local Prometheus scrapes it (see `infra/prometheus`). Once the
//! recorder is installed, the [`crate::metrics`] facade helpers emit; before it (offline
//! subcommands, tests) those helpers are silent no-ops, so callers never depend on the
//! endpoint being up.

use std::net::SocketAddr;

use metrics_exporter_prometheus::PrometheusBuilder;

/// Install the global Prometheus recorder and start the scrape endpoint on `addr`. Returns
/// whether it came up. Must be called inside a tokio runtime (the listener spawns a task).
/// A failure (port in use, second call) is logged and swallowed — telemetry must never take
/// the process down.
pub fn serve(addr: SocketAddr) -> bool {
    match PrometheusBuilder::new()
        .with_http_listener(addr)
        .install()
    {
        Ok(()) => {
            tracing::info!(%addr, "prometheus scrape endpoint listening at /metrics");
            true
        }
        Err(error) => {
            tracing::warn!(%error, %addr, "prometheus scrape endpoint failed to start");
            false
        }
    }
}
