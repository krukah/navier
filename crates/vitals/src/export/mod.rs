//! The export backends: the Prometheus scrape endpoint ([`serve`], metrics) and the OTLP
//! traces seam (`layer`/`flush`) for AWS (Tempo/collector). The OTLP seam is spans/traces
//! only — metrics stay on the Prometheus endpoint — and is toggled at runtime by
//! `OTEL_EXPORTER_OTLP_ENDPOINT`, not a build feature.

mod otlp;
mod serve;

pub(crate) use otlp::*;
pub use serve::*;
