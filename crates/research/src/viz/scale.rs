//! A 1-D affine map from a data interval to a pixel interval, plus its axis ticks. The one place
//! a value becomes a coordinate — figures never touch raw pixels.

use crate::num::Real;

/// Maps a data value in `[lo, hi]` to a pixel in `[px0, px1]`.
#[derive(Clone, Copy)]
pub struct Scale {
    lo: f64,
    hi: f64,
    px0: f64,
    px1: f64,
}

impl Scale {
    /// A scale from data range `(lo, hi)` to pixel range `(px0, px1)`.
    #[must_use]
    pub fn new(lo: f64, hi: f64, px0: f64, px1: f64) -> Self {
        Self { lo, hi, px0, px1 }
    }

    /// Map a data value to its pixel coordinate (a degenerate data range maps to `px0`).
    #[must_use]
    pub fn at(&self, v: f64) -> f64 {
        let d = self.hi() - self.lo();
        if d == 0.0 {
            self.px0()
        } else {
            self.px0() + (v - self.lo()) / d * (self.px1() - self.px0())
        }
    }

    /// "Nice" round tick values (1/2/2.5/5 × 10ⁿ) spanning the data range, about `target` of
    /// them — for axis gridlines and labels.
    #[must_use]
    pub fn ticks(&self, target: usize) -> Vec<f64> {
        let lo = self.lo();
        let hi = if self.hi() <= lo { lo + 1.0 } else { self.hi() };
        let raw = (hi - lo) / target.real();
        let mag = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0]
            .into_iter()
            .map(|m| m * mag)
            .find(|s| (hi - lo) / s <= target.real())
            .unwrap_or(mag);
        let start = (lo / step).ceil() * step;
        std::iter::successors(Some(start), move |&v| Some(v + step))
            .take_while(|&v| v <= hi + step * 1e-6)
            .collect()
    }

    const fn hi(self) -> f64 {
        self.hi
    }

    const fn lo(self) -> f64 {
        self.lo
    }

    const fn px0(self) -> f64 {
        self.px0
    }

    const fn px1(self) -> f64 {
        self.px1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_maps_endpoints_and_midpoint() {
        let s = Scale::new(0.0, 10.0, 100.0, 200.0);
        assert_eq!(s.at(0.0), 100.0);
        assert_eq!(s.at(10.0), 200.0);
        assert_eq!(s.at(5.0), 150.0);
    }

    #[test]
    fn ticks_are_round_and_in_range() {
        let t = Scale::new(0.0, 1.0, 0.0, 100.0).ticks(4);
        assert!(t.contains(&0.5));
        assert!(t.iter().all(|&v| (-1e-9..=1.0 + 1e-9).contains(&v)));
    }
}
