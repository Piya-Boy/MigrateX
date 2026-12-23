//! Surfaces and content blocks from `shared.css`: `.card` (`-h`, `-b`, `-f`), `.callout`,
//! `.stat`, `.kv`, `.ico`, `.empty`, `.bar`, `.stack`, `.tl`, `.log`, `.meter`, `.hr`.

use eframe::egui::{
    Align, Color32, CornerRadius, Frame, InnerResponse, Layout, Margin, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::badge::Tone;
use super::text::rich;
use crate::ui::theme;
use crate::ui::theme::colors::Palette;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::{self, Run};

/// `.card` radius, and the 8px radius of `.callout`, `.stat`, `.ico`, and `.log`.
pub const CARD_RADIUS: u8 = 10;
const BLOCK_RADIUS: u8 = 8;
/// Card body padding (`.card-b`).
pub const CARD_PADDING: i8 = 16;

/// A horizontal row of `height`, children centered on it, `gap` apart: `.row` with a
/// known tallest child. egui centers each child as it is placed, so the row height must
/// be known up front.
pub fn row<R>(ui: &mut Ui, height: f32, gap: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.set_min_height(height);
            add(ui)
        },
    )
    .inner
}

/// `.row.wrap`: `count` items `gap` apart, wrapping to new lines `gap` below. Each line
/// is as tall as its tallest item and centers the others on it (`align-items:center`).
/// `add(i, ui)` draws item `i`; it runs once hidden to measure, then to draw.
pub fn wrap_row(ui: &mut Ui, gap: f32, count: usize, add: impl FnMut(usize, &mut Ui)) {
    wrap_row_with(ui, gap, count, None, add);
}

/// [`wrap_row`] with a `.sp` (`flex:1`) at item `spacer`, which draws nothing: on its
/// line the items after it sit against the right edge. A later line, which it does not
/// reach, starts at the left.
pub fn wrap_row_with(
    ui: &mut Ui,
    gap: f32,
    count: usize,
    spacer: Option<usize>,
    mut add: impl FnMut(usize, &mut Ui),
) {
    let origin = ui.cursor().min;
    let width = ui.available_width();
    let sizes: Vec<Vec2> = (0..count)
        .map(|i| {
            let rect = Rect::from_min_size(origin, vec2(width, f32::INFINITY));
            let mut m = ui.new_child(
                UiBuilder::new()
                    .id_salt(("wrap-measure", i))
                    .max_rect(rect)
                    .layout(Layout::left_to_right(Align::Min))
                    .invisible(),
            );
            add(i, &mut m);
            m.min_rect().size()
        })
        .collect();
    // Lines of item indices, filled left to right.
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut x = 0.0;
    for (i, size) in sizes.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if x + gap + size.x <= width => {
                line.push(i);
                x += gap + size.x;
            }
            _ => {
                lines.push(vec![i]);
                x = size.x;
            }
        }
    }
    let mut y = 0.0;
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            y += gap;
        }
        let height = line.iter().map(|&i| sizes[i].y).fold(0.0, f32::max);
        let after = line.iter().position(|&i| Some(i) == spacer);
        let mut x = 0.0;
        for (k, &i) in line.iter().enumerate() {
            let size = sizes[i];
            if after.is_some_and(|s| k > s) {
                // From the `.sp` on, the rest of the line is flush right.
                if after.is_some_and(|s| k == s + 1) {
                    let rest: f32 = line[k..].iter().map(|&j| sizes[j].x).sum::<f32>()
                        + (line.len() - 1 - k) as f32 * gap;
                    x = width - rest;
                }
            }
            if Some(i) == spacer {
                x += size.x + gap;
                continue;
            }
            let at = origin + vec2(x, y + (height - size.y) / 2.0);
            let mut c = ui.new_child(
                UiBuilder::new()
                    .id_salt(("wrap-item", i))
                    .max_rect(Rect::from_min_size(at, size))
                    .layout(Layout::left_to_right(Align::Min)),
            );
            add(i, &mut c);
            x += size.x + gap;
        }
        y += height;
    }
    ui.allocate_rect(Rect::from_min_size(origin, vec2(width, y)), Sense::hover());
}

