//! Signal visualizations: CVD/OFI/VPIN/microprice as SVG plus animated GIFs, read from the
//! `navier signals` CSV. Pure Rust: hand-authored SVG, `resvg` rasterizes, `gif` encodes.
//! [`Figure`] is the seam (one impl per signal); [`Signals`] is the shared columnar reader;
//! [`Scale`]/[`Panel`]/[`Canvas`] are the drawing core; [`Rasterizer`] + [`Encoder`] are the
//! swappable backends a [`Renderer`] drives.

mod anchor;
mod canvas;
mod cvd;
mod encoder;
mod figure;
mod frame;
mod gif;
mod label;
mod micro;
mod ofi;
mod panel;
mod rasterizer;
mod render;
mod resvg;
mod scale;
mod signals;
mod stat;
mod theme;
mod vpin;

#[cfg(test)]
mod tests;

pub use anchor::*;
pub use canvas::*;
pub use cvd::*;
pub use encoder::*;
pub use figure::*;
pub use frame::*;
pub use gif::*;
pub use label::*;
pub use micro::*;
pub use ofi::*;
pub use panel::*;
pub use rasterizer::*;
pub use render::*;
pub use resvg::*;
pub use scale::*;
pub use signals::*;
pub use vpin::*;
