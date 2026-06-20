//! The read-only, per-tick feature view strategies and risk consume (SIGNALS §1).

use base::{AssetId, MonoInstant};

use crate::fair::Fair;
use crate::features::Features;
use crate::funding_ctx::FundingCtx;
use crate::horizon::Horizon;

/// The immutable, per-engine-tick view of all computed signals, shared by every strategy and
/// risk (SIGNALS §1). It borrows the substrate's two per-instrument buffers — the closed-form
/// [`Fair`] and the derived [`Features`] (OFI/CVD/VPIN/σ/`I^(L)`/funding) — indexed by
/// [`AssetId`], so construction is pointer-assembly, not allocation, and the view is
/// lifetime-bound to the tick. There is no `&mut` path and no interior mutability a strategy
/// can reach: two reads of the same field in the same tick return the same value.
///
/// The derived buffer is optional: [`new`](FeatureSnapshot::new) gives the closed-form-only
/// view (its derived accessors read neutral), and [`with_features`](FeatureSnapshot::with_features)
/// attaches the stateful outputs the [`Substrate`](crate::Substrate) materializes.
#[derive(Clone, Copy)]
pub struct FeatureSnapshot<'a> {
    fair: &'a [Fair],
    features: &'a [Features],
    t_engine: MonoInstant,
}

impl<'a> FeatureSnapshot<'a> {
    /// Assemble the view over the substrate's `fair` buffer (indexed by `AssetId`) and the
    /// monotonic clock read at tick entry — the only time source a signal or strategy may
    /// read (SIGNALS §1, §9.1). The derived-signal buffer is empty; attach it with
    /// [`with_features`](FeatureSnapshot::with_features).
    pub fn new(fair: &'a [Fair], t_engine: MonoInstant) -> Self {
        Self {
            fair,
            features: &[],
            t_engine,
        }
    }

    /// Attach the derived per-instrument signal buffer (indexed by `AssetId`).
    pub fn with_features(self, features: &'a [Features]) -> Self {
        Self { features, ..self }
    }

    /// The engine clock at tick entry.
    pub fn t_engine(&self) -> MonoInstant {
        self.t_engine
    }

    /// The closed-form features for `a`, or `None` if the asset is outside the universe
    /// buffer.
    fn fair(&self, a: AssetId) -> Option<&Fair> {
        self.fair.get(a.index() as usize)
    }

    /// The derived (stateful) signals for `a`, or `None` if outside the buffer / unattached.
    fn features(&self, a: AssetId) -> Option<&Features> {
        self.features.get(a.index() as usize)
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
        self.fair(a).and_then(Fair::weighted_mid)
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
    pub fn funding(&self, a: AssetId) -> Option<FundingCtx> {
        self.features(a).and_then(Features::funding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use book::Book;

    use base::{Level, Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    fn fairs() -> Vec<Fair> {
        // AssetId 0: a healthy two-sided book; AssetId 1: empty (degraded).
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 3.0)], &[lvl(100.5, 2.0)]);
        vec![Fair::from_book(&book), Fair::from_book(&Book::new())]
    }

    #[test]
    fn projects_features_keyed_by_asset() {
        let fairs = fairs();
        let snap = FeatureSnapshot::new(&fairs, MonoInstant::new(7));
        assert_eq!(snap.t_engine(), MonoInstant::new(7));
        assert_eq!(snap.mid(AssetId::new(0)), Some(100.25));
        assert_eq!(snap.imbalance(AssetId::new(0)), Some(0.6));
        assert_eq!(snap.microprice(AssetId::new(0)), Some(100.3));
        assert!(!snap.is_degraded(AssetId::new(0)));
    }

    #[test]
    fn degraded_and_out_of_range_assets_have_no_fair_value() {
        let fairs = fairs();
        let snap = FeatureSnapshot::new(&fairs, MonoInstant::new(0));
        // AssetId 1 is empty; AssetId 9 is outside the buffer. Both read as degraded.
        assert_eq!(snap.microprice(AssetId::new(1)), None);
        assert!(snap.is_degraded(AssetId::new(1)));
        assert_eq!(snap.mid(AssetId::new(9)), None);
        assert!(snap.is_degraded(AssetId::new(9)));
    }

    #[test]
    fn derived_signals_read_neutral_until_attached_then_project() {
        let fairs = fairs();
        let bare = FeatureSnapshot::new(&fairs, MonoInstant::new(0));
        // Closed-form-only view: derived accessors are neutral.
        assert_eq!(bare.ofi(AssetId::new(0)), 0.0);
        assert_eq!(bare.vpin(AssetId::new(0)), None);
        assert_eq!(bare.sigma(AssetId::new(0), Horizon::Quote), None);

        let features = [Features::default()
            .with_ofi(1.5)
            .with_vpin(Some(0.4))
            .with_sigma([Some(2.0), None, None])
            .with_depth_imbalance(Some(0.55))];
        let snap = FeatureSnapshot::new(&fairs, MonoInstant::new(0)).with_features(&features);
        assert_eq!(snap.ofi(AssetId::new(0)), 1.5);
        assert_eq!(snap.vpin(AssetId::new(0)), Some(0.4));
        assert_eq!(snap.sigma(AssetId::new(0), Horizon::Quote), Some(2.0));
        assert_eq!(snap.sigma(AssetId::new(0), Horizon::Risk), None);
        assert_eq!(snap.imbalance_multi(AssetId::new(0)), Some(0.55));
        // Asset 0 has features; asset 1 (no features entry) reads neutral.
        assert_eq!(snap.ofi(AssetId::new(1)), 0.0);
    }
}