/// Runs `add` in a top-down child that fills the available width: the inside of every
/// block box, whatever layout its parent uses.
fn block<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
    .inner
}

/// Equal columns `gap` apart across the available width, each a top-down block: one row
/// of a `.g2`/`.g3`/`.g4` grid. `add` gets the column index.
pub fn columns(ui: &mut Ui, count: usize, gap: f32, mut add: impl FnMut(usize, &mut Ui)) {
    let count = count.max(1);
    let width = (ui.available_width() - gap * (count as f32 - 1.0)) / count as f32;
    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        for i in 0..count {
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                add(i, ui);
            });
        }
    });
}

/// Cells side by side, each `(x offset, width)`, all as tall as the tallest: a CSS grid
/// row (`align-items:stretch`). `add(i, ui, height)` draws cell `i`; `height` is `None`
/// in the hidden pass that measures it, then the row height.
pub fn stretch_row(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    cells: &[(f32, f32)],
    mut add: impl FnMut(usize, &mut Ui, Option<f32>),
) {
    let origin = ui.cursor().min;
    let cell = |x: f32, w: f32, h: f32| Rect::from_min_size(origin + vec2(x, 0.0), vec2(w, h));
    let mut height: f32 = 0.0;
    for (i, &(x, w)) in cells.iter().enumerate() {
        let mut m = ui.new_child(
            UiBuilder::new()
                .id_salt((salt, "measure", i))
                .max_rect(cell(x, w, f32::INFINITY))
                .layout(Layout::top_down(Align::Min))
                .invisible(),
        );
        add(i, &mut m, None);
        height = height.max(m.min_rect().height());
    }
    for (i, &(x, w)) in cells.iter().enumerate() {
        let mut c = ui.new_child(
            UiBuilder::new()
                .id_salt((salt, "cell", i))
                .max_rect(cell(x, w, height))
                .layout(Layout::top_down(Align::Min)),
        );
        add(i, &mut c, Some(height));
    }
    let right = cells.iter().map(|(x, w)| x + w).fold(0.0, f32::max);
    ui.allocate_rect(
        Rect::from_min_size(origin, vec2(right, height)),
        Sense::hover(),
    );
}

/// `repeat(auto-fit,minmax(min,1fr))` with `gap` across and down: as many equal columns
/// as fit at least `min` wide, the `count` cells in rows, each row as tall as its tallest
/// cell. `add(i, ui, height)` draws cell `i` as [`stretch_row`] does.
pub fn auto_fit(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    count: usize,
    min: f32,
    gap: f32,
    mut add: impl FnMut(usize, &mut Ui, Option<f32>),
) {
    let width = ui.available_width();
    let columns = (((width + gap) / (min + gap)).floor() as usize).clamp(1, count.max(1));
    let cell = (width - (columns - 1) as f32 * gap) / columns as f32;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, gap);
        for (row, first) in (0..count).step_by(columns).enumerate() {
            let cells: Vec<(f32, f32)> = (0..columns.min(count - first))
                .map(|i| (i as f32 * (cell + gap), cell))
                .collect();
            stretch_row(ui, (salt, row), &cells, |i, ui, height| {
                add(first + i, ui, height);
            });
        }
    });
}

/// `.card`: a `surface` box with a 1px `border`, radius 10, and the card shadow, as wide
/// as the space it is in. Children stack with no gap: use the `card_*` sections.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = theme::palette(ui);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .shadow(p.shadow)
        .show(ui, |ui| {
            block(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                add(ui)
            })
        })
}

/// `.card-h`: 14px top and 16px side padding, at least 34px high. `height` is the row's
/// tallest child (20 for a title; more when the header holds controls).
pub fn card_header<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .inner_margin(Margin {
            left: CARD_PADDING,
            right: CARD_PADDING,
            top: 14,
            bottom: 0,
        })
        .show(ui, |ui| row(ui, height.max(20.0), 8.0, add))
        .inner
}

