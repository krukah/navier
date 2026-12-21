//! VPIN volume-clock toxicity.

use std::collections::VecDeque;

use base::{Notional, Pxx, Qty};

use crate::stats::CDF;

/// VPIN, the volume-clock toxicity gauge: trades fill equal-notional buckets of `V`, each split
/// by bulk classification through the [`CDF`] seam, and `VPIN = (1/n) Σ |1 − 2·Φ(ΔP_τ/σ_ΔP)|`
/// over the last `n` closed buckets, bounded to `[0, 1]`. A defensive trigger, not a directional
/// predictor. `V` and `n` are injected; `None` until `n` buckets close, and each bucket opens at
/// the price that closed the previous one.
pub struct Vpin<C> {
    bucket: f64,
    window: u8,
    cdf: C,
    open: Option<f64>,
    filled: f64,
    deltas: VecDeque<f64>,
}

impl<C> Vpin<C>
where
    C: CDF,
{
    /// A VPIN gauge with bucket size `bucket` (notional), a `window` of `n` buckets, and the
    /// bulk-classification distribution `cdf`.
    pub fn new(bucket: Notional, window: u8, cdf: C) -> Self {
        Self {
            bucket: bucket.as_f64(),
            window,
            cdf,
            open: None,
            filled: 0.0,
            deltas: VecDeque::new(),
        }
    }

    /// Fold one public trade into the volume clock. Volume accrues into the current bucket;
    /// each time it reaches `V` the bucket closes at the crossing trade's price (recording
    /// `ΔP = close − open`) and the next bucket opens there.
    pub fn update(&mut self, price: Pxx, size: Qty) {
        let close = price.as_f64();
        let mut notional = Notional::of(price, size).as_f64();
        if self.open().is_none() {
            *self.open_mut() = Some(close);
        }
        while self.filled() + notional >= self.bucket() {
            notional -= self.bucket() - self.filled();
            self.push_delta(close - self.open().unwrap());
            *self.filled_mut() = 0.0;
            *self.open_mut() = Some(close);
        }
        *self.filled_mut() += notional;
    }

    /// `VPIN` over the trailing `n` closed buckets, or `None` until `n` have closed. `0` when
    /// the buckets show no price dispersion (`σ_ΔP = 0` ⇒ balanced).
    pub fn vpin(&self) -> Option<f64> {
        if self.deltas().len() < usize::from(self.window()) {
            return None;
        }
        let n = f64::from(self.window());
        let mean = self.deltas().iter().sum::<f64>() / n;
        let var = self.deltas().iter().map(|d| (d - mean).powi(2)).sum::<f64>() / n;
        let sigma = var.sqrt();
        if sigma == 0.0 {
            return Some(0.0);
        }
        let imbalance = self
            .deltas()
            .iter()
            .map(|d| (1.0 - 2.0 * self.cdf().cdf(d / sigma)).abs())
            .sum::<f64>();
        Some(imbalance / n)
    }

    /// Re-seed after a gap/resync: drop the in-progress bucket and the window;
    /// the volume clock restarts at the next trade.
    pub fn reseed(&mut self) {
        *self.open_mut() = None;
        *self.filled_mut() = 0.0;
        self.deltas_mut().clear();
    }

    fn push_delta(&mut self, delta: f64) {
        if self.deltas().len() == usize::from(self.window()) {
            self.deltas_mut().pop_front();
        }
        self.deltas_mut().push_back(delta);
    }

    const fn bucket(&self) -> f64 {
        self.bucket
    }

    const fn cdf(&self) -> &C {
        &self.cdf
    }

    const fn deltas(&self) -> &VecDeque<f64> {
        &self.deltas
    }

    fn deltas_mut(&mut self) -> &mut VecDeque<f64> {
        &mut self.deltas
    }

    const fn filled(&self) -> f64 {
        self.filled
    }

    fn filled_mut(&mut self) -> &mut f64 {
        &mut self.filled
    }

    const fn open(&self) -> Option<f64> {
        self.open
    }

    fn open_mut(&mut self) -> &mut Option<f64> {
        &mut self.open
    }

    const fn window(&self) -> u8 {
        self.window
    }
}
