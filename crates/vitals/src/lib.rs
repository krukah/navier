//! `vitals` — observability. The control plane logs through [`tracing`] and emits metrics through
//! the typed [`Metrics`] catalog, scraped from a Prometheus endpoint. The hot path never calls a
//! macro: it pushes an [`IterSample`] onto a wait-free ring that a low-priority [`Drain`] folds
//! into HDR histograms. Wiring: `Guard::init(Config::from_env())`, `SampleTx::ring(4096)`,
//! `Drain::new(rx)` on a low-priority task. See `docs/OBSERVABILITY.md`.

mod config;
mod export;
mod format;
mod guard;
mod metrics;
mod telemetry;

#[cfg(test)]
mod tests;

pub use config::*;
pub use export::*;
pub use format::*;
pub use guard::*;
pub use metrics::*;
pub use telemetry::*;
