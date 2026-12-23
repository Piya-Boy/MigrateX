//! `.tbl` from `shared.css`: a collapsed-border table with a `text3` header row, 1px
//! `border` row lines, `surface2` hover and selected rows, and right-aligned `.num`
//! columns.
//!
//! Column widths follow the browser's automatic table layout: each column takes its
//! widest cell (max-content) and the width left over goes to the auto columns in
//! proportion to that width. Cells sit on CSS line boxes: content under 20px is centered
//! on a 20px line, and the `td_*` and `th_*` helpers reserve the line box their inline
//! element makes (`design/fidelity/components.md`, Table).

use eframe::egui::{
    Align, Color32, CursorIcon, Layout, Rect, Response, ScrollArea, Sense, Stroke, Ui, UiBuilder,
    Vec2, pos2, vec2,
};

use super::badge::{Tone, badge};
use super::form::checkbox;
use super::{BORDER, Lead, text::text};
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::{self, Face, TextSpec};
use crate::ui::theme::{self};

/// `.rowbtn` naming a row: a borderless button that wraps like text, at the row's
/// `font-size` and `font-weight`.
pub fn row_button(ui: &mut Ui, label: &str, size: f32, weight: f32) -> Response {
    let p = theme::palette(ui);
    let spec = TextSpec::new(size, 20.0, weight);
    let g = spec.galley(ui, label, p.text, Some(ui.available_width()));
    let (rect, response) = ui.allocate_exact_size(g.size(), Sense::click());
    response
        .widget_info(|| eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, label));
    ui.painter().galley(rect.min, g, p.text);
    if response.has_focus() {
        super::focus_ring(ui.painter(), rect, 0);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// `.tbl th{padding:8px 12px}`.
const TH_PAD_Y: f32 = 8.0;
/// `.tbl td{padding:10px 12px}`.
const TD_PAD_Y: f32 = 10.0;
const PAD_X: f32 = 12.0;
/// The 20px line every cell inherits from `.mx`.
const LINE: f32 = 20.0;
/// Width given to a cell measured at its max-content width.
const UNBOUNDED: f32 = 100_000.0;

/// `.tbl th`: 12px 500 `text3`, on the 20px line.
pub const T_TH: TextSpec = typography::T_LABEL;
/// `.tbl td`: 13px on the 20px line.
pub const T_TD: TextSpec = typography::T_BODY13;
/// `.tbl .num`: `tabular-nums`.
pub const T_NUM: TextSpec = TextSpec {
    face: Face::Tabular,
    ..T_TD
};

/// `.tbl .t-mono`: JetBrains Mono 12px; the line stays the cell's 20px.
pub const T_MONO: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(12.0, 20.0, 400.0)
};

/// A column's CSS `width`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Auto,
    /// `width:36px` (`.cb`): at least the widest cell, and no share of spare width.
    Px(f32),
    /// `width:30%` of the table.
    Percent(f32),
}

/// One column: its width, `min-width`, and whether its cells are right-aligned (`.num`,
/// `text-align:right`). Widths include the 12px side padding (`box-sizing:border-box`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Col {
    pub width: Width,
    pub min: f32,
    /// `max-width` on its cells: caps the column's preferred width.
    pub max: f32,
    pub right: bool,
}

impl Col {
    pub const AUTO: Self = Self {
        width: Width::Auto,
        min: 0.0,
        max: f32::INFINITY,
        right: false,
    };
    /// `.num`: right-aligned.
    pub const NUM: Self = Self {
        right: true,
        ..Self::AUTO
    };
    /// `.cb`: the 36px checkbox column.
    pub const CHECK: Self = Self {
        width: Width::Px(36.0),
        ..Self::AUTO
    };

    pub const fn width(mut self, width: Width) -> Self {
        self.width = width;
        self
    }

    /// `text-align:right` without `.num`.
    pub const fn right(mut self) -> Self {
        self.right = true;
        self
    }

    pub const fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub const fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }
}

