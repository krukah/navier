//! `navier-risk` — pre-trade risk.
//!
//! Checks and limits on the composed target book: position/inventory limits, notional
//! and leverage caps, drawdown and kill switches, the connectivity-loss state machine,
//! and rate-limit/open-order-cap awareness. Can clamp, scale, or veto, and trigger
//! emergency shutdown. Runs in the hot loop after composition, before OMS diffing; reads
//! `navier-signal` for toxicity/volatility-driven defensive widening.
//!
//! Phase-0 skeleton (ROADMAP Phase 3 lands the implementation). Depends on
//! `navier-core` and `navier-signal`. See `docs/RISK.md`.
