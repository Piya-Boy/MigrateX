//! Outline icons (`DESIGN.md` §2: Lucide Outline), ported from `design/mockups/Icon.dc.html`.
//!
//! The mockup draws each icon as SVG paths in a 24×24 view box with `stroke-width` 1.9,
//! round caps, round joins, no fill, and `currentColor`. This module parses the same path
//! data, flattens curves and arcs to polylines once, and strokes them with egui.
//!
//! Approximation: egui strokes have no round joins, so caps are drawn as round dots at the
//! ends of open subpaths and joins stay egui's default.

mod paths;

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2};

pub use paths::Icon;

/// Side of the square view box the path data is drawn in.
const VIEW_BOX: f32 = 24.0;
/// The mockup's default `stroke-width`, in view-box units.
const STROKE_WIDTH: f32 = 1.9;
/// Line segments per Bézier curve.
const CURVE_SEGMENTS: usize = 8;
/// Largest angle covered by one line segment of an arc.
const ARC_STEP: f32 = PI / 12.0;

/// Allocates a `size`×`size` square and draws `icon` in the current text color,
/// like the mockup's `currentColor`.
pub fn icon(ui: &mut Ui, icon: Icon, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, ui.visuals().text_color());
    }
    response
}

/// Draws `icon` scaled to fill `rect`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / VIEW_BOX;
    let stroke = Stroke::new(STROKE_WIDTH * scale, color);
    let to_screen = |p: Pos2| rect.min + p.to_vec2() * scale;
    for subpath in outline(icon) {
        let points: Vec<Pos2> = subpath.points.iter().map(|p| to_screen(*p)).collect();
        if subpath.closed {
            painter.add(Shape::closed_line(points, stroke));
            continue;
        }
        if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
            painter.add(Shape::line(points, stroke));
            for end in [first, last] {
                painter.add(Shape::circle_filled(end, stroke.width / 2.0, color));
            }
        }
    }
}

/// One continuous run of points in view-box units.
#[derive(Debug, PartialEq)]
struct Subpath {
    points: Vec<Pos2>,
    closed: bool,
}

/// Flattened subpaths of `icon`, parsed on first use.
fn outline(icon: Icon) -> &'static [Subpath] {
    static CACHE: OnceLock<Vec<Vec<Subpath>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        Icon::ALL
            .iter()
            .map(|icon| {
                icon.paths()
                    .iter()
                    // Path data is fixed at compile time and tested to parse; a failure
                    // draws nothing rather than crashing the UI.
                    .flat_map(|d| parse(d).unwrap_or_default())
                    .collect()
            })
            .collect()
    });
    &cache[icon as usize]
}

/// Error in SVG path data: the byte offset where parsing stopped.
#[derive(Debug, PartialEq)]
struct ParseError(usize);

/// Parses SVG path data into polylines. Supports the commands the icons use:
/// `M L H V C S A Z`, absolute and relative. Others are an error.
fn parse(d: &str) -> Result<Vec<Subpath>, ParseError> {
    let mut lexer = Lexer {
        s: d.as_bytes(),
        i: 0,
    };
    let mut out: Vec<Subpath> = Vec::new();
    let mut current: Option<Subpath> = None;
    let mut pen = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    // Second control point of the previous cubic curve, reflected by S.
    let mut last_cubic: Option<Pos2> = None;
    let mut command: Option<u8> = None;

    loop {
        lexer.skip_separators();
        if lexer.at_end() {
            break;
        }
        let cmd = match lexer.command() {
            Some(c) => c,
            // Repeated parameters reuse the command; after a moveto they mean lineto.
            None => match command {
                Some(b'M') => b'L',
                Some(b'm') => b'l',
                Some(c) if !c.eq_ignore_ascii_case(&b'z') => c,
                _ => return Err(ParseError(lexer.i)),
            },
        };
        command = Some(cmd);
        let relative = cmd.is_ascii_lowercase();
        let origin = if relative { pen.to_vec2() } else { Vec2::ZERO };
        let point = |lexer: &mut Lexer| -> Result<Pos2, ParseError> {
            Ok(pos2(lexer.number()?, lexer.number()?) + origin)
        };

        let upper = cmd.to_ascii_uppercase();
        let mut next_cubic = None;
        match upper {
            b'M' => {
                let p = point(&mut lexer)?;
                if let Some(done) = current.take() {
                    out.push(done);
                }
                current = Some(Subpath {
                    points: vec![p],
                    closed: false,
                });
                pen = p;
                start = p;
            }
            b'Z' => {
                if let Some(mut done) = current.take() {
                    done.closed = true;
                    out.push(done);
                }
                pen = start;
            }
            _ => {
                let sub = current.get_or_insert_with(|| Subpath {
                    points: vec![pen],
                    closed: false,
                });
                match upper {
                    b'L' => pen = point(&mut lexer)?,
                    b'H' => pen.x = lexer.number()? + origin.x,
                    b'V' => pen.y = lexer.number()? + origin.y,
                    b'C' | b'S' => {
                        let c1 = if upper == b'C' {
                            point(&mut lexer)?
                        } else {
                            reflect(last_cubic, pen)
                        };
                        let c2 = point(&mut lexer)?;
                        let end = point(&mut lexer)?;
                        cubic(&mut sub.points, [pen, c1, c2, end]);
                        next_cubic = Some(c2);
                        pen = end;
                    }
                    b'A' => {
                        let radii = Vec2::new(lexer.number()?, lexer.number()?);
                        let rotation = lexer.number()?.to_radians();
                        let large = lexer.flag()?;
                        let sweep = lexer.flag()?;
                        let end = point(&mut lexer)?;
                        arc(&mut sub.points, pen, radii, rotation, large, sweep, end);
                        pen = end;
                    }
                    _ => return Err(ParseError(lexer.i)),
                }
                if matches!(upper, b'L' | b'H' | b'V') {
                    sub.points.push(pen);
                }
            }
        }
        last_cubic = next_cubic;
    }
    out.extend(current);
    Ok(out)
}

