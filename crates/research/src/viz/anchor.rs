//! Horizontal text anchoring for SVG `<text>` — a type, not a stray `"start"`/`"end"` string.

/// Horizontal text anchoring — a type, not a stray `"start"`/`"end"` string.
#[derive(Clone, Copy)]
pub enum Anchor {
    /// Anchor at the left of the text.
    Start,
    /// Centre the text on the point.
    Middle,
    /// Anchor at the right of the text.
    End,
}

impl Anchor {
    pub(super) fn svg(self) -> &'static str {
        match self {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        }
    }
}
