//! The figure seam: one impl per signal, the [`Renderer`](super::Renderer) is generic over it.

use super::signals::*;

/// A signal visualization. `draw` is reveal-parameterized so the static figure (`reveal = 1.0`)
/// and every animation frame share one coordinate frame — axes pin to the full-data extent
/// inside `draw`, never the revealed prefix (CONVENTIONS §11: the figure is the policy that
/// varies; adding a signal is one more impl).
pub trait Figure {
    /// Output basename and heading stem: `cvd` / `ofi` / `vpin` / `micro`.
    fn name(&self) -> &'static str;

    /// Render `reveal` ∈ (0, 1] of `data` to a finished SVG document.
    fn draw(&self, data: &Signals, reveal: f64) -> String;
}
