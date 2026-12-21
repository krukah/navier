//! The export backends: the Prometheus scrape endpoint for metrics and the OTLP seam for traces,
//! toggled at runtime by `OTEL_EXPORTER_OTLP_ENDPOINT`, not a build feature.

mod otlp;
mod prometheus;

pub(crate) use otlp::*;
pub use prometheus::*;
