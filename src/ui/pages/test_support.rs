//! Helpers for page tests: the shapes a frame painted.

use eframe::egui::epaint::{Shape, TextShape};
use eframe::egui::{Color32, Rect};

pub fn rects(shapes: &[Shape]) -> Vec<eframe::egui::epaint::RectShape> {
    fn walk(s: &Shape, out: &mut Vec<eframe::egui::epaint::RectShape>) {
        match s {
            Shape::Rect(r) => out.push(r.clone()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(s, &mut out));
    out
}

/// A wrapped galley's text as written: the line breaks put back as the spaces they
/// replaced (none after a hyphen).
pub fn unwrapped(text: &str) -> String {
    text.replace("-\n", "-").replace('\n', " ")
}

pub fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
    fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
        match s {
            Shape::Text(t) => out.push((
                unwrapped(t.galley.text()),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(s, &mut out));
    out
}

pub fn text(shapes: &[Shape], label: &str) -> Rect {
    texts(shapes)
        .into_iter()
        .find(|t| t.0 == label)
        .map(|t| t.1)
        .unwrap_or_else(|| panic!("no {label}"))
}

pub fn assert_near(actual: &[f32], expected: &[f32], tolerance: f32) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() <= tolerance, "{actual:?} vs {expected:?}");
    }
}

/// The color a text shape is painted in: its first glyph's, since a faded layer recolors
/// the mesh and not the galley's sections, at the shape's opacity.
pub fn painted(t: &TextShape) -> Color32 {
    let glyph = t.galley.rows.first().and_then(|row| {
        let v = &row.row.visuals;
        v.mesh.vertices.get(v.glyph_vertex_range.start)
    });
    t.override_text_color
        .unwrap_or_else(|| {
            glyph
                .map(|v| v.color)
                .filter(|c| *c != Color32::PLACEHOLDER)
                .unwrap_or(t.fallback_color)
        })
        .gamma_multiply(t.opacity_factor)
}

/// The colors the texts reading `label` are painted in.
pub fn colors_of(shapes: &[Shape], label: &str) -> Vec<Color32> {
    fn walk(s: &Shape, label: &str, out: &mut Vec<Color32>) {
        match s {
            Shape::Text(t) if t.galley.text() == label => out.push(painted(t)),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, label, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(s, label, &mut out));
    out
}
