//! The export backends: the Prometheus scrape endpoint ([`serve`], metrics) and the OTLP
//! traces seam (`layer`/`flush`) for AWS (Tempo/collector), behind the `otlp` feature. The
//! OTLP seam is spans/traces only; metrics stay on the Prometheus endpoint.

mod serve;

#[cfg(feature = "otlp")]
mod otlp;

pub use serve::*;

#[cfg(feature = "otlp")]
pub(crate) use otlp::*;
