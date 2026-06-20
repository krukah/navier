//! Frames → an animation file. A pluggable backend (CONVENTIONS §11); [`Gif`] is the default
//! (the `gif` crate, per-frame palette quantization). An `Mp4` encoder would slot in behind the
//! same trait once a working H.264 path is available — static SVG output skips the encoder.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result};

use super::frame::*;

/// Encode a frame sequence to an animation file on disk.
pub trait Encoder {
    /// The output file extension (no leading dot).
    fn ext(&self) -> &'static str;

    /// Encode `frames` at `fps` frames per second to `out`.
    fn encode(&self, frames: &[Frame], fps: u16, out: &Path) -> Result<()>;
}

/// Animated-GIF encoder (palette-quantized per frame, looping forever).
pub struct Gif;

impl Encoder for Gif {
    fn ext(&self) -> &'static str {
        "gif"
    }

    fn encode(&self, frames: &[Frame], fps: u16, out: &Path) -> Result<()> {
        let first = frames.first().context("no frames to encode")?;
        let (w, h) = (first.width() as u16, first.height() as u16);
        let delay = (100 / fps.max(1)).max(2);
        let mut file = File::create(out).with_context(|| format!("create {}", out.display()))?;
        let mut enc = gif::Encoder::new(&mut file, w, h, &[])?;
        enc.set_repeat(gif::Repeat::Infinite)?;
        for f in frames {
            let mut rgba = f.rgba().to_vec();
            let mut frame = gif::Frame::from_rgba_speed(w, h, &mut rgba, 10);
            frame.delay = delay;
            enc.write_frame(&frame)?;
        }
        Ok(())
    }
}