/// Each column's preferred width: max-content, raised to its `min-width`, its set or
/// percent width, and its min-content.
fn max_widths(cols: &[Col], widest: &[f32], narrowest: &[f32], total: f32) -> Vec<f32> {
    let floor = |i: usize, w: f32| w.min(cols[i].max).max(cols[i].min).max(narrowest[i]);
    cols.iter()
        .enumerate()
        .map(|(i, c)| match c.width {
            Width::Auto => floor(i, widest[i]),
            Width::Px(px) => floor(i, px),
            Width::Percent(pct) => floor(i, pct / 100.0 * total),
        })
        .collect()
}

/// Column widths, padding included, for a table `total` wide: the browser's automatic
/// layout. `widest` is each column's widest cell (max-content) and `narrowest` its
/// narrowest fit (min-content), both with padding.
pub fn auto_widths(cols: &[Col], widest: &[f32], narrowest: &[f32], total: f32) -> Vec<f32> {
    let floor = |i: usize, w: f32| w.max(cols[i].min).max(narrowest[i]);
    let max = max_widths(cols, widest, narrowest, total);
    let sum: f32 = max.iter().sum();
    if sum >= total {
        // Too narrow: shrink each column from max-content toward min-content.
        let min: Vec<f32> = (0..cols.len())
            .map(|i| match cols[i].width {
                Width::Auto => floor(i, 0.0),
                _ => max[i],
            })
            .collect();
        let min_sum: f32 = min.iter().sum();
        if min_sum >= total || sum <= min_sum {
            return min;
        }
        let t = (total - min_sum) / (sum - min_sum);
        return min.iter().zip(&max).map(|(a, b)| a + (b - a) * t).collect();
    }
    let auto: f32 = (0..cols.len())
        .filter(|&i| cols[i].width == Width::Auto)
        .map(|i| max[i])
        .sum();
    let spare = total - sum;
    (0..cols.len())
        .map(|i| {
            if auto > 0.0 {
                if cols[i].width == Width::Auto {
                    max[i] + spare * max[i] / auto
                } else {
                    max[i]
                }
            } else {
                max[i] + spare * max[i] / sum
            }
        })
        .collect()
}

/// `auto_widths` for a table with a collapsed 1px frame, as Chrome lays it out: the
/// columns share the inside width plus half the frame on each side, and the first and
/// last columns count that half border in their intrinsic widths. Measured on the
/// Conflicts tables (Edge): their columns match within 0.01 this way, against 0.44 when
/// the frame is left out.
fn collapsed_widths(cols: &[Col], widest: &[f32], narrowest: &[f32], inner: f32) -> Vec<f32> {
    let half = BORDER / 2.0;
    let last = cols.len() - 1;
    let edges = |sizes: &[f32]| {
        let mut sizes = sizes.to_vec();
        sizes[0] += half;
        sizes[last] += half;
        sizes
    };
    let mut widths = auto_widths(cols, &edges(widest), &edges(narrowest), inner + BORDER);
    widths[0] -= half;
    widths[last] -= half;
    widths
}

/// A `.tbl`. `head` draws header cell `col`; `cell` draws body cell `(row, col)`. Both
/// run more than once a frame: first unseen, to measure, then to draw.
pub struct Table<'a> {
    cols: &'a [Col],
    rows: usize,
    bordered: bool,
    selected: &'a dyn Fn(usize) -> bool,
}

impl<'a> Table<'a> {
    pub fn new(cols: &'a [Col], rows: usize) -> Self {
        Self {
            cols,
            rows,
            bordered: false,
            selected: &|_| false,
        }
    }

    /// `style="border:1px solid var(--border)"`: a 1px frame. The mockup's
    /// `border-radius` does not apply to a collapsed-border table, so corners are square.
    pub fn bordered(mut self) -> Self {
        self.bordered = true;
        self
    }

    /// `tr.sel`: rows filled `surface2` as on hover.
    pub fn selected(mut self, selected: &'a dyn Fn(usize) -> bool) -> Self {
        self.selected = selected;
        self
    }

