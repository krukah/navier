use std::net::SocketAddr;

use metrics_exporter_prometheus::PrometheusBuilder;

/// The pull-based Prometheus exporter: serves the rendered registry on `GET /metrics`. Until it
/// is installed, the [`Metrics`](crate::Metrics) helpers are silent no-ops.
pub struct Prometheus;

impl Prometheus {
    /// Install the global recorder and start the scrape endpoint on `addr`, inside a tokio
    /// runtime. Returns whether it came up; a failure is logged and swallowed, since telemetry
    /// must never take the process down.
    pub fn serve(addr: SocketAddr) -> bool {
        match PrometheusBuilder::new().with_http_listener(addr).install() {
            Ok(()) => {
                // lint:allow(happy-path-log) operators need the bound scrape address once at startup
                tracing::info!(%addr, "prometheus scrape endpoint listening at /metrics");
                true
            }
            Err(error) => {
                tracing::warn!(%error, %addr, "prometheus scrape endpoint failed to start");
                false
            }
        }
    }
}