/// `h2.t-card` in a card header: 14/20, 600, `text`.
pub fn card_title(ui: &mut Ui, title: &str) -> Response {
    let color = theme::palette(ui).text;
    super::text::text(ui, typography::T_CARD, color, title)
}

/// `.card-b`: 16px padding; `flush` is `.card-b.flush` with none.
pub fn card_body<R>(ui: &mut Ui, flush: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pad = if flush { 0 } else { CARD_PADDING };
    Frame::new()
        .inner_margin(Margin::same(pad))
        .show(ui, |ui| block(ui, add))
        .inner
}

/// `.card-f`: a `border` line on top, then a row with 10px/16px padding.
pub fn card_footer<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    hr(ui);
    Frame::new()
        .inner_margin(Margin::symmetric(CARD_PADDING, 10))
        .show(ui, |ui| row(ui, height, 8.0, add))
        .inner
}

/// `.hr`: a 1px `border` line across the available width.
pub fn hr(ui: &mut Ui) -> Response {
    let color = theme::palette(ui).border;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
    response
}

/// `.callout` with a tone (`info`, `warn`, `err`, `ok`; `Neutral` is the plain callout):
/// a leading 16px icon in the tone color, then `add` in 13/18 `text` beside it.
pub fn callout<R>(
    ui: &mut Ui,
    tone: Tone,
    icon: Icon,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let p = theme::palette(ui);
    // A toned callout's border is transparent and its background shows under it: no
    // stroke, and the border's 1px goes into the padding.
    let (fg, fill, stroke, margin) = match tone {
        Tone::Neutral => (
            p.text,
            p.surface2,
            Stroke::new(1.0, p.border),
            Margin::symmetric(14, 12),
        ),
        _ => {
            let (fg, bg) = tone.colors(p);
            (fg, bg, Stroke::NONE, Margin::symmetric(15, 13))
        }
    };
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(BLOCK_RADIUS))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::paint(ui.painter(), rect, icon, fg);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    add(ui)
                })
                .inner
            })
            .inner
        })
}

/// Text of a callout: 13/18 in `text`, with `<b>` runs.
pub fn callout_text(ui: &mut Ui, runs: &[Run<'_>]) -> Response {
    let color = theme::palette(ui).text;
    rich(ui, typography::T_SUB, color, runs)
}

/// `.stat`: a bordered 12px-padded box with a caption, a 24px number, and `extra`
/// (a `.bar` with 6px top margin, for instance). `min_height` stretches it to a grid row.
pub fn stat(
    ui: &mut Ui,
    label: &str,
    value: &str,
    min_height: f32,
    extra: impl FnOnce(&mut Ui),
) -> Response {
    stat_with(ui, label, min_height, |ui| {
        let p = theme::palette(ui);
        super::text::text(ui, typography::T_STAT, p.text, value);
        extra(ui);
    })
}

/// A `.stat` whose `body` follows the label, 2 apart: a value other than the 24px
/// number, or none.
pub fn stat_with(
    ui: &mut Ui,
    label: &str,
    min_height: f32,
    body: impl FnOnce(&mut Ui),
) -> Response {
    let p = theme::palette(ui);
    stat_box(ui, min_height, |ui| {
        super::text::text(ui, typography::T_CAP, p.text3, label);
        body(ui);
    })
}

/// A `.stat` captioned by a `.dot` of `tone` and a label, 6 apart (`.row.t-cap`), over the
/// 24px number: Migration Results' tiles.
pub fn stat_dot(ui: &mut Ui, tone: Tone, label: &str, value: &str, min_height: f32) -> Response {
    let p = theme::palette(ui);
    stat_box(ui, min_height, |ui| {
        row(ui, 16.0, 6.0, |ui| {
            super::badge::dot(ui, tone);
            super::text::text(ui, typography::T_CAP, p.text3, label);
        });
        super::text::text(ui, typography::T_STAT, p.text, value);
    })
}

/// The `.stat` box: padded and bordered, its children 2 apart.
fn stat_box(ui: &mut Ui, min_height: f32, body: impl FnOnce(&mut Ui)) -> Response {
    let p = theme::palette(ui);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(BLOCK_RADIUS))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            block(ui, |ui| {
                // `min_height` is the border box: 12px padding and a 1px border each side.
                ui.set_min_height((min_height - 2.0 * (12.0 + 1.0)).max(0.0));
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                body(ui);
            });
        })
        .response
}

