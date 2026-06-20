//! `engine` — the hybrid runtime.
//!
//! Owns the SPSC ring boundary and the engine-side consumer. Programs against `venue`
//! traits — never `hyperliquid` (ADR-0001).
//!
//! Phase-3: [`Pipeline`] wires the full spin loop `book → signal → strategy → allocator →
//! risk → oms → plan` (RUNTIME §3) — folding a `MarketEvent` batch through every stage into
//! per-instrument `OrderPlan`s. [`Engine`] remains the book-only consumer the live tape uses;
//! [`ingress`] is the SPSC ring (control plane → engine). The pinned busy-spin thread, the
//! egress ring, and the tokio control-plane wiring (venue tasks, liveness/scheduleCancel,
//! reconnect/resync, rate-limit governor, telemetry, shutdown) land in later phases. See
//! `docs/RUNTIME.md`.

mod engine;
mod pipeline;
mod ring;

#[cfg(test)]
mod tests;

pub use engine::Engine;
pub use pipeline::Pipeline;
pub use ring::{IngressRx, IngressTx, ingress};
