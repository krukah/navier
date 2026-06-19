//! The read-only, per-tick feature view strategies and risk consume (SIGNALS §1).

use base::{AssetId, MonoInstant};

use crate::fair::Fair;

/// The immutable, per-engine-tick view of computed fair value, shared by all strategies and
/// risk (SIGNALS §1). It borrows the substrate's per-instrument [`Fair`] buffer — indexed by
/// [`AssetId`] — so construction is pointer-assembly, not allocation, and the view is
/// lifetime-bound to the tick. There is no `&mut` path and no interior mutability a strategy
/// can reach: two reads of the same field in the same tick return the same value.
///
/// Phase-2 scope: only the closed-form fair value of SIGNALS §2. OFI, CVD, VPIN, σ, funding,
/// and lead-lag join the buffer set as their accumulators land.
#[derive(Clone, Copy)]
pub struct FeatureSnapshot<'a> {
    fair: &'a [Fair],
    t_engine: MonoInstant,
}

impl<'a> FeatureSnapshot<'a> {
    /// Assemble the view over the substrate's `fair` buffer (indexed by `AssetId`) and the
    /// monotonic clock read at tick entry — the only time source a signal or strategy may
    /// read (SIGNALS §1, §9.1).
    pub fn new(fair: &'a [Fair], t_engine: MonoInstant) -> Self {
        Self { fair, t_engine }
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
        let snap = FeatureSnapshot::new(&fairs, MonoInstant(7));
        assert_eq!(snap.t_engine(), MonoInstant(7));
        assert_eq!(snap.mid(AssetId::new(0)), Some(100.25));
        assert_eq!(snap.imbalance(AssetId::new(0)), Some(0.6));
        assert_eq!(snap.microprice(AssetId::new(0)), Some(100.3));
        assert!(!snap.is_degraded(AssetId::new(0)));
    }

    #[test]
    fn degraded_and_out_of_range_assets_have_no_fair_value() {
        let fairs = fairs();
        let snap = FeatureSnapshot::new(&fairs, MonoInstant(0));
        // AssetId 1 is empty; AssetId 9 is outside the buffer. Both read as degraded.
        assert_eq!(snap.microprice(AssetId::new(1)), None);
        assert!(snap.is_degraded(AssetId::new(1)));
        assert_eq!(snap.mid(AssetId::new(9)), None);
        assert!(snap.is_degraded(AssetId::new(9)));
    }
}
