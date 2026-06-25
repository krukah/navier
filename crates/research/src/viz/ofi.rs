//! OFI → price impact (Cont–Kukanov–Stoikov): contemporaneous mid change vs net best-queue
//! flow. Per-interval `Δmid` is mostly zero, so the binned means carry the linear `β·OFI`
//! signal through the quantization; the OLS fit is reused from [`crate::Fit`].

use super::anchor::*;
use super::canvas::*;
use super::figure::*;
use super::panel::*;
use super::scale::*;
use super::signals::*;
use super::stat::*;
use super::theme::*;

/// The OFI price-impact scatter.
pub struct Ofi;

impl Figure for Ofi {
    fn name(&self) -> &'static str {
        "ofi"
    }

    fn draw(&self, d: &Signals, reveal: f64) -> String {
        let xa: Vec<f64> = (1..d.len()).map(|i| d.ofi()[i]).collect();
        let ya: Vec<f64> = (1..d.len()).map(|i| d.mid()[i] - d.mid()[i - 1]).collect();
        // Symmetric half-extent from the 1/99th percentile, falling back to 1 only when the
        // spread is degenerate (a constant column) — not a floor (axes pin to the data).
        let bound = |a: &[f64]| {
            let m = percentile(a, 1.0).abs().max(percentile(a, 99.0).abs());
            if m > 0.0 { m } else { 1.0 }
        };
        let xm = bound(&xa);
        let ym = bound(&ya);
        let cut = ((xa.len() as f64 * reveal) as usize).clamp(2, xa.len());
        let (xs, ys) = (&xa[..cut], &ya[..cut]);
        let p = Panel::new(
            (78.0, 86.0, W as f64 - 130.0, H as f64 - 150.0),
            (-xm, xm),
            (-ym, ym),
        );
        let mut c = Canvas::new(W, H);
        c.header(
            "OFI → price impact   (Cont–Kukanov–Stoikov)",
            "ΔP ≈ β·OFI + ε — each point one interval; bold = mean Δmid per OFI bin",
        );
        p.grid(&mut c, Some(num), num);
        c.line(p.at(0.0, -ym), p.at(0.0, ym), SUB, 1.0, 1.0, Some("3 3"));
        c.line(p.at(-xm, 0.0), p.at(xm, 0.0), SUB, 1.0, 1.0, Some("3 3"));
        for i in downsample(cut, 3500) {
            if (-xm..=xm).contains(&xs[i]) && (-ym..=ym).contains(&ys[i]) {
                c.dot(p.at(xs[i], ys[i]), 1.6, AXIS, 0.28);
            }
        }
        let fit = crate::Fit::ols(xs, ys);
        if let Some(b) = fit.beta() {
            let a = fit.intercept().unwrap_or(0.0);
            c.polyline(
                [p.at(-xm, a + b * -xm), p.at(xm, a + b * xm)],
                BLUE,
                2.2,
                1.0,
            );
        }
        for (x, y) in binned_mean(xs, ys, -xm, xm, 16) {
            if (-ym..=ym).contains(&y) {
                c.dot(p.at(x, y), 3.6, GOLD, 1.0);
            }
        }
        c.text(
            (92.0, 108.0),
            &format!("β = {:.3e}", fit.beta().unwrap_or(0.0)),
            BLUE,
            13.0,
            Anchor::Start,
        );
        c.text(
            (92.0, 126.0),
            &format!("R² = {:.3}", fit.r2().unwrap_or(0.0)),
            SUB,
            12.0,
            Anchor::Start,
        );
        c.text(
            (92.0, 142.0),
            &format!("N = {cut}"),
            SUB,
            12.0,
            Anchor::Start,
        );
        c.text(
            (908.0, 504.0),
            "OFI  (net best-queue flow, units)",
            SUB,
            11.0,
            Anchor::End,
        );
        c.text((20.0, 281.0), "Δmid", SUB, 11.0, Anchor::Middle);
        c.into_svg()
    }
}
