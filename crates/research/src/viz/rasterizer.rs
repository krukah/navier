//! SVG → RGBA pixels. A pluggable backend; [`Resvg`](super::Resvg) is pure Rust (usvg +
//! tiny-skia) so there is no external binary to break — the lesson of the dead system `ffmpeg`.

use super::frame::*;
use crate::ResearchError;

/// Rasterize an SVG document to an RGBA [`Frame`] at the SVG's intrinsic size.
pub trait Rasterizer {
    /// Render `svg` to pixels.
    fn rasterize(&self, svg: &str) -> Result<Frame, ResearchError>;
}
