//! SVG → RGBA pixels. A pluggable backend (CONVENTIONS §11); [`Resvg`] is pure Rust (usvg +
//! tiny-skia) so there is no external binary to break — the lesson of the dead system `ffmpeg`.

use anyhow::{Result, anyhow};
use resvg::{tiny_skia, usvg};

use super::frame::*;

/// Rasterize an SVG document to an RGBA [`Frame`] at the SVG's intrinsic size.
pub trait Rasterizer {
    /// Render `svg` to pixels.
    fn rasterize(&self, svg: &str) -> Result<Frame>;
}

/// Pure-Rust rasterizer (usvg + resvg + tiny-skia) with system fonts loaded once for `<text>`.
pub struct Resvg {
    opt: usvg::Options<'static>,
}

impl Resvg {
    /// A rasterizer with the system font database loaded.
    pub fn new() -> Self {
        let mut opt = usvg::Options::default();
        opt.fontdb_mut().load_system_fonts();
        Self { opt }
    }
}

impl Default for Resvg {
    fn default() -> Self {
        Self::new()
    }
}

impl Rasterizer for Resvg {
    fn rasterize(&self, svg: &str) -> Result<Frame> {
        let tree = usvg::Tree::from_str(svg, &self.opt).map_err(|e| anyhow!("svg parse: {e}"))?;
        let size = tree.size().to_int_size();
        let (w, h) = (size.width(), size.height());
        let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or_else(|| anyhow!("pixmap {w}x{h}"))?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        Ok(Frame::new(w, h, pixmap.data().to_vec()))
    }
}
