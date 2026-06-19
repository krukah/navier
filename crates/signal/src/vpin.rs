//! VPIN volume-clock toxicity (SIGNALS §5.3).

use std::collections::VecDeque;

use base::{Notional, Price, Qty};

use crate::cdf::Cdf;

/// VPIN (Volume-synchronized Probability of Informed Trading, Easley–López de Prado–O'Hara):
/// the volume-clock toxicity gauge (SIGNALS §5.3). The trade tape is partitioned into
/// equal-volume buckets of `V` notional; each closed bucket is split into buy/sell by bulk
/// classification `V_buy = V·Φ(ΔP/σ_ΔP)` (the [`Cdf`] seam), and
/// `VPIN = (1/n) Σ_τ |1 − 2·Φ(ΔP_τ/σ_ΔP)|` over the trailing `n` buckets — note `V` cancels in
/// the ratio, so it bounds toxicity to `[0, 1]`. A defensive trigger (rising on one-sided
/// flow), **not** a directional predictor.
///
/// `V`, `n`, and the `σ_ΔP` window are injected priors (calibrated later). The partial
/// trailing bucket is excluded until it closes; `vpin` is `None` until `n` buckets have
/// closed. Consecutive buckets are contiguous on the volume clock, so a bucket opens at the
/// price that closed the previous one.
pub struct Vpin<C> {
    bucket: f64,
    window: usize,
    cdf: C,
    open: Option<f64>,
    filled: f64,
    deltas: VecDeque<f64>,
}

impl<C> Vpin<C>
where
    C: Cdf,
{
    /// A VPIN gauge with bucket size `bucket` (notional), a `window` of `n` buckets, and the
    /// bulk-classification distribution `cdf`.
    pub fn new(bucket: Notional, window: u8, cdf: C) -> Self {
        Self {
            bucket: bucket.as_f64(),
            window: window as usize,
            cdf,
            open: None,
            filled: 0.0,
            deltas: VecDeque::new(),
        }
    }

    /// Fold one public trade into the volume clock. Volume accrues into the current bucket;
    /// each time it reaches `V` the bucket closes at the crossing trade's price (recording
    /// `ΔP = close − open`) and the next bucket opens there.
    pub fn update(&mut self, price: Price, size: Qty) {
        let close = price.as_f64();
        let mut notional = Notional::of(price, size).as_f64();
        if self.open.is_none() {
            self.open = Some(close);
        }
        while self.filled + notional >= self.bucket {
            notional -= self.bucket - self.filled;
            self.push_delta(close - self.open.unwrap());
            self.filled = 0.0;
            self.open = Some(close);
        }
        self.filled += notional;
    }

    /// `VPIN` over the trailing `n` closed buckets, or `None` until `n` have closed. `0` when
    /// the buckets show no price dispersion (`σ_ΔP = 0` ⇒ balanced).
    pub fn vpin(&self) -> Option<f64> {
        if self.deltas.len() < self.window {
            return None;
        }
        let n = self.window as f64;
        let mean = self.deltas.iter().sum::<f64>() / n;
        let var = self.deltas.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / n;
        let sigma = var.sqrt();
        if sigma == 0.0 {
            return Some(0.0);
        }
        let imbalance = self
            .deltas
            .iter()
            .map(|d| (1.0 - 2.0 * self.cdf.cdf(d / sigma)).abs())
            .sum::<f64>();
        Some(imbalance / n)
    }

    /// Re-seed after a gap/resync (SIGNALS §9.1): drop the in-progress bucket and the window;
    /// the volume clock restarts at the next trade.
    pub fn reseed(&mut self) {
        self.open = None;
        self.filled = 0.0;
        self.deltas.clear();
    }

    fn push_delta(&mut self, delta: f64) {
        if self.deltas.len() == self.window {
            self.deltas.pop_front();
        }
        self.deltas.push_back(delta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard_normal::StandardNormal;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn usd(v: f64) -> Notional {
        Notional::of(px(v), qty(1.0))
    }

    fn vpin(window: u8) -> Vpin<StandardNormal> {
        // $100 buckets.
        Vpin::new(usd(100.0), window, StandardNormal)
    }

    #[test]
    fn none_until_the_window_is_full() {
        let mut v = vpin(4);
        // Two closed buckets (open 100 → close 110, then → 100); window of 4 not yet full.
        v.update(px(100.0), qty(0.5)); // open 100, filled 50
        v.update(px(110.0), qty(1.0)); // crosses → close b1 at 110 (ΔP +10)
        v.update(px(100.0), qty(1.0)); // crosses → close b2 at 100 (ΔP −10)
        assert_eq!(v.vpin(), None);
    }

    #[test]
    fn alternating_moves_give_the_hand_checked_value() {
        // ΔP = [+10, −10, +10, −10] ⇒ σ = 10, ΔP/σ = ±1, VPIN = |1 − 2·Φ(1)| = erf(1/√2).
        let mut v = vpin(4);
        v.update(px(100.0), qty(0.5)); // open b1 = 100
        v.update(px(110.0), qty(1.0)); // close b1 @110 (+10), open b2 @110
        v.update(px(100.0), qty(1.0)); // close b2 @100 (−10), open b3 @100
        v.update(px(110.0), qty(1.0)); // close b3 @110 (+10), open b4 @110
        v.update(px(100.0), qty(1.0)); // close b4 @100 (−10)
        assert!((v.vpin().unwrap() - 0.682_689).abs() <= 1e-4);
    }

    #[test]
    fn flat_buckets_are_not_toxic() {
        // Price never moves ⇒ every ΔP = 0 ⇒ σ = 0 ⇒ VPIN = 0.
        let mut v = vpin(2);
        for _ in 0..6 {
            v.update(px(100.0), qty(1.0));
        }
        assert_eq!(v.vpin(), Some(0.0));
    }
}
