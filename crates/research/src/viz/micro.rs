//! Microprice − mid = g(I, S) — the imbalance lean. At BTC's price the gap (≤ half-spread) is
//! invisible beside a dollar move, so we plot the lean itself against imbalance: I above ½
//! (bid-heavy) ⇒ g > 0, the anchor leans toward the likely next move. The window is the segment
//! with the richest imbalance swing; the y-axis is clipped to the bulk so spikes don't flatten it.

use super::anchor::*;
use super::canvas::*;
use super::figure::*;
use super::label::*;
use super::panel::*;
use super::signals::*;
use super::stat::*;
use super::theme::*;
use crate::num::{Real, Whole};

/// The microprice-lean figure.
pub struct Micro;

impl Micro {
    /// The `width`-sample window with the richest imbalance swing — imbalance is the driver, so this
    /// surfaces the cleanest g-tracks-I segment rather than a spread spike.
    fn window(d: &Signals, width: usize) -> (usize, usize) {
        if d.len() <= width {
            return (0, d.len());
        }
        let imb = d.imb();
        let step = (width / 10).max(1);
        let var = |start: usize| {
            let seg = &imb[start..start + width];
            let finite = seg.iter().copied().filter(|&v| v.is_finite()).collect::<Vec<f64>>();
            if finite.is_empty() {
                return 0.0;
            }
            let mean = finite.iter().sum::<f64>() / finite.len().real();
            finite.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
        };
        let start = (0..=d.len() - width)
            .step_by(step)
            .max_by(|&a, &b| var(a).total_cmp(&var(b)))
            .unwrap_or(0);
        (start, start + width)
    }
}

impl Figure for Micro {
    fn name(&self) -> &'static str {
        "micro"
    }

    fn draw(&self, d: &Signals, reveal: f64) -> String {
        let (lo, hi) = Self::window(d, 600.min(d.len()));
        let span = hi - lo;
        let cut = lo + (span.real() * reveal).index().clamp(2, span);
        let (px, pw) = (78.0, f64::from(W) - 120.0);
        let g = (lo..hi).map(|i| d.micro()[i] - d.mid()[i]).collect::<Vec<f64>>();
        let m = g.percentile(2.0).abs().max(g.percentile(98.0).abs()).max(1e-3);
        let pad = 2.0 * m * 0.18;
        let gbox = Panel::new((px, 90.0, pw, 296.0), (d.t()[lo], d.t()[hi - 1]), (-m - pad, m + pad));
        let imb = Panel::new((px, 412.0, pw, 84.0), (d.t()[lo], d.t()[hi - 1]), (0.0, 1.0));
        let mut c = Canvas::new(W, H);
        c.header(
            "Microprice − mid = g(I, S) — the imbalance lean",
            "the anchor's offset from mid (price units); tracks imbalance I off ½, the side the book leans",
        );
        gbox.grid(&mut c, None, Label::Num);
        imb.grid(&mut c, Some(Label::Clock), Label::Num);
        c.text((px, 84.0), "microprice − mid", PURPLE, 12.0, Anchor::Start);
        c.text((px, 406.0), "imbalance  I = V_bid / (V_bid + V_ask)", GREEN, 11.0, Anchor::Start);
        let step = ((cut - lo) / 1200).max(1);
        let sel = (lo..cut)
            .step_by(step)
            .chain(std::iter::once(cut - 1))
            .collect::<Vec<usize>>();
        let zero = gbox.y_at(0.0);
        c.line((px, zero), (px + pw, zero), SUB, 1.0, 1.0, Some("3 3"));
        c.text((px - 6.0, zero + 4.0), "0", AXIS, 11.0, Anchor::End);
        c.area(sel.iter().map(|&i| gbox.at(d.t()[i], d.micro()[i] - d.mid()[i])), zero, PURPLE, 0.16);
        c.polyline(sel.iter().map(|&i| gbox.at(d.t()[i], d.micro()[i] - d.mid()[i])), PURPLE, 1.9, 1.0);
        let half = imb.y_at(0.5);
        c.line((px, half), (px + pw, half), SUB, 1.0, 1.0, Some("3 3"));
        c.text((px - 6.0, half + 4.0), "½", AXIS, 11.0, Anchor::End);
        c.area(sel.iter().map(|&i| imb.at(d.t()[i], d.imb()[i])), half, GREEN, 0.14);
        c.polyline(sel.iter().map(|&i| imb.at(d.t()[i], d.imb()[i])), GREEN, 1.5, 1.0);
        c.dot(gbox.at(d.t()[cut - 1], d.micro()[cut - 1] - d.mid()[cut - 1]), 3.4, PURPLE, 1.0);
        c.dot(imb.at(d.t()[cut - 1], d.imb()[cut - 1]), 3.0, GREEN, 1.0);
        c.text((px + pw, 512.0), "time (mm:ss)", SUB, 11.0, Anchor::End);
        c.into_svg()
    }
}