    /// A table wider than its container scrolls inside it (`.tw{overflow-x:auto}`).
    pub fn show(
        self,
        ui: &mut Ui,
        head: impl FnMut(&mut Ui, usize),
        cell: impl FnMut(&mut Ui, usize, usize),
    ) -> Response {
        // Read outside: inside the scroll area it is rounded up to a whole pixel.
        let total = ui.available_width();
        // Its own id, so two tables in one place scroll apart.
        let salt = ui.next_auto_id();
        ScrollArea::horizontal()
            .id_salt(salt)
            .auto_shrink([false, true])
            .show(ui, |ui| self.paint(ui, total, head, cell))
            .inner
    }

    fn paint(
        self,
        ui: &mut Ui,
        total: f32,
        mut head: impl FnMut(&mut Ui, usize),
        mut cell: impl FnMut(&mut Ui, usize, usize),
    ) -> Response {
        let n = self.cols.len();
        let frame = if self.bordered { BORDER } else { 0.0 };
        let inner = total - 2.0 * frame;
        // Max-content of every cell; row 0 is the header.
        let mut sizes: Vec<Vec<Vec2>> = Vec::with_capacity(self.rows + 1);
        sizes.push(
            (0..n)
                .map(|c| measure(ui, ("th", c), UNBOUNDED, |ui| head(ui, c)))
                .collect(),
        );
        for r in 0..self.rows {
            sizes.push(
                (0..n)
                    .map(|c| measure(ui, ("td", r, c), UNBOUNDED, |ui| cell(ui, r, c)))
                    .collect(),
            );
        }
        let widest: Vec<f32> = (0..n)
            .map(|c| sizes.iter().map(|row| row[c].x).fold(0.0, f32::max) + 2.0 * PAD_X)
            .collect();
        // Min-content, measured at zero width; headers do not wrap
        // (`white-space:nowrap`). Set widths always need it (they grow to it); auto
        // columns only when the preferred widths overflow.
        let mut narrowest = vec![0.0; n];
        let mut min_content = |c: usize, ui: &mut Ui| {
            let mut w = sizes[0][c].x;
            for r in 0..self.rows {
                // Laid out at 0, text wraps at every opportunity (min-content).
                let min = measure(ui, ("min", r, c), 0.0, |ui| cell(ui, r, c));
                w = w.max(min.x);
            }
            w + 2.0 * PAD_X
        };
        for (c, slot) in narrowest.iter_mut().enumerate() {
            if self.cols[c].width != Width::Auto {
                *slot = min_content(c, ui);
            }
        }
        let preferred: f32 = max_widths(self.cols, &widest, &narrowest, inner)
            .iter()
            .sum();
        if preferred >= inner {
            for (c, slot) in narrowest.iter_mut().enumerate() {
                if self.cols[c].width == Width::Auto {
                    *slot = min_content(c, ui);
                }
            }
        }
        let widths = if self.bordered {
            collapsed_widths(self.cols, &widest, &narrowest, inner)
        } else {
            auto_widths(self.cols, &widest, &narrowest, inner)
        };
        // Cells narrower than their max-content wrap: measure their height again.
        for c in 0..n {
            let content = widths[c] - 2.0 * PAD_X;
            for r in 0..self.rows {
                if sizes[r + 1][c].x > content + 0.01 {
                    sizes[r + 1][c] = measure(ui, ("wrap", r, c), content, |ui| cell(ui, r, c));
                }
            }
        }
        let line = |s: Vec2| s.y.max(LINE);
        let row_content: Vec<f32> = sizes
            .iter()
            .map(|row| row.iter().map(|s| line(*s)).fold(0.0, f32::max))
            .collect();
        let row_height = |r: usize| {
            let pad = if r == 0 { TH_PAD_Y } else { TD_PAD_Y };
            row_content[r] + 2.0 * pad
        };
        // The header's line is always there; the last body row has none
        // (`tr:last-child td{border-bottom:0}`).
        let lines = self.rows.max(1) as f32;
        let height = 2.0 * frame + (0..=self.rows).map(row_height).sum::<f32>() + lines * BORDER;
        // Columns that cannot shrink to the container make the table wider than it.
        let wide = widths.iter().sum::<f32>() + 2.0 * frame;
        let (rect, response) =
            ui.allocate_exact_size(vec2(total.max(wide), height), Sense::hover());
        let p = theme::palette(ui);
        let mut x = vec![rect.left() + frame; n + 1];
        for c in 0..n {
            x[c + 1] = x[c] + widths[c];
        }
        let mut y = rect.top() + frame;
        for r in 0..=self.rows {
            let h = row_height(r);
            let row_rect = Rect::from_x_y_ranges(x[0]..=x[n], y..=y + h);
            let fill = if r == 0 {
                Some(p.surface)
            } else if (self.selected)(r - 1) || ui.rect_contains_pointer(row_rect) {
                Some(p.surface2)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(row_rect, 0, fill);
            }
            let pad = if r == 0 { TH_PAD_Y } else { TD_PAD_Y };
            for c in 0..n {
                let size = sizes[r][c];
                let content_w = widths[c] - 2.0 * PAD_X;
                // `vertical-align:middle`, then centered on its 20px line. The browser
                // keeps the half pixels: a 20px line in a 21px row sits 0.5px down.
                let top =
                    y + pad + (row_content[r] - line(size)) / 2.0 + (line(size) - size.y) / 2.0;
                let left = if self.cols[c].right {
                    x[c + 1] - PAD_X - size.x.min(content_w)
                } else {
                    x[c] + PAD_X
                };
                let rect = Rect::from_min_size(pos2(left, top), vec2(content_w, size.y));
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("cell", r, c))
                        .max_rect(rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                child.spacing_mut().item_spacing = Vec2::ZERO;
                if r == 0 {
                    head(&mut child, c);
                } else {
                    cell(&mut child, r - 1, c);
                }
            }
            y += h;
            let last = r == self.rows && r != 0;
            if !last {
                ui.painter()
                    .hline(x[0]..=x[n], y + BORDER / 2.0, Stroke::new(BORDER, p.border));
                y += BORDER;
            }
        }
        if self.bordered {
            ui.painter().rect_stroke(
                rect,
                0,
                Stroke::new(BORDER, p.border),
                eframe::egui::StrokeKind::Inside,
            );
        }
        response
    }
}

