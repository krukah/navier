//! Drives a [`Figure`] to disk — a static SVG, and an animated file via the [`Rasterizer`] +
//! [`Encoder`] seams. Generic over both backends so they swap without touching figure code.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};

use super::encoder::*;
use super::figure::*;
use super::gif::*;
use super::rasterizer::*;
use super::resvg::*;
use super::signals::*;

/// Renders figures into a directory. Generic over the rasterizer/encoder seams; the defaults are
/// [`Resvg`] + [`Gif`].
pub struct Renderer<R = Resvg, E = Gif> {
    out: PathBuf,
    frames: u16,
    fps: u16,
    raster: R,
    enc: E,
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
    pub fn still(&self, fig: &dyn Figure, data: &Signals) -> Result<PathBuf> {
        fs::create_dir_all(&self.out)?;
        let path = self.out.join(format!("{}.svg", fig.name()));
        fs::write(&path, fig.draw(data, 1.0))
            .with_context(|| format!("write {}", path.display()))?;
        Ok(path)
    }

    /// Rasterize the reveal sweep and encode the animation for `fig`; returns the path.
    pub fn animate(&self, fig: &dyn Figure, data: &Signals) -> Result<PathBuf> {
        fs::create_dir_all(&self.out)?;
        let frames = schedule(self.frames)
            .into_iter()
            .map(|r| self.raster.rasterize(&fig.draw(data, r)))
            .collect::<Result<Vec<_>>>()?;
        let path = self.out.join(format!("{}.{}", fig.name(), self.enc.ext()));
        self.enc.encode(&frames, self.fps, &path)?;
        Ok(path)
    }
}

/// Writes both outputs for `fig` and reports the paths.
pub fn render(
    r: &Renderer,
    fig: &dyn Figure,
    data: &Signals,
    still: bool,
    animate: bool,
) -> Result<()> {
    if still {
        println!("  still    {}", r.still(fig, data)?.display());
    }
    if animate {
        println!("  animated {}", r.animate(fig, data)?.display());
    }
    Ok(())
}

/// Reveal fractions for `n` frames: cosine ease-in to 1.0, then a short hold so the loop settles.
fn schedule(n: u16) -> Vec<f64> {
    let n = n.max(2);
    let mut out: Vec<f64> = (0..n)
        .map(|k| {
            let u = (k + 1) as f64 / n as f64;
            0.5 - 0.5 * (std::f64::consts::PI * u).cos()
        })
        .collect();
    out.extend(std::iter::repeat_n(1.0, (n / 12).max(4) as usize));
    out
}
