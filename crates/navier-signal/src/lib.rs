//! `navier-signal` — the signal substrate.
//!
//! Composable feature computation over book/trade/funding streams (microprice, multi-
//! level OFI, CVD, VPIN toxicity, funding/carry context, lead-lag), producing the
//! read-only `FeatureSnapshot`. **Signal definitions are the parity contract** —
//! identical in live Rust and Python/Polars research (ADR-0003). Allocation-free on the
//! hot path.
//!
//! Phase-0 skeleton (ROADMAP Phase 2 lands the implementation). Depends on
//! `navier-core` and `navier-book`. See `docs/SIGNALS.md`.
