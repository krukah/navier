//! The per-instrument derived (stateful) signal outputs the snapshot exposes (SIGNALS §1).

use crate::funding_ctx::FundingCtx;
use crate::horizon::Horizon;

/// The materialized stateful signal values for one instrument — what the [`Substrate`] reads
/// out of its accumulators each tick for the read-only `FeatureSnapshot` to borrow (SIGNALS
/// §1). The closed-form fair value lives in [`Fair`](crate::Fair) alongside this; these are
/// the windowed/accumulated outputs (`I^(L)`, `OFI^(L)`, `CVD`, VPIN, σ per horizon, funding).
/// `Default` is the neutral view (no data yet): zero flow, `None` toxicity/σ/funding.
///
/// [`Substrate`]: crate::Substrate
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    depth_imbalance: Option<f64>,
    ofi: f64,
    cvd: f64,
    vpin: Option<f64>,
    sigma: [Option<f64>; 3],
    funding: Option<FundingCtx>,
}

impl Features {
    /// Set the depth-weighted imbalance `I^(L)`.
    pub fn with_depth_imbalance(self, depth_imbalance: Option<f64>) -> Self {
        Self {
            depth_imbalance,
            ..self
        }
    }

    /// Set the windowed multi-level OFI `OFI^(L)`.
    pub fn with_ofi(self, ofi: f64) -> Self {
        Self { ofi, ..self }
    }

    /// Set the cumulative trade-flow `CVD`.
    pub fn with_cvd(self, cvd: f64) -> Self {
        Self { cvd, ..self }
    }

    /// Set the VPIN toxicity gauge.
    pub fn with_vpin(self, vpin: Option<f64>) -> Self {
        Self { vpin, ..self }
    }

    /// Set σ per [`Horizon`] (indexed by [`Horizon::index`]).
    pub fn with_sigma(self, sigma: [Option<f64>; 3]) -> Self {
        Self { sigma, ..self }
    }

    /// Set the funding context.
    pub fn with_funding(self, funding: Option<FundingCtx>) -> Self {
        Self { funding, ..self }
    }

    /// Depth-weighted imbalance `I^(L)` (SIGNALS §3).
    pub fn depth_imbalance(&self) -> Option<f64> {
        self.depth_imbalance
    }

    /// Multi-level OFI over the configured window (SIGNALS §4.3).
    pub fn ofi(&self) -> f64 {
        self.ofi
    }

    /// Cumulative signed trade-flow `CVD` (SIGNALS §5.1).
    pub fn cvd(&self) -> f64 {
        self.cvd
    }

    /// VPIN toxicity, `None` until the bucket window fills (SIGNALS §5.3).
    pub fn vpin(&self) -> Option<f64> {
        self.vpin
    }

    /// σ at `horizon` in price units, `None` until a return is seen (SIGNALS §6).
    pub fn sigma(&self, horizon: Horizon) -> Option<f64> {
        self.sigma[horizon.index()]
    }

    /// The funding context (oracle/mark/rate), `None` until an asset-ctx arrives (SIGNALS §7).
    pub fn funding(&self) -> Option<FundingCtx> {
        self.funding
    }
}