/// Reflection of the previous control point about `pen`, or `pen` when there is none.
fn reflect(control: Option<Pos2>, pen: Pos2) -> Pos2 {
    control.map_or(pen, |c| pen + (pen - c))
}

/// Appends a flattened cubic Bézier curve, excluding its start point.
fn cubic(points: &mut Vec<Pos2>, [p0, p1, p2, p3]: [Pos2; 4]) {
    for k in 1..=CURVE_SEGMENTS {
        let t = k as f32 / CURVE_SEGMENTS as f32;
        let u = 1.0 - t;
        let v = p0.to_vec2() * (u * u * u)
            + p1.to_vec2() * (3.0 * u * u * t)
            + p2.to_vec2() * (3.0 * u * t * t)
            + p3.to_vec2() * (t * t * t);
        points.push(v.to_pos2());
    }
}

/// Appends a flattened elliptical arc, excluding its start point.
/// Endpoint-to-center conversion from SVG 1.1, Appendix F.6.5 and F.6.6.
fn arc(
    points: &mut Vec<Pos2>,
    from: Pos2,
    radii: Vec2,
    rotation: f32,
    large: bool,
    sweep: bool,
    to: Pos2,
) {
    if from == to {
        return;
    }
    let (mut rx, mut ry) = (radii.x.abs(), radii.y.abs());
    if rx == 0.0 || ry == 0.0 {
        points.push(to);
        return;
    }
    let (sin, cos) = rotation.sin_cos();
    let half = (from - to) / 2.0;
    let x1 = cos * half.x + sin * half.y;
    let y1 = -sin * half.x + cos * half.y;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).max(0.0).sqrt();
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let mid = (from.to_vec2() + to.to_vec2()) / 2.0;
    let center = Vec2::new(cos * cx1 - sin * cy1, sin * cx1 + cos * cy1) + mid;

    let angle = |u: Vec2, v: Vec2| (u.x * v.y - u.y * v.x).atan2(u.x * v.x + u.y * v.y);
    let u = Vec2::new((x1 - cx1) / rx, (y1 - cy1) / ry);
    let v = Vec2::new((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta = angle(Vec2::X, u);
    let mut delta = angle(u, v);
    if !sweep && delta > 0.0 {
        delta -= TAU;
    } else if sweep && delta < 0.0 {
        delta += TAU;
    }

    let steps = ((delta.abs() / ARC_STEP).ceil() as usize).max(1);
    for k in 1..steps {
        let t = theta + delta * k as f32 / steps as f32;
        let (ts, tc) = t.sin_cos();
        let offset = Vec2::new(rx * tc * cos - ry * ts * sin, rx * tc * sin + ry * ts * cos);
        points.push((center + offset).to_pos2());
    }
    // End exactly on the target, free of rounding error.
    points.push(to);
}

/// Tokenizer for SVG path data.
struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn at_end(&self) -> bool {
        self.i >= self.s.len()
    }

    fn skip_separators(&mut self) {
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_whitespace() || *c == b',')
        {
            self.i += 1;
        }
    }

    /// A command letter, if the next token is one.
    fn command(&mut self) -> Option<u8> {
        self.skip_separators();
        let c = *self.s.get(self.i)?;
        (c.is_ascii_alphabetic() && c != b'e' && c != b'E').then(|| {
            self.i += 1;
            c
        })
    }

    /// A number such as `-1`, `.5`, or `2e-3`. A sign or second dot ends the previous number.
    fn number(&mut self) -> Result<f32, ParseError> {
        self.skip_separators();
        let start = self.i;
        let digits = |lexer: &mut Self| {
            while lexer.s.get(lexer.i).is_some_and(u8::is_ascii_digit) {
                lexer.i += 1;
            }
        };
        if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
            self.i += 1;
        }
        digits(self);
        if self.s.get(self.i) == Some(&b'.') {
            self.i += 1;
            digits(self);
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            digits(self);
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or(ParseError(start))
    }

    /// An arc flag: a single `0` or `1`, which may touch the next number.
    fn flag(&mut self) -> Result<bool, ParseError> {
        self.skip_separators();
        let flag = match self.s.get(self.i) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(ParseError(self.i)),
        };
        self.i += 1;
        Ok(flag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Pos2, b: Pos2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn every_icon_parses_inside_the_view_box() {
        for (i, icon) in Icon::ALL.into_iter().enumerate() {
            assert_eq!(icon as usize, i, "Icon::ALL order is the cache index");
            for d in icon.paths() {
                let subpaths = parse(d).unwrap_or_else(|e| panic!("{}: {e:?} in {d}", icon.name()));
                assert!(!subpaths.is_empty(), "{}: empty path {d}", icon.name());
                for p in subpaths.iter().flat_map(|s| &s.points) {
                    assert!(
                        (-0.5..=VIEW_BOX + 0.5).contains(&p.x)
                            && (-0.5..=VIEW_BOX + 0.5).contains(&p.y),
                        "{}: point {p:?} outside view box in {d}",
                        icon.name()
                    );
                }
            }
        }
    }

    /// The generated data must match the mockup's `ICONS` map exactly, in the same order.
    #[test]
    fn paths_match_mockup() {
        let html = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/design/mockups/Icon.dc.html"
        ))
        .expect("read Icon.dc.html");
        let map = html
            .split_once("const ICONS = {")
            .and_then(|(_, rest)| rest.split_once("};"))
            .map(|(map, _)| map)
            .expect("ICONS map in Icon.dc.html");
        let expected: String = Icon::ALL
            .iter()
            .map(|icon| {
                let paths: Vec<String> = icon.paths().iter().map(|d| format!("\"{d}\"")).collect();
                format!("\"{}\":[{}]", icon.name(), paths.join(","))
            })
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(map, expected);
    }

    #[test]
    fn lines_and_close() {
        let subpaths = parse("M4 3h5v7H4z").expect("parse");
        assert_eq!(
            subpaths,
            [Subpath {
                points: vec![
                    pos2(4.0, 3.0),
                    pos2(9.0, 3.0),
                    pos2(9.0, 10.0),
                    pos2(4.0, 10.0)
                ],
                closed: true,
            }]
        );
    }

    #[test]
    fn compact_numbers_and_implicit_lineto() {
        let subpaths = parse("m1-1.5.5.5 2e1,0").expect("parse");
        assert_eq!(
            subpaths[0].points,
            [pos2(1.0, -1.5), pos2(1.5, -1.0), pos2(21.5, -1.0)]
        );
    }

    #[test]
    fn arc_sweeps_the_right_way() {
        // Half circle from (0, 1) to (2, 1), radius 1. Sweep 1 goes clockwise on screen: over the top.
        let over = parse("M0 1A1 1 0 0 1 2 1").expect("parse");
        let points = &over[0].points;
        assert!(close(*points.last().expect("end"), pos2(2.0, 1.0)));
        let top = points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((top - 0.0).abs() < 1e-3, "top {top}");

        let under = parse("M0 1a1 1 0 0 0 2 0").expect("parse");
        let bottom = under[0].points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((bottom - 2.0).abs() < 1e-3, "bottom {bottom}");
    }

    #[test]
    fn arc_flags_may_touch_numbers() {
        let compact = parse("M0 1a1 1 0 012 0").expect("parse");
        let spaced = parse("M0 1a1 1 0 0 1 2 0").expect("parse");
        assert_eq!(compact, spaced);
    }

    #[test]
    fn smooth_cubic_reflects_control_point() {
        let smooth = parse("M0 0C0 1 1 1 1 0S2-1 2 0").expect("parse");
        let explicit = parse("M0 0C0 1 1 1 1 0C1-1 2-1 2 0").expect("parse");
        assert_eq!(smooth, explicit);
    }

    #[test]
    fn bad_data_is_an_error() {
        assert!(parse("M0 0L1").is_err());
        assert!(parse("X1 1").is_err());
        assert!(parse("1 1").is_err());
        assert!(parse("M0 0Q1 1 2 0").is_err(), "unsupported command");
    }
}
