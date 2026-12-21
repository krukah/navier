//! Frames → an animation file. A pluggable backend; [`Gif`](super::Gif) is the default
//! (the `gif` crate, per-frame palette quantization). An `Mp4` encoder would slot in behind the
//! same trait once a working H.264 path is available — static SVG output skips the encoder.

use std::path::Path;

use super::frame::*;
use crate::ResearchError;

/// Encode a frame sequence to an animation file on disk.
pub trait Encoder {
    /// The output file extension (no leading dot).
    fn ext(&self) -> &'static str;

    /// Encode `frames` at `fps` frames per second to `out`.
    fn encode(&self, frames: &[Frame], fps: u16, out: &Path) -> Result<(), ResearchError>;
}
