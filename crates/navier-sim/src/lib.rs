//! `navier-sim` — the event-driven simulator.
//!
//! Replays recorded (or synthetic) data through the **same** `navier-signal` /
//! `navier-strategy` / `navier-risk` / `navier-oms` code paths used live, via an
//! in-memory `navier-venue` implementation and a virtual `Clock`. Models fills, fees
//! (maker rebate/taker), funding accrual on the oracle price, and latency. Hosts the
//! replay-parity test harness — the first-class artifact that makes every backtest
//! trustworthy (ADR-0003).
//!
//! Phase-0 skeleton (ROADMAP Phase 2 lands the implementation). See `docs/RESEARCH.md`.
