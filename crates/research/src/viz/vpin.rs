//! VPIN — order-flow toxicity over the volume clock. The lead-in is the first volume buckets
//! filling; spikes past the threshold are the defensive widen/pull trigger. Mid is overlaid
//! faintly on its own scale for context.

use super::anchor::*;
use super::canvas::*;
use super::figure::*;
use super::panel::*;
use super::scale::*;
use super::signals::*;
use super::stat::*;
use super::theme::*;

/// The VPIN toxicity figure.
pub struct Vpin;

impl Figure for Vpin {
    fn name(&self) -> &'static str {
        "vpin"
    }

    fn draw(&self, d: &Signals, reveal: f64) -> String {
        let n = d.len();
        let cut = ((n as f64 * reveal) as usize).clamp(2, n);
        let (px, pw) = (70.0, W as f64 - 110.0);
        let (t0, t1) = (d.t()[0], d.t()[n - 1]);
        let vals: Vec<f64> = d.vpin()[..cut]
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        let vhi = vals.iter().copied().reduce(f64::max).unwrap_or(0.4);
        let panel = Panel::new(
            (px, 86.0, pw, H as f64 - 170.0),
            (t0, t1),
            (0.0, vhi * 1.12),
        );
        let midp = Panel::new((px, 86.0, pw, H as f64 - 170.0), (t0, t1), range(d.mid()));
        let mut c = Canvas::new(W, H);
        c.header(
            "VPIN — order-flow toxicity (volume clock)",
            "|buy−sell| volume per equal-volume bucket; spikes = one-sided/informed flow → widen or pull",
        );
        panel.grid(&mut c, Some(clock), num);
        let thr = percentile(&vals, 80.0);
        c.line(
            (px, panel.y_at(thr)),
            (px + pw, panel.y_at(thr)),
            RED,
            1.2,
            0.7,
            Some("4 3"),
        );
        c.text(
            (px + 4.0, panel.y_at(thr) - 5.0),
            "toxic threshold",
            RED,
            11.0,
            Anchor::Start,
        );
        let idx: Vec<usize> = downsample(cut, 1400).collect();
        c.polyline(
            idx.iter().map(|&i| midp.at(d.t()[i], d.mid()[i])),
            BLUE,
            1.2,
            0.45,
        );
        let pts: Vec<(f64, f64)> = idx
            .iter()
            .filter(|&&i| d.vpin()[i].is_finite())
            .map(|&i| (d.t()[i], d.vpin()[i]))
            .collect();
        if let Some(&(lt, lv)) = pts.last() {
            c.area(
                pts.iter().map(|&(t, v)| panel.at(t, v)),
                panel.y_at(0.0),
                PINK,
                0.10,
            );
            c.polyline(pts.iter().map(|&(t, v)| panel.at(t, v)), PINK, 1.9, 1.0);
            for &(t, v) in pts.iter().filter(|&&(_, v)| v >= thr) {
                c.dot(panel.at(t, v), 2.2, RED, 0.85);
            }
            c.dot(panel.at(lt, lv), 3.4, PINK, 1.0);
        }
        c.legend(px, 74.0, &[("VPIN", PINK), ("mid (faint)", BLUE)]);
        c.text((px + pw, 484.0), "time (mm:ss)", SUB, 11.0, Anchor::End);
        c.into_svg()
    }
}