/// `.kv` rows: label column `label_width` wide (160 by default, `minmax(110px,160px)` at
/// full width; some mockups set 90 or 110), 16px column gap, 8px row gap. The `<dl>`
/// keeps the browser's 13px (1em) top and bottom margins.
pub fn kv<R>(ui: &mut Ui, label_width: f32, add: impl FnOnce(&mut Kv<'_>) -> R) -> R {
    block(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(KV_MARGIN);
        let inner = add(&mut Kv {
            ui,
            label_width,
            first: true,
        });
        ui.add_space(KV_MARGIN);
        inner
    })
}

/// The `<dl>`'s top and bottom margin (1em of 13px).
pub const KV_MARGIN: f32 = 13.0;

/// Rows of a [`kv`] list.
pub struct Kv<'u> {
    ui: &'u mut Ui,
    label_width: f32,
    first: bool,
}

impl Kv<'_> {
    /// One `<dt>`/`<dd>` pair; `value` draws the `<dd>`.
    pub fn row<R>(&mut self, label: &str, value: impl FnOnce(&mut Ui) -> R) -> R {
        let label_width = self.label_width;
        if !std::mem::replace(&mut self.first, false) {
            self.ui.add_space(8.0);
        }
        self.ui
            .with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let p = theme::palette(ui);
                ui.allocate_ui_with_layout(
                    vec2(label_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(label_width);
                        super::text::text(ui, typography::T_BODY13, p.text3, label);
                    },
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    value(ui)
                })
                .inner
            })
            .inner
    }

    /// A row whose value is plain 13px `text`.
    pub fn text(&mut self, label: &str, value: &str) {
        self.row(label, |ui| {
            let color = theme::palette(ui).text;
            super::text::text(ui, typography::T_BODY13, color, value)
        });
    }
}

/// `.ico`: an icon tile, `size` square (32 by default) with radius 8, in the tone's
/// colors (`surface2` and `text2` when neutral).
pub fn ico(ui: &mut Ui, tone: Tone, icon: Icon, size: f32, icon_size: f32) -> Response {
    let p = theme::palette(ui);
    let (fg, bg) = match tone {
        Tone::Neutral => (p.text2, p.surface2),
        _ => tone.colors(p),
    };
    tile(ui, size, BLOCK_RADIUS, bg, icon, icon_size, fg)
}

fn tile(
    ui: &mut Ui,
    size: f32,
    radius: u8,
    fill: Color32,
    icon: Icon,
    icon_size: f32,
    color: Color32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), fill);
    let r = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
    icons::paint(ui.painter(), r, icon, color);
    response
}

/// `.empty`: a centered column, 40px/16px padding, 8px gap: a 40px icon tile
/// (`surface2`/`text3` unless `tone` colors it), a bold title, a `.t-sub` line, then
/// `actions`. Text is `text2`, buttons inside included.
pub fn empty(
    ui: &mut Ui,
    icon: Icon,
    tone: Tone,
    title: &str,
    sub: &str,
    actions: impl FnOnce(&mut Ui),
) -> Response {
    let p = theme::palette(ui);
    let (fg, bg) = match tone {
        Tone::Neutral => (p.text3, p.surface2),
        _ => tone.colors(p),
    };
    empty_column(ui, |ui| {
        tile(ui, 40.0, CARD_RADIUS, bg, icon, 20.0, fg);
        centered(
            ui,
            typography::T_BODY.with_weight(typography::BOLD),
            p.text2,
            title,
        );
        centered(ui, typography::T_SUB, p.text2, sub);
        actions(ui);
    })
}

