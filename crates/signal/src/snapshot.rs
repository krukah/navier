//! The read-only, per-tick feature view strategies and risk consume.

use base::{AssetId, MonoInstant};

use crate::features::Features;
use crate::funding::Funding;
use crate::signals::Fair;
use crate::stats::Horizon;

/// The immutable per-tick view of all computed signals, shared by every strategy and risk. It
/// borrows the substrate's [`Fair`] and [`Features`] buffers (indexed by [`AssetId`]), so it
/// costs no allocation and two reads in one tick agree. Without
/// [`with_features`](Snapshot::with_features) the derived accessors read neutral.
#[derive(Clone, Copy)]
pub struct Snapshot<'tick> {
    t: MonoInstant,
    fair: &'tick [Fair],
    feat: &'tick [Features],
}

impl<'tick> Snapshot<'tick> {
    /// The view over `fair` (indexed by `AssetId`) at tick-entry time `t`, the only clock a
    /// signal or strategy may read.
    #[must_use]
    pub fn new(fair: &'tick [Fair], t: MonoInstant) -> Self {
        Self { fair, feat: &[], t }
    }

    #[must_use]
    pub fn with_features(self, features: &'tick [Features]) -> Self {
        Self { feat: features, ..self }
    }

    #[must_use]
    pub fn t_engine(&self) -> MonoInstant {
        self.t
    }

    fn fair(&self, a: AssetId) -> Option<&Fair> {
        self.fairs().get(a.index() as usize)
    }

    const fn fairs(&self) -> &'tick [Fair] {
        self.fair
    }

    fn features(&self, a: AssetId) -> Option<&Features> {
        self.feat().get(a.index() as usize)
    }

    /// Mid `M` for `a`.
    pub fn mid(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::mid)
    }

    /// Spread `S` for `a`.
    pub fn spread(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::spread)
    }

    /// Best-level imbalance `I ∈ [0,1]` for `a`.
    pub fn imbalance(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::imbalance)
    }

    /// The analytic weighted-mid `P_wmid` for `a`.
    pub fn weighted_mid(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::microprice)
    }

    /// The microprice anchor `P_micro` for `a` (`:= P_wmid` until calibrated).
    pub fn microprice(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::microprice)
    }

    /// Whether `a` has no usable anchor (consumers fall back to `M`); unknown assets are degraded.
    pub fn is_degraded(&self, a: AssetId) -> bool {
        self.fair(a).is_none_or(Fair::degraded)
    }

    /// Depth-weighted imbalance `I^(L)` for `a`.
    pub fn imbalance_multi(&self, a: AssetId) -> Option<f64> {
        self.features(a).and_then(Features::depth_imbalance)
    }

    /// Multi-level OFI for `a` over the configured window; `0` if unavailable.
    pub fn ofi(&self, a: AssetId) -> f64 {
        self.features(a).map_or(0.0, Features::ofi)
    }

    /// Cumulative signed trade-flow `CVD` for `a`; `0` if unavailable.
    pub fn cvd(&self, a: AssetId) -> f64 {
        self.features(a).map_or(0.0, Features::cvd)
    }

    /// VPIN toxicity for `a`; `None` until the bucket window fills.
    pub fn vpin(&self, a: AssetId) -> Option<f64> {
        self.features(a).and_then(Features::vpin)
    }

    /// σ for `a` at `horizon`, in price units; `None` until a return is seen.
    #[must_use]
    pub fn sigma(&self, a: AssetId, horizon: Horizon) -> Option<f64> {
        self.features(a).and_then(|f| f.sigma(horizon))
    }

    /// The funding context for `a`; `None` until an asset-ctx arrives.
    pub fn funding(&self, a: AssetId) -> Option<Funding> {
        self.features(a).and_then(Features::funding)
    }

    const fn feat(&self) -> &'tick [Features] {
        self.feat
    }
}
