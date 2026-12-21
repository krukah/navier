//! One rasterized animation frame — an RGBA8 pixmap. The handoff type between the
//! [`Rasterizer`](super::Rasterizer) and the [`Encoder`](super::Encoder) seams.

/// An RGBA8 image buffer of `width × height` pixels (row-major, 4 bytes/pixel).
pub struct Frame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Frame {
    /// A frame from its dimensions and an RGBA8 buffer.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self { width, height, rgba }
    }

    /// The frame width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The frame height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The RGBA8 pixel bytes.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}
