//! The depth-weight policy for multi-level book features (SIGNALS §3, §10).

/// The per-level weight family for depth-weighted features (`I^(L)`, `OFI^(L)` — SIGNALS §3,
/// §4.3). A seam, not a constant: the weighting is a pluggable policy (exponential decay by
/// default, but price-distance or flat weighting are drop-ins), so the choice is deferred
/// behind this interface rather than hard-coded. `rank` is the level's distance from the
/// touch (`0` = best); weights are monotone non-increasing in `rank`.
pub trait LevelWeights {
    /// The weight applied to the level at `rank` (`0` = touch). Need not be normalized — the
    /// imbalance ratio cancels any common scale.
    fn weight(&self, rank: usize) -> f64;
}
