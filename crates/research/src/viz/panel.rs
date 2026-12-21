//! A rectangular plotting area: a pixel box plus its x/y [`Scale`]s. Maps data to pixels and
//! draws its own frame + gridlines. Figures stack panels (price over CVD, lean over imbalance).

use super::anchor::*;
use super::canvas::*;
use super::label::*;
use super::scale::*;
use super::theme::*;

/// A pixel rectangle with x/y scales — the coordinate frame a figure plots into.
pub struct Panel {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    sx: Scale,
    sy: Scale,
}

impl Panel {
    /// A panel at pixel rect `(x, y, w, h)` spanning data `xr` (left→right) and `yr`
    /// (bottom→top, so larger data values sit higher on screen).
    #[must_use]
    pub fn new(rect: (f64, f64, f64, f64), xr: (f64, f64), yr: (f64, f64)) -> Self {
        let (x, y, w, h) = rect;
        Self {
            x,
            y,
            w,
            h,
            sx: Scale::new(xr.0, xr.1, x, x + w),
            sy: Scale::new(yr.0, yr.1, y + h, y),
        }
    }

    /// Map a data point to pixels.
    #[must_use]
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        (self.sx().at(x), self.sy().at(y))
    }

    /// The pixel y of a data-y value (baselines, markers, labels).
    #[must_use]
    pub fn y_at(&self, v: f64) -> f64 {
        self.sy().at(v)
    }

    /// Draw the frame box, gridlines at nice ticks with y-labels, and x-labels when `xfmt` is set.
    pub fn grid(&self, c: &mut Canvas, xfmt: Option<Label>, yfmt: Label) {
        c.frame_box(self.x(), self.y(), self.w(), self.h(), FRAME);
        for v in self.sy().ticks(4) {
            let py = self.sy().at(v);
            if (self.y() - 1.0..=self.y() + self.h() + 1.0).contains(&py) {
                c.line((self.x(), py), (self.x() + self.w(), py), GRID, 1.0, 1.0, None);
                c.text((self.x() - 6.0, py + 4.0), &yfmt.format(v), AXIS, 11.0, Anchor::End);
            }
        }
        for v in self.sx().ticks(6) {
            let px = self.sx().at(v);
            if (self.x() - 1.0..=self.x() + self.w() + 1.0).contains(&px) {
                c.line((px, self.y()), (px, self.y() + self.h()), GRID, 1.0, 1.0, None);
                if let Some(f) = xfmt {
                    c.text((px, self.y() + self.h() + 16.0), &f.format(v), AXIS, 11.0, Anchor::Middle);
                }
            }
        }
    }

    const fn h(&self) -> f64 {
        self.h
    }

    const fn sx(&self) -> Scale {
        self.sx
    }

    const fn sy(&self) -> Scale {
        self.sy
    }

    const fn w(&self) -> f64 {
        self.w
    }

    const fn x(&self) -> f64 {
        self.x
    }

    const fn y(&self) -> f64 {
        self.y
    }
}
