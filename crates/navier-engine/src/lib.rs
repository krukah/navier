//! `navier-engine` — the hybrid runtime.
//!
//! Spawns and pins the busy-spin engine thread(s), owns the spin-loop wiring
//! (`book → signal → strategy → allocator → risk → oms → plan`), constructs the
//! ingress/egress SPSC rings, wires the tokio control plane (venue tasks, liveness/
//! scheduleCancel, reconnect/resync supervisor, rate-limit governor, telemetry), and
//! owns the engine `Clock`, backpressure, and graceful/emergency shutdown.
//!
//! Programs against `navier-venue` traits — does **not** depend on `navier-hyperliquid`
//! (ADR-0001). Phase-0 skeleton (ROADMAP Phase 3 lands the implementation). See
//! `docs/RUNTIME.md`.
