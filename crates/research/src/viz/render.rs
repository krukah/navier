//! Drives a [`Figure`] to disk — a static SVG, and an animated file via the [`Rasterizer`] +
//! [`Encoder`] seams. Generic over both backends so they swap without touching figure code.

use std::fs;
use std::path::PathBuf;

use super::encoder::*;
use super::figure::*;
use super::gif::*;
use super::rasterizer::*;
use super::resvg::*;
use super::signals::*;
use crate::ResearchError;

/// Renders figures into a directory. Generic over the rasterizer/encoder seams; the defaults are
/// [`Resvg`] + [`Gif`].
pub struct Renderer<R = Resvg, E = Gif> {
    out: PathBuf,
    frames: u16,
    fps: u16,
    raster: R,
    enc: E,
}

impl<R, E> Renderer<R, E> {
    const fn enc(&self) -> &E {
        &self.enc
    }

    const fn fps(&self) -> u16 {
        self.fps
    }

    const fn frames(&self) -> u16 {
        self.frames
    }

    const fn out(&self) -> &PathBuf {
        &self.out
    }

    const fn raster(&self) -> &R {
        &self.raster
    }
}

impl Renderer {
    /// A renderer writing to `out` with the default backends, `frames` per animation at `fps`.
    pub fn new(out: impl Into<PathBuf>, frames: u16, fps: u16) -> Self {
        Self {
            out: out.into(),
            frames,
            fps,
            raster: Resvg::new(),
            enc: Gif,
        }
    }
}

impl<R, E> Renderer<R, E>
where
    R: Rasterizer,
    E: Encoder,
{
    /// Write the static SVG for `fig` (the full series); returns the path.
    pub fn still(&self, fig: &dyn Figure, data: &Signals) -> Result<PathBuf, ResearchError> {
        fs::create_dir_all(self.out())?;
        let path = self.out().join(format!("{}.svg", fig.name()));
        match fs::write(&path, fig.draw(data, 1.0)) {
            Ok(()) => Ok(path),
            Err(source) => Err(ResearchError::Write { path, source }),
        }
    }

    /// Rasterize the reveal sweep and encode the animation for `fig`; returns the path.
    pub fn animate(&self, fig: &dyn Figure, data: &Signals) -> Result<PathBuf, ResearchError> {
        fs::create_dir_all(self.out())?;
        let frames = Self::schedule(self.frames())
            .into_iter()
            .map(|r| self.raster().rasterize(&fig.draw(data, r)))
            .collect::<Result<Vec<_>, _>>()?;
        let path = self.out().join(format!("{}.{}", fig.name(), self.enc().ext()));
        self.enc().encode(&frames, self.fps(), &path)?;
        Ok(path)
    }

    /// Reveal fractions for `n` frames: cosine ease-in to 1.0, then a short hold so the loop settles.
    fn schedule(n: u16) -> Vec<f64> {
        let n = n.max(2);
        let mut out = (0..n)
            .map(|k| {
                let u = f64::from(k + 1) / f64::from(n);
                0.5 - 0.5 * (std::f64::consts::PI * u).cos()
            })
            .collect::<Vec<f64>>();
        out.extend(std::iter::repeat_n(1.0, usize::from((n / 12).max(4))));
        out
    }
}