/// The size `add` takes in a hidden child `avail` wide.
fn measure(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    avail: f32,
    add: impl FnOnce(&mut Ui),
) -> Vec2 {
    let origin = ui.cursor().min;
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(("measure", salt))
            .max_rect(Rect::from_min_size(origin, vec2(avail, UNBOUNDED)))
            .layout(Layout::top_down(Align::Min))
            .sizing_pass()
            .invisible(),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    add(&mut child);
    child.min_rect().size()
}

/// The width of a `width:100%` control in a cell (`.select.w-full`): its intrinsic
/// width while the table measures max-content, none at min-content (a form control
/// with a percentage width is compressible), and the cell's width when drawn.
pub fn fill_width(ui: &Ui, intrinsic: f32) -> f32 {
    let avail = ui.available_width();
    if avail >= UNBOUNDED { intrinsic } else { avail }
}

/// A header label: 12px 500 `text3`, one line.
pub fn th(ui: &mut Ui, label: &str) -> Response {
    let p = theme::palette(ui);
    let g = T_TH.galley(ui, label, p.text3, None);
    let (rect, response) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, p.text3);
    response
}

/// `.th-b`: a sort button in the header, the label then a 12px icon 4px after it.
/// `font:inherit` loses to the 13px button rule, so the label is 13px 500; `text3`,
/// `text` on hover.
pub fn th_sort(ui: &mut Ui, label: &str, icon: Option<Icon>) -> Response {
    let p = theme::palette(ui);
    let spec = typography::T_BODY13.with_weight(500.0);
    let g = spec.galley(ui, label, p.text3, None);
    let icon_w = icon.map_or(0.0, |_| 4.0 + 12.0);
    // The 13px label puts the box's baseline 1px lower than the 12px header line's, so
    // the line box is 21px with the 20px button at its top.
    let (rect, response) = ui.allocate_exact_size(vec2(g.size().x + icon_w, LINE), Sense::click());
    ui.add_space(1.0);
    super::button_name(&response, label);
    let color = if response.hovered() { p.text } else { p.text3 };
    ui.painter().galley(rect.min, g.clone(), color);
    if let Some(icon) = icon {
        let at =
            Rect::from_center_size(pos2(rect.right() - 6.0, rect.center().y), Vec2::splat(12.0));
        icons::paint(ui.painter(), at, icon, color);
    }
    if response.has_focus() {
        super::focus_ring(ui.painter(), rect, 0);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A checkbox on an inline line: 1px top margin, baseline at its bottom. The line box
/// grows to `line` (22 in a 13px cell, 23 in the 12px header).
fn line_checkbox(ui: &mut Ui, checked: &mut bool, enabled: bool, line: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(super::form::CHECKBOX, line), Sense::hover());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                rect.min + vec2(0.0, 1.0),
                Vec2::splat(super::form::CHECKBOX),
            ))
            .layout(Layout::top_down(Align::Min)),
    );
    checkbox(&mut child, checked, enabled)
}

