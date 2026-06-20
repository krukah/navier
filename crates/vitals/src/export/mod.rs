//! The metric export backends: the Prometheus scrape endpoint ([`serve`]) and the OTLP seam
//! (`attach`/`flush`) reserved for AWS (AMP/Tempo), behind the `otlp` feature.

mod serve;

#[cfg(feature = "otlp")]
mod otlp;

pub use serve::*;

#[cfg(feature = "otlp")]
pub(crate) use otlp::*;
