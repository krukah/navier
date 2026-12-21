//! The per-instrument derived (stateful) signal outputs the snapshot exposes.

use crate::funding::Funding;
use crate::stats::Horizon;

/// The windowed/accumulated signal values for one instrument (`I^(L)`, `OFI^(L)`, `CVD`, VPIN,
/// σ per horizon, funding), read out of the [`Substrate`](crate::Substrate) each tick.
/// `Default` is the neutral view: zero flow, `None` toxicity/σ/funding.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    imbalance: Option<f64>,
    ofi: f64,
    cvd: f64,
    vpin: Option<f64>,
    sigma: [Option<f64>; 3],
    funding: Option<Funding>,
}

impl Features {
    #[must_use]
    pub fn with_torque(self, imbalance: Option<f64>) -> Self {
        Self { imbalance, ..self }
    }

    #[must_use]
    pub fn with_ofi(self, ofi: f64) -> Self {
        Self { ofi, ..self }
    }

    #[must_use]
    pub fn with_cvd(self, cvd: f64) -> Self {
        Self { cvd, ..self }
    }

    #[must_use]
    pub fn with_vpin(self, vpin: Option<f64>) -> Self {
        Self { vpin, ..self }
    }

    #[must_use]
    pub fn with_sigma(self, sigma: [Option<f64>; 3]) -> Self {
        Self { sigma, ..self }
    }

    #[must_use]
    pub fn with_funding(self, funding: Option<Funding>) -> Self {
        Self { funding, ..self }
    }

    /// Depth-weighted imbalance `I^(L)`.
    #[must_use]
    pub fn depth_imbalance(&self) -> Option<f64> {
        self.imbalance
    }

    /// Multi-level OFI over the configured window.
    #[must_use]
    pub fn ofi(&self) -> f64 {
        self.ofi
    }

    /// Cumulative signed trade-flow `CVD`.
    #[must_use]
    pub fn cvd(&self) -> f64 {
        self.cvd
    }

    /// VPIN toxicity, `None` until the bucket window fills.
    #[must_use]
    pub fn vpin(&self) -> Option<f64> {
        self.vpin
    }

    /// σ at `horizon` in price units, `None` until a return is seen.
    #[must_use]
    pub fn sigma(&self, horizon: Horizon) -> Option<f64> {
        self.sigmas()[horizon.index()]
    }

    const fn sigmas(&self) -> [Option<f64>; 3] {
        self.sigma
    }

    /// The funding context (oracle/mark/rate), `None` until an asset-ctx arrives.
    #[must_use]
    pub fn funding(&self) -> Option<Funding> {
        self.funding
    }
}
