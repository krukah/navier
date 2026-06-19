//! `signal` — the signal substrate.
//!
//! Composable feature computation over book/trade/funding streams (microprice, multi-
//! level OFI, CVD, VPIN toxicity, funding/carry context, lead-lag), producing the
//! read-only `FeatureSnapshot`. **Signal definitions are the parity contract** — one Rust
//! definition shared by live, `sim` replay, and the `research` crate (ADR-0003).
//! Allocation-free on the hot path.
//!
//! Phase-2: the closed-form fair value of SIGNALS §2 — mid, spread, best-level imbalance,
//! the weighted-mid identity `P_wmid`, and the microprice anchor `P_micro` (served as the
//! documented `:= P_wmid` stand-in until `g(I,S)` is calibrated) — plus the first stateful
//! accumulators: best-level [`Ofi`] (§4.1), [`Cvd`] signed trade-flow (§5.1), and the
//! [`FundingCtx`] feature (§7). Each folds over `base`/`book` types (the engine adapts its
//! `venue::MarketEvent` stream, since `signal` must not depend on `venue`) with windows/
//! params injected, never baked in.
//!
//! Deferred — blocked on open canon decisions, not built here: multi-level OFI's
//! depth-weighted aggregation + queue-reallocation rule (SIGNALS §4.2–4.3, Open questions)
//! and VPIN (the `V`/`n`/`σ_ΔP` calibration set + the TODO-VERIFY bulk-classification
//! constant, §5.3). σ (§6) and lead-lag (§8) likewise await their calibration/feed work.
//!
//! One type per module (CONVENTIONS §10), re-exported here. Depends on `base` and `book`.
//! See `docs/SIGNALS.md`.

mod cdf;
mod cvd;
mod depth_imbalance;
mod ewma_vol;
mod exp_decay;
mod fair;
mod feature_snapshot;
mod features;
mod funding_ctx;
mod horizon;
mod level_weights;
mod multi_ofi;
mod ofi;
mod sigma;
mod standard_normal;
mod substrate;
mod vol_estimator;
mod vpin;

pub use cdf::Cdf;
pub use cvd::Cvd;
pub use depth_imbalance::DepthImbalance;
pub use ewma_vol::EwmaVol;
pub use exp_decay::ExpDecay;
pub use fair::Fair;
pub use feature_snapshot::FeatureSnapshot;
pub use features::Features;
pub use funding_ctx::FundingCtx;
pub use horizon::Horizon;
pub use level_weights::LevelWeights;
pub use multi_ofi::MultiOfi;
pub use ofi::Ofi;
pub use sigma::Sigma;
pub use standard_normal::StandardNormal;
pub use substrate::{Substrate, SubstrateConfig};
pub use vol_estimator::VolEstimator;
pub use vpin::Vpin;
