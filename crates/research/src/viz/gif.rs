//! The default [`Encoder`]: the `gif` crate, per-frame palette quantization. An `Mp4` encoder
//! would slot in behind the same trait once a working H.264 path is available.

use std::fs::File;
use std::path::Path;

use super::encoder::*;
use super::frame::*;
use crate::ResearchError;

/// Animated-GIF encoder (palette-quantized per frame, looping forever).
pub struct Gif;

impl Encoder for Gif {
    fn ext(&self) -> &'static str {
        "gif"
    }

    fn encode(&self, frames: &[Frame], fps: u16, out: &Path) -> Result<(), ResearchError> {
        let first = frames.first().ok_or(ResearchError::NoFrames)?;
        let (fw, fh) = (first.width(), first.height());
        let (Ok(w), Ok(h)) = (u16::try_from(fw), u16::try_from(fh)) else {
            return Err(ResearchError::FrameTooLarge(fw, fh));
        };
        let delay = (100 / fps.max(1)).max(2);
        let mut file = File::create(out).map_err(|source| ResearchError::Write {
            path: out.to_path_buf(),
            source,
        })?;
        let mut enc = ::gif::Encoder::new(&mut file, w, h, &[])?;
        enc.set_repeat(::gif::Repeat::Infinite)?;
        for f in frames {
            let mut rgba = f.rgba().to_vec();
            let mut frame = ::gif::Frame::from_rgba_speed(w, h, &mut rgba, 10);
            frame.delay = delay;
            enc.write_frame(&frame)?;
        }
        Ok(())
    }
}
