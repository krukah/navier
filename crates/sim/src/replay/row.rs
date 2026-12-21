//! One per-event feature observation: the unit the replay-parity harness compares.

use base::{AssetId, MonoInstant, Pxx};

/// The feature view after one event during replay: closed-form fair value plus stateful
/// accumulators, for one instrument at one tick. Fixed-point fields (touch, oracle, mark) compare
/// **exactly**; the `f64` features compare within `ε_sig`, which absorbs only float
/// reduction-order differences. Two replays agree iff their rows agree under [`Self::parity_eq`].
#[derive(Clone, Debug)]
pub struct FeatureRow {
    t_mono: MonoInstant,
    asset: AssetId,
    best_bid: Option<Pxx>,
    best_ask: Option<Pxx>,
    mid: Option<f64>,
    spread: Option<f64>,
    imbalance: Option<f64>,
    microprice: Option<f64>,
    depth_imbalance: Option<f64>,
    cvd: f64,
    ofi: f64,
    vpin: Option<f64>,
    sigma: [Option<f64>; 3],
    oracle: Option<Pxx>,
    mark: Option<Pxx>,
}

impl FeatureRow {
    /// A row from every feature, in field order (see the accessors for each one's meaning).
    #[must_use]
    #[allow(clippy::too_many_arguments, reason = "the row constructor takes each of its fifteen features")]
    pub fn new(
        t_mono: MonoInstant,
        asset: AssetId,
        best_bid: Option<Pxx>,
        best_ask: Option<Pxx>,
        mid: Option<f64>,
        spread: Option<f64>,
        imbalance: Option<f64>,
        microprice: Option<f64>,
        depth_imbalance: Option<f64>,
        cvd: f64,
        ofi: f64,
        vpin: Option<f64>,
        sigma: [Option<f64>; 3],
        oracle: Option<Pxx>,
        mark: Option<Pxx>,
    ) -> Self {
        Self {
            t_mono,
            asset,
            best_bid,
            best_ask,
            mid,
            spread,
            imbalance,
            microprice,
            depth_imbalance,
            cvd,
            ofi,
            vpin,
            sigma,
            oracle,
            mark,
        }
    }

    /// The event's monotonic ordering key.
    #[must_use]
    pub fn t_mono(&self) -> MonoInstant {
        self.t_mono
    }

    /// The instrument this row describes.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Best bid price (fixed-point, exact).
    #[must_use]
    pub fn best_bid(&self) -> Option<Pxx> {
        self.best_bid
    }

    /// Best ask price (fixed-point, exact).
    #[must_use]
    pub fn best_ask(&self) -> Option<Pxx> {
        self.best_ask
    }

    /// Mid `M`.
    #[must_use]
    pub fn mid(&self) -> Option<f64> {
        self.mid
    }

    /// Spread `S`.
    #[must_use]
    pub fn spread(&self) -> Option<f64> {
        self.spread
    }

    /// Best-level imbalance `I`.
    #[must_use]
    pub fn imbalance(&self) -> Option<f64> {
        self.imbalance
    }

    /// Microprice anchor `P_micro`.
    #[must_use]
    pub fn microprice(&self) -> Option<f64> {
        self.microprice
    }

    /// Depth-weighted imbalance `I^(L)`.
    #[must_use]
    pub fn depth_imbalance(&self) -> Option<f64> {
        self.depth_imbalance
    }

    /// Cumulative signed trade-flow `CVD`.
    #[must_use]
    pub fn cvd(&self) -> f64 {
        self.cvd
    }

    /// Multi-level order-flow imbalance over the harness window `OFI^(L)`.
    #[must_use]
    pub fn ofi(&self) -> f64 {
        self.ofi
    }

    /// VPIN toxicity (`None` until the bucket window fills).
    #[must_use]
    pub fn vpin(&self) -> Option<f64> {
        self.vpin
    }

    /// σ in price units per `Quote`/`Risk`/`Carry` horizon (`Horizon::index` order).
    #[must_use]
    pub fn sigma(&self) -> [Option<f64>; 3] {
        self.sigma
    }

    /// Oracle price from the latest funding context (fixed-point, exact).
    #[must_use]
    pub fn oracle(&self) -> Option<Pxx> {
        self.oracle
    }

    /// Mark price from the latest funding context (fixed-point, exact).
    #[must_use]
    pub fn mark(&self) -> Option<Pxx> {
        self.mark
    }

    /// Whether two rows are parity-equal: the ordering key and every fixed-point field match
    /// exactly, and every `f64` feature agrees within `eps` (`ε_sig`). Pass `0.0` for the
    /// bit-exact determinism gate (same code, same input ⇒ same trajectory).
    #[must_use]
    pub fn parity_eq(&self, other: &Self, eps: f64) -> bool {
        self.t_mono() == other.t_mono()
            && self.asset() == other.asset()
            && self.best_bid() == other.best_bid()
            && self.best_ask() == other.best_ask()
            && self.oracle() == other.oracle()
            && self.mark() == other.mark()
            && Self::close(self.mid(), other.mid(), eps)
            && Self::close(self.spread(), other.spread(), eps)
            && Self::close(self.imbalance(), other.imbalance(), eps)
            && Self::close(self.microprice(), other.microprice(), eps)
            && Self::close(self.depth_imbalance(), other.depth_imbalance(), eps)
            && Self::close(self.vpin(), other.vpin(), eps)
            && self
                .sigma()
                .iter()
                .zip(other.sigma().iter())
                .all(|(a, b)| Self::close(*a, *b, eps))
            && (self.cvd() - other.cvd()).abs() <= eps
            && (self.ofi() - other.ofi()).abs() <= eps
    }

    fn close(a: Option<f64>, b: Option<f64>, eps: f64) -> bool {
        match (a, b) {
            (Some(x), Some(y)) => (x - y).abs() <= eps,
            (None, None) => true,
            _ => false,
        }
    }
}
