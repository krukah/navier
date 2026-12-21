//! The default [`Rasterizer`]: pure Rust (usvg + tiny-skia) so there is no external binary to
//! break — the lesson of the dead system `ffmpeg`.

use resvg::{tiny_skia, usvg};

use super::frame::*;
use super::rasterizer::*;
use crate::ResearchError;

/// Pure-Rust rasterizer (usvg + resvg + tiny-skia) with system fonts loaded once for `<text>`.
pub struct Resvg {
    opt: usvg::Options<'static>,
}

impl Resvg {
    /// A rasterizer with the system font database loaded.
    #[must_use]
    pub fn new() -> Self {
        let mut opt = usvg::Options::default();
        opt.fontdb_mut().load_system_fonts();
        Self { opt }
    }

    const fn opt(&self) -> &usvg::Options<'static> {
        &self.opt
    }
}

impl Default for Resvg {
    fn default() -> Self {
        Self::new()
    }
}

impl Rasterizer for Resvg {
    fn rasterize(&self, svg: &str) -> Result<Frame, ResearchError> {
        let tree = usvg::Tree::from_str(svg, self.opt())?;
        let size = tree.size().to_int_size();
        let (w, h) = (size.width(), size.height());
        let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or(ResearchError::Pixmap(w, h))?;
        resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
        Ok(Frame::new(w, h, pixmap.data().to_vec()))
    }
}