/// `th.cb` checkbox: a 23px line box, the box 1px down.
pub fn th_check(ui: &mut Ui, checked: &mut bool, name: &str) -> Response {
    let response = line_checkbox(ui, checked, true, 23.0);
    named_checkbox(&response, true, *checked, name);
    response
}

/// `td.cb` checkbox: a 22px line box, the box 1px down.
pub fn td_check(ui: &mut Ui, checked: &mut bool, enabled: bool, name: &str) -> Response {
    let response = line_checkbox(ui, checked, enabled, 22.0);
    named_checkbox(&response, enabled, *checked, name);
    response
}

/// A bare checkbox says what it selects (the mockup's `aria-label`).
fn named_checkbox(response: &Response, enabled: bool, on: bool, name: &str) {
    use eframe::egui::{Role, WidgetInfo};
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, name));
}

/// A `.badge` in a cell, on its 21px line box. An inline-flex box takes its baseline from
/// its first item: the label's baseline lies 1px below the cell line's, so a plain badge
/// sits 1px down; a leading icon has no baseline and lends its bottom edge, which lies
/// 1px below, so a badge with an icon sits at the top and the line extends under it.
pub fn td_badge(ui: &mut Ui, tone: Tone, icon: Option<Icon>, label: &str) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let above = if icon.is_some() { 0.0 } else { 1.0 };
        ui.add_space(above);
        let response = badge(ui, tone, icon.map(|i| Lead::Icon(i, 12.0)), label);
        ui.add_space(1.0 - above);
        response
    })
    .inner
}

/// Cell text in `color`: `text` for plain cells, `text2` for `.muted`.
pub fn td(ui: &mut Ui, color: Color32, label: &str) -> Response {
    text(ui, T_TD, color, label)
}

/// A `.t-mono` cell: JetBrains Mono 12px on the cell's 20px line, in `text`.
pub fn td_mono(ui: &mut Ui, label: &str) -> Response {
    let p = theme::palette(ui);
    text(ui, T_MONO, p.text, label)
}

