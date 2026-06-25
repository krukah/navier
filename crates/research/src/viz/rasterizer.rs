//! SVG → RGBA pixels. A pluggable backend (CONVENTIONS §11); [`Resvg`] is pure Rust (usvg +
//! tiny-skia) so there is no external binary to break — the lesson of the dead system `ffmpeg`.

use anyhow::Result;

use super::frame::*;

/// Rasterize an SVG document to an RGBA [`Frame`] at the SVG's intrinsic size.
pub trait Rasterizer {
    /// Render `svg` to pixels.
    fn rasterize(&self, svg: &str) -> Result<Frame>;
}
