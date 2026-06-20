//! Signal visualizations — CVD/OFI/VPIN/microprice as SVG, with animated GIFs (the Rust port of
//! the retired `research/viz.py`). Reads the `navier signals` CSV (never the venue), authors SVG
//! by hand, and rasterizes animation frames with `resvg` → encodes GIF with `gif` — pure Rust, no
//! external binary.
//!
//! [`Figure`] is the seam (one impl per signal — [`Cvd`]/[`Ofi`]/[`Vpin`]/[`Micro`]); [`Signals`]
//! is the shared columnar reader; [`Scale`]/[`Panel`]/[`Canvas`] are the low-entropy drawing core;
//! [`Rasterizer`] + [`Encoder`] are the swappable backends a [`Renderer`] drives (CONVENTIONS §11).

mod canvas;
mod cvd;
mod encoder;
mod figure;
mod frame;
mod micro;
mod ofi;
mod panel;
mod rasterizer;
mod render;
mod scale;
mod signals;
mod stat;
mod theme;
mod vpin;

pub use canvas::*;
pub use cvd::*;
pub use encoder::*;
pub use figure::*;
pub use frame::*;
pub use micro::*;
pub use ofi::*;
pub use panel::*;
pub use rasterizer::*;
pub use render::*;
pub use scale::*;
pub use signals::*;
pub use vpin::*;
