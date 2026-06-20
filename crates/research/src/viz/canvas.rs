//! The SVG document under construction — the only SVG-emitting code in the crate. Primitives
//! take pixel coordinates (figures map data through a [`Panel`](super::Panel) first) and chain
//! on `&mut self`; `into_svg` closes the document.

use std::fmt::Write;

use super::theme::*;

/// Figure pixel dimensions (even, GIF/MP4-friendly). The rasterizer reads the size back from the
/// SVG, so this lives only where figures build their canvas.
pub const W: u32 = 960;
/// Figure pixel height.
pub const H: u32 = 540;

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
    fn svg(self) -> &'static str {
        match self {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        }
    }
}

/// A fixed-size SVG canvas accumulating elements into a body buffer.
pub struct Canvas {
    w: u32,
    h: u32,
    body: String,
}

impl Canvas {
    /// An empty canvas of `w × h` pixels on the themed background.
    pub fn new(w: u32, h: u32) -> Self {
        let mut body = String::new();
        let _ = write!(body, r##"<rect width="{w}" height="{h}" fill="{BG}"/>"##);
        Self { w, h, body }
    }

    /// The figure title (bold) and subtitle, top-left.
    pub fn header(&mut self, title: &str, sub: &str) -> &mut Self {
        let _ = write!(
            self.body,
            r#"<text x="40" y="34" fill="{TITLE}" font-size="18" font-family="{FONT}" font-weight="bold">{}</text>"#,
            esc(title)
        );
        self.text((40.0, 54.0), sub, SUB, 12.0, Anchor::Start)
    }

    /// A straight line between two pixel points, optionally dashed.
    pub fn line(
        &mut self,
        a: (f64, f64),
        b: (f64, f64),
        color: &str,
        width: f64,
        opacity: f64,
        dash: Option<&str>,
    ) -> &mut Self {
        let dash = dash
            .map(|d| format!(r#" stroke-dasharray="{d}""#))
            .unwrap_or_default();
        let _ = write!(
            self.body,
            r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{color}" stroke-width="{width}" opacity="{opacity}"{dash}/>"#,
            a.0, a.1, b.0, b.1
        );
        self
    }

    /// An unfilled rectangle outline (a panel frame).
    pub fn frame_box(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) -> &mut Self {
        let _ = write!(
            self.body,
            r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="none" stroke="{color}"/>"#
        );
        self
    }

    /// A polyline through pixel points.
    pub fn polyline(
        &mut self,
        pts: impl IntoIterator<Item = (f64, f64)>,
        color: &str,
        width: f64,
        opacity: f64,
    ) -> &mut Self {
        let _ = write!(
            self.body,
            r#"<polyline fill="none" stroke="{color}" stroke-width="{width}" opacity="{opacity}" stroke-linejoin="round" points="{}"/>"#,
            points(pts)
        );
        self
    }

    /// A filled area between a polyline and a horizontal pixel baseline.
    pub fn area(
        &mut self,
        pts: impl IntoIterator<Item = (f64, f64)>,
        base: f64,
        color: &str,
        opacity: f64,
    ) -> &mut Self {
        let pts: Vec<(f64, f64)> = pts.into_iter().collect();
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            return self;
        };
        let mut poly = format!("{:.1},{:.1} ", first.0, base);
        poly.push_str(&points(pts.iter().copied()));
        let _ = write!(poly, " {:.1},{:.1}", last.0, base);
        let _ = write!(
            self.body,
            r#"<polygon fill="{color}" opacity="{opacity}" points="{poly}"/>"#
        );
        self
    }

    /// A filled circle (a series-endpoint marker or scatter point).
    pub fn dot(&mut self, c: (f64, f64), r: f64, color: &str, opacity: f64) -> &mut Self {
        let _ = write!(
            self.body,
            r#"<circle cx="{:.1}" cy="{:.1}" r="{r:.1}" fill="{color}" opacity="{opacity}"/>"#,
            c.0, c.1
        );
        self
    }

    /// A text label at a pixel anchor.
    pub fn text(
        &mut self,
        at: (f64, f64),
        s: &str,
        color: &str,
        size: f64,
        anchor: Anchor,
    ) -> &mut Self {
        let _ = write!(
            self.body,
            r#"<text x="{:.1}" y="{:.1}" fill="{color}" font-size="{size}" font-family="{FONT}" text-anchor="{}">{}</text>"#,
            at.0,
            at.1,
            anchor.svg(),
            esc(s)
        );
        self
    }

    /// A small swatch+label legend laid out left-to-right from `(x, y)`.
    pub fn legend(&mut self, x: f64, y: f64, items: &[(&str, &str)]) -> &mut Self {
        let mut cx = x;
        for (label, color) in items {
            let _ = write!(
                self.body,
                r#"<rect x="{cx:.1}" y="{:.1}" width="14" height="3" rx="1.5" fill="{color}"/>"#,
                y - 9.0
            );
            self.text((cx + 20.0, y), label, SUB, 12.0, Anchor::Start);
            cx += 28.0 + label.len() as f64 * 7.4;
        }
        self
    }

    /// Close the document and return the SVG string.
    pub fn into_svg(self) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">{}</svg>"#,
            self.w, self.h, self.w, self.h, self.body
        )
    }
}

/// Format pixel points as an SVG `points="x,y x,y …"` list.
fn points(pts: impl IntoIterator<Item = (f64, f64)>) -> String {
    pts.into_iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// XML-escape text content.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
