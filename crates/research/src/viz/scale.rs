//! A 1-D affine map from a data interval to a pixel interval, plus the axis tick + label
//! helpers. The one place a value becomes a coordinate — figures never touch raw pixels.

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
    pub fn new(lo: f64, hi: f64, px0: f64, px1: f64) -> Self {
        Self { lo, hi, px0, px1 }
    }

    /// Map a data value to its pixel coordinate (a degenerate data range maps to `px0`).
    pub fn at(&self, v: f64) -> f64 {
        let d = self.hi - self.lo;
        if d == 0.0 {
            self.px0
        } else {
            self.px0 + (v - self.lo) / d * (self.px1 - self.px0)
        }
    }

    /// The low end of the data range.
    pub fn lo(&self) -> f64 {
        self.lo
    }

    /// The high end of the data range.
    pub fn hi(&self) -> f64 {
        self.hi
    }
}

/// "Nice" round tick values (1/2/2.5/5 × 10ⁿ) spanning `[lo, hi]`, about `target` of them — for
/// axis gridlines and labels.
pub(crate) fn ticks(lo: f64, hi: f64, target: usize) -> Vec<f64> {
    let hi = if hi <= lo { lo + 1.0 } else { hi };
    let raw = (hi - lo) / target as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|m| m * mag)
        .find(|s| (hi - lo) / s <= target as f64)
        .unwrap_or(mag);
    let start = (lo / step).ceil() * step;
    std::iter::successors(Some(start), move |&v| Some(v + step))
        .take_while(|&v| v <= hi + step * 1e-6)
        .collect()
}

/// Format a value for an axis label: thousands-separated integers, trailing zeros trimmed.
pub(crate) fn num(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a >= 1000.0 {
        thousands(v)
    } else if a >= 1.0 {
        trim(format!("{v:.2}"))
    } else {
        trim(format!("{v:.4}"))
    }
}

/// Format seconds as `m:ss` (the time axis).
pub(crate) fn clock(v: f64) -> String {
    let s = v as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A rounded integer with thousands separators.
fn thousands(v: f64) -> String {
    let n = v.round() as i64;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Drop a trailing fractional zero-run (and a bare trailing dot) from a formatted decimal.
fn trim(s: String) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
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
        let t = ticks(0.0, 1.0, 4);
        assert!(t.contains(&0.5));
        assert!(t.iter().all(|&v| (-1e-9..=1.0 + 1e-9).contains(&v)));
    }

    #[test]
    fn num_trims_and_separates() {
        assert_eq!(num(63115.5), "63,116");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(0.0), "0");
    }
}
