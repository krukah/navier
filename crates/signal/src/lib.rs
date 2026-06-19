//! `signal` — the signal substrate.
//!
//! Composable feature computation over book/trade/funding streams (microprice, multi-
//! level OFI, CVD, VPIN toxicity, funding/carry context, lead-lag), producing the
//! read-only `FeatureSnapshot`. **Signal definitions are the parity contract** —
//! identical in live Rust and Python/Polars research (ADR-0003). Allocation-free on the
//! hot path.
//!
//! Phase-2: the closed-form fair value of SIGNALS §2 — mid, spread, best-level imbalance,
//! the weighted-mid identity `P_wmid`, and the microprice anchor `P_micro` (served as the
//! documented `:= P_wmid` stand-in until `g(I,S)` is calibrated). The stateful accumulators
//! (OFI, CVD, VPIN, σ, funding, lead-lag) land next. One type per module (CONVENTIONS §10),
//! re-exported here. Depends on `base` and `book`. See `docs/SIGNALS.md`.

mod fair;
mod feature_snapshot;

pub use fair::Fair;
pub use feature_snapshot::FeatureSnapshot;