/// `.empty` holding only its bold title and `actions`: no tile, no `.t-sub` line.
pub fn empty_bare(ui: &mut Ui, title: &str, actions: impl FnOnce(&mut Ui)) -> Response {
    let p = theme::palette(ui);
    empty_column(ui, |ui| {
        centered(
            ui,
            typography::T_BODY.with_weight(typography::BOLD),
            p.text2,
            title,
        );
        actions(ui);
    })
}

/// `.empty`'s centered column: 40px/16px padding, 8px gap.
fn empty_column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Response {
    Frame::new()
        .inner_margin(Margin::symmetric(16, 40))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                add(ui);
            });
        })
        .response
}

/// A paragraph centered in the available width (`text-align:center`).
fn centered(ui: &mut Ui, spec: typography::TextSpec, color: Color32, text: &str) -> Response {
    let galley = spec.centered(ui, text, color, ui.available_width());
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter()
        .galley(rect.min - galley.rect.min.to_vec2(), galley, color);
    response
}

/// `.bar`: a 6px (10px `thick`) track with a 1px `border` and a fill `pct` percent of the
/// inside width; `Neutral` fills with `primary`.
pub fn bar(ui: &mut Ui, pct: f32, tone: Tone, thick: bool) -> Response {
    let p = theme::palette(ui);
    let height = if thick { 10.0 } else { 6.0 };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter();
    let round = CornerRadius::same(u8::MAX);
    painter.rect(
        rect,
        round,
        p.surface2,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(1.0);
    let width = inner.width() * pct.clamp(0.0, 100.0) / 100.0;
    if width > 0.0 {
        let fill = Rect::from_min_size(inner.min, vec2(width, inner.height()));
        painter.rect_filled(fill, round, fill_color(p, tone));
    }
    response
}

fn fill_color(p: &Palette, tone: Tone) -> Color32 {
    match tone {
        Tone::Neutral => p.primary,
        _ => tone.solid(p),
    }
}

/// `.stack`: a 10px rounded track of colored segments `(percent, color)`, 2px apart,
/// clipped to the track's rounded ends.
///
/// Segments are flex items with `flex-shrink:1`: when they and their gaps overflow the
/// track, each gives up a share of the overflow in proportion to its width.
pub fn stack(ui: &mut Ui, segments: &[(f32, Color32)]) -> Response {
    const GAP: f32 = 2.0;
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), p.surface2);
    let bases: f32 = segments
        .iter()
        .map(|(pct, _)| rect.width() * pct / 100.0)
        .sum();
    let gaps = GAP * segments.len().saturating_sub(1) as f32;
    let overflow = (bases + gaps - rect.width()).max(0.0);
    let shrink = if bases > 0.0 {
        1.0 - overflow / bases
    } else {
        1.0
    };
    let mut x = rect.left();
    for (i, (pct, color)) in segments.iter().enumerate() {
        let w = rect.width() * pct / 100.0 * shrink;
        let right = (x + w).min(rect.right());
        let left_round = if i == 0 { 5 } else { 0 };
        let right_round = if right >= rect.right() - 0.5 { 5 } else { 0 };
        let r = CornerRadius {
            nw: left_round,
            sw: left_round,
            ne: right_round,
            se: right_round,
        };
        painter.rect_filled(Rect::from_x_y_ranges(x..=right, rect.y_range()), r, *color);
        x = right + GAP;
    }
    response
}