/// A `.num` cell's figures.
pub fn td_num(ui: &mut Ui, label: &str) -> Response {
    let p = theme::palette(ui);
    text(ui, T_NUM, p.text, label)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, RawInput, Shape, ThemePreference, pos2};

    use super::*;
    use crate::ui::theme::colors::LIGHT;

    const WIDTH: f32 = 640.0;

    /// One frame with `add` in a 640px column at (0, 0); returns the shapes.
    fn frame(add: &mut dyn FnMut(&mut Ui)) -> Vec<Shape> {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                add(ui);
            });
        });
        output.textures_delta.clear();
        output.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The y of every 1px `border` line, and the table rect.
    fn lines(shapes: &[Shape]) -> Vec<f32> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::LineSegment { points, stroke } if stroke.color == LIGHT.border => {
                    Some(points[0].y)
                }
                _ => None,
            })
            .collect()
    }

    /// Inside the scroll area egui rounds the width up to a whole pixel: a table that
    /// took it would be a sliver wider than its container and scroll.
    #[test]
    fn a_table_is_as_wide_as_a_container_of_a_fraction() {
        let narrow = WIDTH - 0.34375;
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut width = 0.0;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(narrow, 0.0), Layout::top_down(Align::Min), |ui| {
                let shown = Table::new(&[Col::AUTO], 0).show(ui, |_, _| {}, |_, _, _| {});
                width = shown.rect.width();
            });
        });
        output.textures_delta.clear();
        assert_eq!(width, narrow);
    }

    #[test]
    fn bordered_rows_match_the_probe() {
        let mut all = true;
        let mut on = [true, true];
        let mut rect = Rect::NOTHING;
        let shapes = frame(&mut |ui| {
            rect = Table::new(&[Col::CHECK, Col::AUTO], 2)
                .bordered()
                .show(
                    ui,
                    |ui, c| {
                        if c == 0 {
                            th_check(ui, &mut all, "All rows");
                        } else {
                            th(ui, "Name");
                        }
                    },
                    |ui, r, c| {
                        if c == 0 {
                            td_check(ui, &mut on[r], true, "Row");
                        } else {
                            text(ui, T_TD, LIGHT.text, "Google Chrome");
                            text(ui, typography::T_CAP, LIGHT.text3, "Google LLC");
                        }
                    },
                )
                .rect;
        });
        assert_eq!(rect.height(), 155.0, "1 + 39 + 1 + 56 + 1 + 56 + 1");
        assert_eq!(lines(&shapes), vec![40.5, 97.5]);
        // `.cb{width:36px}` grows to its 16px checkbox plus padding: 40.
        let name = texts(&shapes)
            .into_iter()
            .find(|(t, _)| t == "Name")
            .map(|(_, r)| r)
            .expect("name");
        assert_eq!(name.left(), 1.0 + 40.0 + 12.0);
    }

    fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }

    fn fills(shapes: &[Shape]) -> Vec<(Color32, Rect)> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Rect(r) if r.stroke.is_empty() => Some((r.fill, r.rect)),
                _ => None,
            })
            .collect()
    }

    const PACKAGES: [(&str, &str, &str, Tone, Icon, &str); 3] = [
        (
            "WORKSTATION-OLD_2026-12-01",
            "42.8 GB",
            "Dec 1, 2026",
            Tone::Ok,
            Icon::Check,
            "Verified",
        ),
        (
            "LAPTOP-07_2026-11-18",
            "3.1 GB",
            "Nov 18, 2026",
            Tone::Warn,
            Icon::Alert,
            "Not validated",
        ),
        (
            "FINANCE-PC_2026-10-02",
            "118 GB",
            "Oct 2, 2026",
            Tone::Err,
            Icon::X,
            "Failed",
        ),
    ];

    /// The Dashboard's packages table, as in the probe fragment.
    fn packages(ui: &mut Ui, selected: &dyn Fn(usize) -> bool) -> Response {
        let heads = ["Package", "Size", "Created", "Validation"];
        let p = theme::palette(ui);
        Table::new(&[Col::AUTO, Col::NUM, Col::AUTO, Col::AUTO], 3)
            .selected(selected)
            .show(
                ui,
                |ui, c| {
                    th(ui, heads[c]);
                },
                |ui, r, c| {
                    let row = PACKAGES[r];
                    match c {
                        0 => {
                            super::super::button::link(ui, row.0, 13.0, p.text, true);
                        }
                        1 => {
                            td_num(ui, row.1);
                        }
                        2 => {
                            td(ui, p.text2, row.2);
                        }
                        _ => {
                            td_badge(ui, row.3, Some(row.4), row.5);
                        }
                    }
                },
            )
    }

    /// Edge's boxes for the same table: columns 271.78, 88.09, 124.02, 156.11 wide; a
    /// 36px header and 41px rows (a 21px badge line), lines between.
    #[test]
    fn packages_table_matches_the_probe() {
        let mut rect = Rect::NOTHING;
        let shapes = frame(&mut |ui| rect = packages(ui, &|_| false).rect);
        assert_eq!(rect.height(), 162.0);
        assert_eq!(lines(&shapes), vec![36.5, 78.5, 120.5]);
        let x = |label: &str| {
            texts(&shapes)
                .into_iter()
                .find(|(t, _)| t == label)
                .map(|(_, r)| r)
                .expect(label)
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.75, "{a} vs {b}");
        near(x("Package").left(), 12.0);
        near(x("Size").right(), 271.78 + 88.09 - 12.0);
        near(x("Created").left(), 271.78 + 88.09 + 12.0);
        near(x("Validation").left(), 640.0 - 156.11 + 12.0);
        // A 20px text line in a 21px row sits half a pixel down.
        let date = x("Dec 1, 2026");
        let header = x("Created");
        assert_eq!(date.top() - header.top(), 36.0 + 1.0 + 10.0 + 0.5 - 8.0);
    }

    /// Content under 20px (a 16px `.lnk`) still makes a 20px line, centered on it; a
    /// table with no rows keeps the header's line.
    #[test]
    fn short_content_and_empty_tables() {
        let mut rect = Rect::NOTHING;
        let shapes = frame(&mut |ui| {
            rect = Table::new(&[Col::AUTO], 1)
                .show(
                    ui,
                    |ui, _| {
                        th(ui, "Package");
                    },
                    |ui, _, _| {
                        super::super::button::link(ui, "LAPTOP-07", 13.0, LIGHT.text, true);
                    },
                )
                .rect;
        });
        assert_eq!(rect.height(), 36.0 + 1.0 + 40.0);
        let link = texts(&shapes)
            .into_iter()
            .find(|(t, _)| t == "LAPTOP-07")
            .map(|(_, r)| r)
            .expect("link");
        assert_eq!(link.top(), 37.0 + 10.0 + (20.0 - link.height()) / 2.0);
        let mut empty = Rect::NOTHING;
        frame(&mut |ui| {
            empty = Table::new(&[Col::AUTO], 0)
                .show(
                    ui,
                    |ui, _| {
                        th(ui, "Package");
                    },
                    |_, _, _| {},
                )
                .rect;
        });
        assert_eq!(empty.height(), 37.0);
    }

    #[test]
    fn header_selected_and_hovered_rows_fill() {
        let shapes = frame(&mut |ui| {
            packages(ui, &|r| r == 1);
        });
        let f = fills(&shapes);
        assert!(f.contains(&(
            LIGHT.surface,
            Rect::from_x_y_ranges(0.0..=WIDTH, 0.0..=36.0)
        )));
        assert!(f.contains(&(
            LIGHT.surface2,
            Rect::from_x_y_ranges(0.0..=WIDTH, 79.0..=120.0)
        )));
        assert!(
            !f.iter()
                .any(|(c, r)| *c == LIGHT.surface2 && r.top() == 37.0)
        );
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut shapes = Vec::new();
        for events in [
            vec![eframe::egui::Event::PointerMoved(pos2(300.0, 50.0))],
            vec![],
        ] {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(WIDTH);
                    packages(ui, &|_| false);
                });
            });
            out.textures_delta.clear();
            shapes = out.shapes.into_iter().map(|c| c.shape).collect();
        }
        assert!(
            fills(&shapes).contains(&(
                LIGHT.surface2,
                Rect::from_x_y_ranges(0.0..=WIDTH, 37.0..=78.0)
            )),
            "the hovered first row"
        );
    }

    #[test]
    fn badge_and_header_line_boxes() {
        let mut sizes = Vec::new();
        frame(&mut |ui| {
            for icon in [Some(Icon::Check), None] {
                let top = ui.cursor().top();
                let badge = td_badge(ui, Tone::Ok, icon, "Verified").rect;
                sizes.push((badge.top() - top, ui.cursor().top() - top));
            }
            let top = ui.cursor().top();
            th_sort(ui, "Name", Some(Icon::ArrowD));
            sizes.push((0.0, ui.cursor().top() - top));
            let mut on = true;
            let top = ui.cursor().top();
            th_check(ui, &mut on, "All rows");
            sizes.push((0.0, ui.cursor().top() - top));
            let top = ui.cursor().top();
            td_check(ui, &mut on, true, "Row");
            sizes.push((0.0, ui.cursor().top() - top));
        });
        assert_eq!(
            sizes,
            vec![
                (0.0, 21.0),
                (1.0, 21.0),
                (0.0, 21.0),
                (0.0, 23.0),
                (0.0, 22.0)
            ]
        );
    }

    /// `text-align:right` without `.num`: the cell ends 12px from the column's edge.
    #[test]
    fn right_aligned_cells_end_at_the_padding() {
        let shapes = frame(&mut |ui| {
            Table::new(&[Col::AUTO, Col::AUTO.right()], 1).show(
                ui,
                |_, _| {},
                |ui, _, c| {
                    td(ui, LIGHT.text, if c == 0 { "left" } else { "right" });
                },
            );
        });
        let right = texts(&shapes)
            .into_iter()
            .find(|(t, _)| t == "right")
            .map(|(_, r)| r)
            .expect("right");
        assert_eq!(right.right(), WIDTH - 12.0);
    }

    /// Raw max-content fits, but a `min-width` pushes the preferred widths over the
    /// table: the auto column still keeps its min-content (an unbreakable word).
    #[test]
    fn min_width_overflow_keeps_min_content() {
        // A badge does not wrap: its width is its min-content.
        let label = "WORKSTATION-OLD_2026-12-01_FULL_BACKUP";
        let mut badge_w = 0.0;
        let shapes = frame(&mut |ui| {
            Table::new(&[Col::AUTO.min(560.0), Col::AUTO], 1).show(
                ui,
                |_, _| {},
                |ui, _, c| {
                    if c == 0 {
                        td(ui, LIGHT.text, "a");
                    } else {
                        badge_w = td_badge(ui, Tone::Ok, None, label).rect.width();
                    }
                },
            );
        });
        let right = shapes
            .iter()
            .find_map(|s| match s {
                Shape::LineSegment { points, .. } => Some(points[1].x),
                _ => None,
            })
            .expect("header line");
        assert!(badge_w > 100.0);
        assert_eq!(
            right,
            560.0 + badge_w + 24.0,
            "the table overflows as in CSS"
        );
    }

    #[test]
    fn auto_widths_follow_the_browser() {
        let auto = [Col::AUTO, Col::NUM];
        assert_eq!(
            auto_widths(&auto, &[100.0, 50.0], &[0.0; 2], 300.0),
            vec![200.0, 100.0]
        );
        let fixed = [Col::CHECK, Col::AUTO];
        assert_eq!(
            auto_widths(&fixed, &[40.0, 100.0], &[40.0, 0.0], 300.0),
            vec![40.0, 260.0],
            "a set width grows to its content and takes no spare width"
        );
        let pct = [Col::AUTO.width(Width::Percent(30.0)), Col::AUTO];
        assert_eq!(
            auto_widths(&pct, &[50.0, 100.0], &[0.0; 2], 300.0),
            vec![90.0, 210.0]
        );
        // Edge, 400px table: `min-width:150px` on "aaaa" against "bbbb" splits 291.47 and
        // 108.53: the spare goes by max-content, the minimum counting as content.
        let min = [Col::AUTO.min(150.0), Col::AUTO];
        assert_eq!(
            auto_widths(&min, &[50.0, 50.0], &[0.0; 2], 400.0),
            vec![300.0, 100.0]
        );
        let tight = [Col::AUTO, Col::AUTO];
        assert_eq!(
            auto_widths(&tight, &[200.0, 200.0], &[50.0, 100.0], 300.0),
            vec![140.0, 160.0],
            "too narrow: from min-content toward max-content"
        );
    }
}
