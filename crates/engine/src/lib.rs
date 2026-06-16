//! `engine` — the hybrid runtime.
//!
//! Owns the SPSC ring boundary and the engine-side consumer. Programs against `venue`
//! traits — never `hyperliquid` (ADR-0001).
//!
//! Phase-1 scope: the [`ingress`] ring (control plane → engine) and an [`Engine`]
//! consumer that drains it and drives per-instrument book reconstruction. The pinned
//! busy-spin thread, the downstream `signal → … → oms` stages, the egress ring, and the
//! tokio control-plane wiring (venue tasks, liveness/scheduleCancel, reconnect/resync,
//! rate-limit governor, telemetry, shutdown) land in later phases. See `docs/RUNTIME.md`.

mod engine;
mod ingress_rx;
mod ingress_tx;
mod ring;

pub use engine::Engine;
pub use ingress_rx::IngressRx;
pub use ingress_tx::IngressTx;
pub use ring::ingress;