/// One `.tl-i`: a 24px status circle, a 1px `border` line down to the next item (none on
/// the `last`), 12px gap, then `add`; 14px below unless `last`.
pub fn timeline_item<R>(
    ui: &mut Ui,
    tone: Tone,
    icon: Icon,
    icon_size: f32,
    last: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = theme::palette(ui);
    let (fg, bg, border) = match tone {
        Tone::Neutral => (p.text2, p.surface2, Stroke::new(1.0, p.border)),
        _ => {
            let (fg, bg) = tone.colors(p);
            (fg, bg, Stroke::NONE)
        }
    };
    let InnerResponse { inner, response } =
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            let painter = ui.painter();
            // The background fills the whole 24px circle; a border is drawn over its edge.
            painter.circle_filled(rect.center(), 12.0, bg);
            painter.circle_stroke(rect.center(), 11.5, border);
            let r = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
            icons::paint(painter, r, icon, fg);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                add(ui)
            })
            .inner
        });
    let bottom = response.rect.bottom() + if last { 0.0 } else { 14.0 };
    if !last {
        let x = response.rect.left() + 11.5;
        ui.painter().vline(
            x,
            (response.rect.top() + 24.0)..=bottom,
            Stroke::new(1.0, p.border),
        );
        ui.add_space(14.0);
    }
    inner
}

/// `.log`: JetBrains Mono 12/18 lines in `text2` on `surface2`, radius 8, 10px/12px
/// padding, scrolling past 180px.
pub fn log(ui: &mut Ui, lines: &[&str]) -> Response {
    let p = theme::palette(ui);
    Frame::new()
        .fill(p.surface2)
        .corner_radius(CornerRadius::same(BLOCK_RADIUS))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_max_width(ui.available_width());
            eframe::egui::ScrollArea::vertical()
                .max_height(180.0 - 20.0)
                .min_scrolled_height(180.0 - 20.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for line in lines {
                        super::text::text(ui, typography::T_LOG, p.text2, line);
                    }
                });
        })
        .response
}

