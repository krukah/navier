//! `engine` — the hybrid runtime.
//!
//! Owns the SPSC ring boundary and the engine-side consumer. Programs against `venue`
//! traits — never `hyperliquid` (ADR-0001).
//!
//! Phase-3: [`Pipeline`] wires the full spin loop `book → signal → strategy → allocator →
//! risk → oms → plan` (RUNTIME §3) — folding a `MarketEvent` batch through every stage into
//! per-instrument `OrderPlan`s. [`Spinner`] drives it over both rings: one `tick` drains
//! [`ingress`] (control plane → engine) and pushes the emitted plans onto [`egress`] (engine →
//! control plane). [`Engine`] remains the book-only consumer the live tape uses. The pinned
//! busy-spin thread that calls `tick` in a hot loop and the tokio control-plane wiring (venue
//! tasks, liveness/scheduleCancel, reconnect/resync, rate-limit governor, telemetry, shutdown)
//! are composed in `app`. See `docs/RUNTIME.md`.

mod egress_rx;
mod egress_tx;
mod engine;
mod ingress_rx;
mod ingress_tx;
mod pipeline;
mod ring;
mod spinner;

#[cfg(test)]
mod tests;

pub use egress_rx::EgressRx;
pub use egress_tx::EgressTx;
pub use engine::Engine;
pub use ingress_rx::IngressRx;
pub use ingress_tx::IngressTx;
pub use pipeline::Pipeline;
pub use ring::{egress, ingress};
pub use spinner::Spinner;
