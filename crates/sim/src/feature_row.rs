//! One per-event feature observation — the unit the replay-parity harness compares (RESEARCH §4).

use base::{AssetId, MonoInstant, Price};

/// The feature view captured after one event during replay: the closed-form fair value plus
/// the stateful accumulators, for one instrument at one tick. It is the comparison unit of the
/// parity harness — two replays (or live vs sim) agree iff their row sequences agree under
/// [`FeatureRow::parity_eq`].
///
/// Parity follows SIGNALS §9.1: quantities that reach an intent are `base` fixed-point and
/// compared **exactly** (`best_bid`/`best_ask`/`oracle`/`mark`); the intermediate `f64`
/// features (mid, spread, imbalance, microprice, `I^(L)`, OFI, CVD, VPIN, σ) are compared
/// within the per-signal tolerance `ε_sig`, which absorbs only float reduction-order differences.
#[derive(Clone, Debug)]
pub struct FeatureRow {
    /// The event's monotonic ordering key.
    pub t_mono: MonoInstant,
    /// The instrument this row describes.
    pub asset: AssetId,
    /// Best bid price (fixed-point, exact).
    pub best_bid: Option<Price>,
    /// Best ask price (fixed-point, exact).
    pub best_ask: Option<Price>,
    /// Mid `M`.
    pub mid: Option<f64>,
    /// Spread `S`.
    pub spread: Option<f64>,
    /// Best-level imbalance `I`.
    pub imbalance: Option<f64>,
    /// Microprice anchor `P_micro`.
    pub microprice: Option<f64>,
    /// Depth-weighted imbalance `I^(L)`.
    pub depth_imbalance: Option<f64>,
    /// Cumulative signed trade-flow `CVD`.
    pub cvd: f64,
    /// Multi-level order-flow imbalance over the harness window `OFI^(L)`.
    pub ofi: f64,
    /// VPIN toxicity (`None` until the bucket window fills).
    pub vpin: Option<f64>,
    /// σ in price units per `Quote`/`Risk`/`Carry` horizon (`Horizon::index` order).
    pub sigma: [Option<f64>; 3],
    /// Oracle price from the latest funding context (fixed-point, exact).
    pub oracle: Option<Price>,
    /// Mark price from the latest funding context (fixed-point, exact).
    pub mark: Option<Price>,
}

fn close(a: Option<f64>, b: Option<f64>, eps: f64) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => (x - y).abs() <= eps,
        (None, None) => true,
        _ => false,
    }
}

impl FeatureRow {
    /// Whether two rows are parity-equal: the ordering key and every fixed-point field match
    /// exactly, and every `f64` feature agrees within `eps` (`ε_sig`). Pass `0.0` for the
    /// bit-exact determinism gate (same code, same input ⇒ same trajectory).
    pub fn parity_eq(&self, other: &Self, eps: f64) -> bool {
        self.t_mono == other.t_mono
            && self.asset == other.asset
            && self.best_bid == other.best_bid
            && self.best_ask == other.best_ask
            && self.oracle == other.oracle
            && self.mark == other.mark
            && close(self.mid, other.mid, eps)
            && close(self.spread, other.spread, eps)
            && close(self.imbalance, other.imbalance, eps)
            && close(self.microprice, other.microprice, eps)
            && close(self.depth_imbalance, other.depth_imbalance, eps)
            && close(self.vpin, other.vpin, eps)
            && self
                .sigma
                .iter()
                .zip(&other.sigma)
                .all(|(a, b)| close(*a, *b, eps))
            && (self.cvd - other.cvd).abs() <= eps
            && (self.ofi - other.ofi).abs() <= eps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> FeatureRow {
        FeatureRow {
            t_mono: MonoInstant::new(1),
            asset: AssetId::new(0),
            best_bid: Some(Price::from_mantissa(100)),
            best_ask: Some(Price::from_mantissa(101)),
            mid: Some(100.5),
            spread: Some(1.0),
            imbalance: Some(0.6),
            microprice: Some(100.3),
            depth_imbalance: Some(0.58),
            cvd: 4.0,
            ofi: -1.0,
            vpin: Some(0.4),
            sigma: [Some(1.2), None, None],
            oracle: Some(Price::from_mantissa(100)),
            mark: Some(Price::from_mantissa(101)),
        }
    }

    #[test]
    fn identical_rows_are_parity_equal_exactly() {
        assert!(row().parity_eq(&row(), 0.0));
    }

    #[test]
    fn float_drift_within_epsilon_passes_but_fixed_point_must_match() {
        let mut drifted = row();
        drifted.microprice = Some(100.3 + 1e-10);
        assert!(row().parity_eq(&drifted, 1e-9)); // within ε_sig
        assert!(!row().parity_eq(&drifted, 0.0)); // not bit-exact

        let mut moved = row();
        moved.best_bid = Some(Price::from_mantissa(99)); // a fixed-point field differs
        assert!(!row().parity_eq(&moved, 1.0)); // no tolerance for fixed-point
    }
}
