//! The read-only, per-tick feature view strategies and risk consume (SIGNALS §1).

use base::{AssetId, MonoInstant};

use crate::features::Features;
use crate::funding::Funding;
use crate::signals::Fair;
use crate::stats::Horizon;

/// The immutable, per-engine-tick view of all computed signals, shared by every strategy and
/// risk (SIGNALS §1). It borrows the substrate's two per-instrument buffers — the closed-form
/// [`Fair`] and the derived [`Features`] (OFI/CVD/VPIN/σ/`I^(L)`/funding) — indexed by
/// [`AssetId`], so construction is pointer-assembly, not allocation, and the view is
/// lifetime-bound to the tick. There is no `&mut` path and no interior mutability a strategy
/// can reach: two reads of the same field in the same tick return the same value.
///
/// The derived buffer is optional: [`new`](Snapshot::new) gives the closed-form-only
/// view (its derived accessors read neutral), and [`with_features`](Snapshot::with_features)
/// attaches the stateful outputs the [`Substrate`](crate::Substrate) materializes.
#[derive(Clone, Copy)]
pub struct Snapshot<'tick> {
    t: MonoInstant,
    fair: &'tick [Fair],
    feat: &'tick [Features],
}

impl<'tick> Snapshot<'tick> {
    /// Assemble the view over the substrate's `fair` buffer (indexed by `AssetId`) and the
    /// monotonic clock read at tick entry — the only time source a signal or strategy may
    /// read (SIGNALS §1, §9.1). The derived-signal buffer is empty; attach it with
    /// [`with_features`](Snapshot::with_features).
    pub fn new(fair: &'tick [Fair], t: MonoInstant) -> Self {
        Self { fair, feat: &[], t }
    }

    /// Attach the derived per-instrument signal buffer (indexed by `AssetId`).
    pub fn with_features(self, features: &'tick [Features]) -> Self {
        Self {
            feat: features,
            ..self
        }
    }

    /// The engine clock at tick entry.
    pub fn t_engine(&self) -> MonoInstant {
        self.t
    }

    /// The closed-form features for `a`, or `None` if the asset is outside the universe
    /// buffer.
    fn fair(&self, a: AssetId) -> Option<&Fair> {
        self.fair.get(a.index() as usize)
    }

    /// The derived (stateful) signals for `a`, or `None` if outside the buffer / unattached.
    fn features(&self, a: AssetId) -> Option<&Features> {
        self.feat.get(a.index() as usize)
    }

    /// Mid `M` for `a` (SIGNALS §2.1).
    pub fn mid(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::mid)
    }

    /// Spread `S` for `a` (SIGNALS §2.1).
    pub fn spread(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::spread)
    }

    /// Best-level imbalance `I ∈ [0,1]` for `a` (SIGNALS §2.1).
    pub fn imbalance(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::imbalance)
    }

    /// The analytic weighted-mid `P_wmid` for `a` (SIGNALS §2.2).
    pub fn weighted_mid(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::microprice)
    }

    /// The microprice anchor `P_micro` for `a` (SIGNALS §2.3; `:= P_wmid` until calibrated).
    pub fn microprice(&self, a: AssetId) -> Option<f64> {
        self.fair(a).and_then(Fair::microprice)
    }

    /// Whether `a` is degraded — no usable anchor, so consumers fall back to `M` (SIGNALS
    /// §2.1). An asset outside the universe buffer reads as degraded.
    pub fn is_degraded(&self, a: AssetId) -> bool {
        self.fair(a).is_none_or(Fair::degraded)
    }

    /// Depth-weighted imbalance `I^(L)` for `a` (SIGNALS §3).
    pub fn imbalance_multi(&self, a: AssetId) -> Option<f64> {
        self.features(a).and_then(Features::depth_imbalance)
    }

    /// Multi-level OFI for `a` over the configured window (SIGNALS §4.3); `0` if unavailable.
    pub fn ofi(&self, a: AssetId) -> f64 {
        self.features(a).map_or(0.0, Features::ofi)
    }

    /// Cumulative signed trade-flow `CVD` for `a` (SIGNALS §5.1); `0` if unavailable.
    pub fn cvd(&self, a: AssetId) -> f64 {
        self.features(a).map_or(0.0, Features::cvd)
    }

    /// VPIN toxicity for `a` (SIGNALS §5.3); `None` until the bucket window fills.
    pub fn vpin(&self, a: AssetId) -> Option<f64> {
        self.features(a).and_then(Features::vpin)
    }

    /// σ for `a` at `horizon`, in price units (SIGNALS §6); `None` until a return is seen.
    pub fn sigma(&self, a: AssetId, horizon: Horizon) -> Option<f64> {
        self.features(a).and_then(|f| f.sigma(horizon))
    }

    /// The funding context for `a` (SIGNALS §7); `None` until an asset-ctx arrives.
    pub fn funding(&self, a: AssetId) -> Option<Funding> {
        self.features(a).and_then(Features::funding)
    }
}