/// `.meter`: `total` 4px bars, 4px apart, the first `on` of them colored: `success`,
/// or `tone` (`.meter.weak` is `Err`, `.meter.mid` is `Warn`).
pub fn meter(ui: &mut Ui, on: usize, total: usize, tone: Tone) -> Response {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    let count = total.max(1) as f32;
    let w = (rect.width() - 4.0 * (count - 1.0)) / count;
    let lit = match tone {
        Tone::Neutral => Tone::Ok.solid(p),
        _ => tone.solid(p),
    };
    for i in 0..total {
        let x = rect.left() + i as f32 * (w + 4.0);
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(w, 4.0));
        let color = if i < on { lit } else { p.border2 };
        ui.painter().rect_filled(r, CornerRadius::same(2), color);
    }
    response
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Align, Context, Layout, Ui, Vec2, vec2};

    use super::super::badge::Tone;
    use super::super::button::Button;
    use super::super::tests::{measure, rects};
    use super::*;
    use crate::ui::theme::colors::{self, LIGHT};
    use crate::ui::theme::typography::Run;

    const WIDTH: f32 = 420.0;
    const LONG: &str = " Drag the grip to reorder, or use the arrows. Pick a size, hide, or \
                        remove a widget. Changes save automatically.";

    /// Height of what `add` lays out in a 420px-wide column with no item spacing, the
    /// width of the probe in `design/fidelity/components.md`.
    fn height(add: impl FnOnce(&mut Ui)) -> f32 {
        let mut add = Some(add);
        measure(|ui| {
            ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                (add.take().expect("one frame"))(ui);
            })
            .response
        })
        .rect
        .height()
    }

    /// The log is as tall as its lines, up to 180, wherever the page has been scrolled
    /// to: a box low on the screen is not squeezed to what is left of it.
    #[test]
    fn a_log_low_on_the_screen_keeps_its_height() {
        let height_of = |count: usize| {
            measure(|ui| {
                let lines = vec!["\u{2713} restored and hashed."; count];
                ui.allocate_ui_with_layout(vec2(WIDTH, 40.0), Layout::top_down(Align::Min), |ui| {
                    log(ui, &lines)
                })
                .inner
            })
            .rect
            .height()
        };
        assert_eq!(height_of(6), 6.0 * 18.0 + 20.0);
        assert_eq!(height_of(20), 180.0);
    }

    fn stats(ui: &mut Ui) {
        columns(ui, 2, 16.0, |i, ui| {
            stat(ui, "Conflicts", "12", 88.0, |ui| {
                if i == 1 {
                    ui.add_space(4.0);
                    bar(ui, 33.0, Tone::Ok, false);
                }
            });
        });
    }

    /// Sizes from the browser probe of the same markup at 420px.
    #[test]
    fn heights_match_the_rendered_mockup_css() {
        let card_all = height(|ui| {
            card(ui, |ui| {
                card_header(ui, 20.0, |ui| card_title(ui, "Migration Overview"));
                card_body(ui, false, stats);
                card_footer(ui, 18.0, |ui| {
                    callout_text(ui, &[Run::bold("3"), Run::plain(" selected")])
                });
            });
        });
        assert_eq!(card_all, 195.0, "card");
        let header = height(|ui| {
            card(ui, |ui| card_header(ui, 20.0, |ui| card_title(ui, "Title")));
        });
        assert_eq!(header, 36.0, "card with only a header: 1 + 34 + 1");
        let long = height(|ui| {
            callout(ui, Tone::Info, Icon::Sliders, |ui| {
                callout_text(
                    ui,
                    &[Run::bold("Customizing the dashboard."), Run::plain(LONG)],
                )
            });
        });
        assert_eq!(long, 80.0, "three-line callout");
        let short = height(|ui| {
            callout(ui, Tone::Neutral, Icon::Info, |ui| {
                callout_text(ui, &[Run::plain("Neutral callout text.")])
            });
        });
        assert_eq!(short, 44.0, "one-line callout");
        assert_eq!(
            height(|ui| _ = stat(ui, "Conflicts", "12", 0.0, |_| {})),
            74.0
        );
        let kv3 = height(|ui| {
            kv(ui, 160.0, |kv| {
                kv.text("Items", "12");
                kv.text("Data", "40.2 GB");
                kv.text("Package", "dev-workstation-2026-11, encrypted");
            });
        });
        assert_eq!(kv3, 13.0 + 76.0 + 13.0, "kv with its dl margins");
        let empty_h = height(|ui| {
            card(ui, |ui| {
                empty(
                    ui,
                    Icon::Grid,
                    Tone::Neutral,
                    "No widgets",
                    "Add a widget.",
                    |ui| {
                        Button::new("Add widget").primary().show(ui);
                    },
                );
            });
        });
        assert_eq!(empty_h, 1.0 + 214.0 + 1.0, "empty state in a card");
        let timeline = height(|ui| {
            for last in [false, false, true] {
                timeline_item(ui, Tone::Ok, Icon::Check, 13.0, last, |ui| {
                    callout_text(ui, &[Run::plain("Scan finished")]);
                    callout_text(ui, &[Run::plain("10:42")]);
                });
            }
        });
        assert_eq!(timeline, 136.0, "two 50px items and a 36px last one");
        assert_eq!(height(|ui| _ = log(ui, &["a", "b", "c"])), 74.0, "log");
        assert_eq!(height(|ui| _ = bar(ui, 50.0, Tone::Neutral, false)), 6.0);
        assert_eq!(height(|ui| _ = bar(ui, 50.0, Tone::Neutral, true)), 10.0);
        assert_eq!(height(|ui| _ = stack(ui, &[(50.0, colors::INFO)])), 10.0);
        assert_eq!(height(|ui| _ = meter(ui, 2, 4, Tone::Warn)), 4.0);
        assert_eq!(height(|ui| _ = hr(ui)), 1.0);
        let tile = measure(|ui| ico(ui, Tone::Neutral, Icon::Devices, 32.0, 16.0));
        assert_eq!(tile.rect.size(), Vec2::splat(32.0));
    }

    /// `.kv dd` starts after the 160px label column and the 16px gap.
    #[test]
    fn kv_value_column_starts_after_the_label_column() {
        let mut left = (0.0, 0.0);
        measure(|ui| {
            let origin = ui.cursor().left();
            kv(ui, 160.0, |kv| {
                let r = kv.row("Items", |ui| {
                    super::super::text::text(ui, typography::T_BODY13, LIGHT.text, "12")
                });
                left = (origin, r.rect.left());
            });
            ui.label("")
        });
        assert_eq!(left.1 - left.0, 176.0);
    }

    /// A toned `.tl-d` fills the whole 24px circle; a neutral one adds a `border` ring.
    #[test]
    fn timeline_dots_fill_the_whole_circle() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, eframe::egui::ThemePreference::Light);
        let circles = |tone: Tone| {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                timeline_item(ui, tone, Icon::Check, 13.0, true, |ui| ui.label("x"));
            });
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|c| match c.shape {
                    eframe::egui::Shape::Circle(c) => Some(c),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let ok = circles(Tone::Ok);
        let fill = ok.iter().find(|c| c.fill == LIGHT.ok_bg).expect("fill");
        assert_eq!(fill.radius, 12.0);
        assert!(ok.iter().all(|c| c.stroke.color != LIGHT.border));
        let neutral = circles(Tone::Neutral);
        assert!(
            neutral
                .iter()
                .any(|c| c.fill == LIGHT.surface2 && c.radius == 12.0)
        );
        assert!(neutral.iter().any(|c| c.stroke.color == LIGHT.border));
    }

    /// Bar fill spans `pct` of the inside of the 1px border; stack segments are percent
    /// of the track, 2px apart; callouts fill with the tone background.
    #[test]
    fn fills_follow_their_percent_and_tone() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, eframe::egui::ThemePreference::Light);
        let in_column = |add: &dyn Fn(&mut Ui)| {
            rects(&ctx, |ui| {
                ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(WIDTH);
                    add(ui);
                });
            })
        };
        let shapes = in_column(&|ui| _ = bar(ui, 61.0, Tone::Ok, false));
        let fill = shapes
            .iter()
            .find(|r| r.fill == colors::SUCCESS)
            .expect("fill");
        assert!(
            (fill.rect.width() - 418.0 * 0.61).abs() < 0.01,
            "{:?}",
            fill.rect
        );
        let track = shapes
            .iter()
            .find(|r| r.fill == LIGHT.surface2)
            .expect("track");
        assert_eq!(track.stroke.color, LIGHT.border);

        let shapes = in_column(&|ui| {
            _ = stack(ui, &[(20.0, colors::INFO), (30.0, colors::SUCCESS)]);
        });
        let info = shapes
            .iter()
            .find(|r| r.fill == colors::INFO)
            .expect("info");
        let ok = shapes
            .iter()
            .find(|r| r.fill == colors::SUCCESS)
            .expect("ok");
        assert_eq!(info.rect.width(), 84.0);
        assert_eq!(ok.rect.left() - info.rect.right(), 2.0);
        assert_eq!(ok.rect.width(), 126.0);

        let shapes = in_column(&|ui| {
            callout(ui, Tone::Info, Icon::Info, |ui| {
                callout_text(ui, &[Run::plain("x")])
            });
        });
        let info = shapes
            .iter()
            .find(|r| r.fill == LIGHT.inf_bg)
            .expect("info");
        assert_eq!(
            info.rect.width(),
            WIDTH,
            "tone fills under the transparent border"
        );
        assert_eq!(info.corner_radius, CornerRadius::same(8));
        let shapes = in_column(&|ui| {
            callout(ui, Tone::Neutral, Icon::Info, |ui| {
                callout_text(ui, &[Run::plain("x")])
            });
        });
        let neutral = shapes
            .iter()
            .find(|r| r.fill == LIGHT.surface2)
            .expect("neutral");
        assert_eq!(neutral.stroke.color, LIGHT.border);
    }
}
