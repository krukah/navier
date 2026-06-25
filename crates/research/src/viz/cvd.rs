//! CVD vs price — cumulative signed trade-flow under mid. Price holding while CVD bleeds is
//! flow not supporting price (the order-flow divergence PREDICTION reads).

use super::anchor::*;
use super::canvas::*;
use super::figure::*;
use super::panel::*;
use super::scale::*;
use super::signals::*;
use super::stat::*;
use super::theme::*;

/// The CVD-vs-price figure.
pub struct Cvd;

impl Figure for Cvd {
    fn name(&self) -> &'static str {
        "cvd"
    }

    fn draw(&self, d: &Signals, reveal: f64) -> String {
        let n = d.len();
        let cut = ((n as f64 * reveal) as usize).clamp(2, n);
        let (px, pw) = (70.0, W as f64 - 110.0);
        let (t0, t1) = (d.t()[0], d.t()[n - 1]);
        let top = Panel::new((px, 78.0, pw, 190.0), (t0, t1), range(d.mid()));
        let (clo, chi) = range(d.cvd());
        let pad = ((chi - clo) * 0.08).max(1.0);
        let bot = Panel::new((px, 300.0, pw, 180.0), (t0, t1), (clo - pad, chi + pad));
        let mut c = Canvas::new(W, H);
        c.header(
            "CVD vs price — order-flow divergence",
            "cumulative signed trade-flow (buy−sell) under mid; price up + CVD down = unsupported",
        );
        top.grid(&mut c, None, num);
        bot.grid(&mut c, Some(clock), num);
        c.text((px, 72.0), "mid", BLUE, 12.0, Anchor::Start);
        c.text((px, 294.0), "CVD", GOLD, 12.0, Anchor::Start);
        let idx: Vec<usize> = downsample(cut, 1400)
            .chain(std::iter::once(cut - 1))
            .collect();
        c.polyline(
            idx.iter().map(|&i| top.at(d.t()[i], d.mid()[i])),
            BLUE,
            1.8,
            1.0,
        );
        let zero = bot.y_at(0.0);
        c.line((px, zero), (px + pw, zero), SUB, 1.0, 1.0, Some("3 3"));
        let color = if d.cvd()[cut - 1] >= 0.0 { GREEN } else { RED };
        c.area(
            idx.iter().map(|&i| bot.at(d.t()[i], d.cvd()[i])),
            zero,
            color,
            0.16,
        );
        c.polyline(
            idx.iter().map(|&i| bot.at(d.t()[i], d.cvd()[i])),
            color,
            1.8,
            1.0,
        );
        c.dot(top.at(d.t()[cut - 1], d.mid()[cut - 1]), 3.2, BLUE, 1.0);
        c.dot(bot.at(d.t()[cut - 1], d.cvd()[cut - 1]), 3.2, color, 1.0);
        c.text((px + pw, 496.0), "time (mm:ss)", SUB, 11.0, Anchor::End);
        c.into_svg()
    }
}
