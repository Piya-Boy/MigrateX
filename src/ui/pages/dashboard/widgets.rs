//! The Dashboard widgets' bodies (`.card-b` of each `section.widget`).

use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Mesh, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::layout::WidgetId;
use crate::application::services::workspace::{
    EventKind, JobStatus, Metric, Validation, WorkspaceState, format_size,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::surface::stretch_row;
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{DOT, button_name, focus_ring, measure_width, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::Intent;
use crate::ui::theme::colors;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{
    SPACE_1, SPACE_1_5, SPACE_2, SPACE_2_5, SPACE_3, SPACE_3_5, SPACE_4,
};
use crate::ui::theme::typography::{self, Face, T_CAP, TextSpec};
use crate::ui::theme::{self};

/// `b` at 13px in a 20px line: device names, agent and job titles.
const T_NAME: TextSpec = typography::T_BODY13.with_weight(600.0);
/// The status next to a device: `font-size:12px` in a `normal` line.
const T_STATUS: TextSpec = TextSpec::new(12.0, 16.0, 400.0);
/// `.t-num` at the body's 14/20: the active job's percentage.
const T_PCT: TextSpec = TextSpec {
    face: Face::Tabular,
    ..typography::T_BODY
};
/// The `.btn` label: 13px, 500, `line-height:1`.
const T_BUTTON: TextSpec = typography::control(13.0, 500.0);

/// A 1px border or rule.
const HAIRLINE: f32 = 1.0;
/// `.ico`: a 32px tile; most glyphs in it are 16px, Needs Attention's 15px.
const ICO: f32 = 32.0;
const ICO_GLYPH: f32 = 16.0;
const ATTENTION_GLYPH: f32 = 15.0;
/// The device status column, `width:72px`.
const STATUS_WIDTH: f32 = 72.0;
/// Icons in `.btn-s`, the overview tiles, and the timeline: `size="13"`.
const SMALL_ICON: f32 = 13.0;
/// The GPU note's info icon, `size="12"`.
const NOTE_ICON: f32 = 12.0;
/// Quick Actions' icons, `size="15"`.
const QUICK_ICON: f32 = 15.0;
/// `.btn{padding:0 12px}` inside its 1px border.
const BUTTON_INSET: f32 = SPACE_3 + HAIRLINE;
/// `grid-template-columns:repeat(auto-fit,minmax(…,1fr))` minimums.
const TILE_MIN: f32 = 110.0;
const FIGURE_MIN: f32 = 120.0;
const AGENT_MIN: f32 = 200.0;
/// `.stat`: radius 8, padding 12, the gap between its lines (inline `gap:4px`).
const TILE_RADIUS: u8 = 8;
/// System Status: the 16px icon in a 20px box, the 96px value column, the 36px
/// `.spark`.
const METRIC_ICON: f32 = 16.0;
const METRIC_ICON_BOX: f32 = 20.0;
const METRIC_VALUE_WIDTH: f32 = 96.0;
const SPARK_HEIGHT: f32 = 36.0;
/// `svg.spark{viewBox="0 0 120 32"}`: points 2px in from the top and bottom, a 1.6px
/// line, and a 12% fill.
const SPARK_VIEW: Vec2 = vec2(120.0, 32.0);
const SPARK_INSET: f32 = 2.0;
const SPARK_STROKE: f32 = 1.6;
const SPARK_FILL: f32 = 0.12;
/// Rows shown: five devices, four packages, six events.
const DEVICE_ROWS: usize = 5;
const PACKAGE_ROWS: usize = 4;
const ACTIVITY_ROWS: usize = 6;
/// `created` is "29 Nov 2026 14:02"; the table shows the date.
const DATE_CHARS: usize = 11;

pub(super) fn body(ui: &mut Ui, id: WidgetId, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    match id {
        WidgetId::Overview => overview(ui, ws, intent),
        WidgetId::Devices => devices(ui, ws, intent),
        WidgetId::Packages => packages(ui, ws, intent),
        WidgetId::Activity => activity(ui, ws, intent),
        WidgetId::System => system(ui, ws),
        WidgetId::Quick => quick(ui, ws, intent),
        WidgetId::ActiveJob => active_job(ui, ws, intent),
        WidgetId::Attention => attention(ui, ws, intent),
    }
}

fn route(page: Page, sub: &'static str) -> Option<Intent> {
    Some(Intent::Go(if sub.is_empty() {
        Route::page(page)
    } else {
        Route::new(page, sub)
    }))
}

/// `repeat(auto-fit, minmax(min, 1fr))` with `count` items `gap` apart: the columns
/// actually used (empty tracks collapse) as `(x, width)`.
fn auto_fit(width: f32, min: f32, gap: f32, count: usize) -> Vec<(f32, f32)> {
    let fit = (((width + gap) / (min + gap)).floor() as usize).max(1);
    let n = fit.min(count).max(1);
    let w = (width - gap * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| (i as f32 * (w + gap), w)).collect()
}

/// A `.t-cap` line in `text3`.
fn caption(ui: &mut Ui, label: &str) -> Response {
    let color = theme::palette(ui).text3;
    text::text(ui, T_CAP, color, label)
}

/// One legend item: its color, its label, and its figure.
type LegendItem = (Color32, &'static str, String);

/// `.row.wrap.t-cap` of items 12 apart, wrapping. Each item is a `.row{gap:4px}` of a
/// `.dot`, the label, and the figure: `{{label}} {{n}}` makes two flex items, so the
/// space between them collapses and the 4px gap separates them.
fn legend(ui: &mut Ui, items: &[LegendItem]) {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let origin = ui.cursor().min;
    let (mut x, mut y, mut line) = (0.0, 0.0, 0.0_f32);
    for (i, (color, label, figure)) in items.iter().enumerate() {
        let g_label = T_CAP.galley(ui, label, p.text3, None);
        let g_figure = T_CAP.galley(ui, figure, p.text3, None);
        let w = DOT + SPACE_1 + g_label.size().x + SPACE_1 + g_figure.size().x;
        line = line.max(g_label.size().y);
        if i > 0 && x + w > width {
            x = 0.0;
            y += line + SPACE_3;
        }
        let at = origin + vec2(x, y);
        let center = at + vec2(DOT / 2.0, g_label.size().y / 2.0);
        ui.painter().circle_filled(center, DOT / 2.0, *color);
        let figure_x = DOT + SPACE_1 + g_label.size().x + SPACE_1;
        let painter = ui.painter();
        painter.galley(at + vec2(DOT + SPACE_1, 0.0), g_label, p.text3);
        painter.galley(at + vec2(figure_x, 0.0), g_figure, p.text3);
        x += w + SPACE_3;
    }
    ui.allocate_space(vec2(width, y + line));
}

/// `.col{gap:6px}`: a `.stack` and its legend, a percent and a legend item each.
fn stack_with_legend(ui: &mut Ui, segments: &[(f32, LegendItem)]) {
    let bars: Vec<(f32, Color32)> = segments.iter().map(|(p, (c, ..))| (*p, *c)).collect();
    surface::stack(ui, &bars);
    ui.add_space(SPACE_1_5);
    let items: Vec<LegendItem> = segments.iter().map(|(_, item)| item.clone()).collect();
    legend(ui, &items);
}

/// A grid of `.stat.rowbtn` tiles: a caption with a 13px icon, a 24px number, and a
/// caption under it, 4 apart; then the jobs `.stack`. A tile opens the Job Center.
fn overview(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let c = ws.job_counts();
    let tiles = [
        (
            "Total migrations",
            Icon::Migrate,
            c.total,
            "Last 30 days".to_owned(),
        ),
        (
            "Running",
            Icon::Loader,
            c.running,
            format!("{} queued", c.queued),
        ),
        (
            "Completed",
            Icon::Checkc,
            c.done,
            format!("{} with warnings", c.warnings),
        ),
        (
            "Failed",
            Icon::Xc,
            c.failed,
            format!("{} interrupted", c.interrupted),
        ),
    ];
    let cells = auto_fit(ui.available_width(), TILE_MIN, SPACE_2_5, tiles.len());
    for (r, chunk) in tiles.chunks(cells.len()).enumerate() {
        if r > 0 {
            ui.add_space(SPACE_2_5);
        }
        stretch_row(ui, ("tiles", r), &cells[..chunk.len()], |i, ui, height| {
            let (label, icon, value, sub) = &chunk[i];
            let response = tile(ui, height, &format!("{label}: {value}"), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1);
                icon_caption(ui, *icon, SMALL_ICON, &[label]);
                text::text(ui, typography::T_STAT, p.text, &value.to_string());
                caption(ui, sub);
            });
            if height.is_some() && response.clicked() {
                // PLACEHOLDER: the Job Center opens on its default tab; History and
                // Active tabs wait for its page.
                *intent = route(Page::Jobs, "");
            }
        });
    }
    ui.add_space(SPACE_3_5);
    let total = c.total.max(1) as f32;
    let pct = |n: usize| n as f32 / total * 100.0;
    let segments = [
        ("Running", c.running, colors::INFO),
        ("Completed", c.done - c.warnings, colors::SUCCESS),
        ("Warnings", c.warnings, colors::WARNING),
        (
            "Failed / interrupted",
            c.failed + c.interrupted,
            colors::ERROR,
        ),
        ("Queued", c.queued, p.border2),
    ];
    stack_with_legend(
        ui,
        &segments.map(|(l, n, color)| (pct(n), (color, l, n.to_string()))),
    );
}

/// `.row.t-cap{gap:6px}`: a small icon, then text items. Each `{{binding}}` in the
/// mockup's text renders as its own element, so a caption with one is several flex
/// items 6px apart; on a narrow row they shrink like flex items and wrap, each within
/// its own box. All are centered on the row.
fn icon_caption(ui: &mut Ui, icon: Icon, size: f32, parts: &[&str]) {
    let color = theme::palette(ui).text3;
    let width = ui.available_width();
    let measure = |text: &str| T_CAP.galley(ui, text, color, None).size().x;
    let basis: Vec<f32> = parts.iter().map(|t| measure(t)).collect();
    let min: Vec<f32> = parts
        .iter()
        .map(|t| t.split_whitespace().map(measure).fold(0.0, f32::max))
        .collect();
    let room = width - size - SPACE_1_5 * parts.len() as f32;
    let sizes = flex_shrink(&basis, &min, room);
    // Unshrunk text keeps its line; shrunk text wraps at its flex width, never below
    // its longest word.
    let galleys: Vec<_> = (0..parts.len())
        .map(|i| {
            let wrap = (sizes[i] < basis[i]).then(|| sizes[i].max(min[i]));
            T_CAP.galley(ui, parts[i], color, wrap)
        })
        .collect();
    let height = galleys.iter().map(|g| g.size().y).fold(size, f32::max);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let icon_rect = Rect::from_min_size(
        pos2(rect.left(), rect.center().y - size / 2.0),
        Vec2::splat(size),
    );
    icons::paint(ui.painter(), icon_rect, icon, color);
    let mut x = rect.left() + size + SPACE_1_5;
    for (g, w) in galleys.into_iter().zip(sizes) {
        let at = pos2(x, rect.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, color);
        x += w + SPACE_1_5;
    }
}

/// CSS `flex-shrink:1` on one line: when the `basis` widths overflow `room`, each item
/// gives up overflow in proportion to its basis, but not below its `min` (min-content);
/// an item that hits its minimum is frozen there and the rest shrink again.
fn flex_shrink(basis: &[f32], min: &[f32], room: f32) -> Vec<f32> {
    let mut size = basis.to_vec();
    let mut frozen = vec![false; basis.len()];
    loop {
        let (mut fixed, mut flexible) = (0.0, 0.0);
        for (i, &f) in frozen.iter().enumerate() {
            if f {
                fixed += size[i];
            } else {
                flexible += basis[i];
            }
        }
        let overflow = (fixed + flexible - room).max(0.0);
        let mut clamped = false;
        for (i, f) in frozen.iter_mut().enumerate() {
            if *f {
                continue;
            }
            size[i] = if flexible > 0.0 {
                basis[i] - overflow * basis[i] / flexible
            } else {
                basis[i]
            };
            if size[i] < min[i] {
                size[i] = min[i];
                *f = true;
                clamped = true;
            }
        }
        if !clamped {
            return size;
        }
    }
}

/// `button.stat.rowbtn` on `surface`: border, radius 8, padding 12, its border box
/// `height` tall when given.
fn tile(ui: &mut Ui, height: Option<f32>, name: &str, add: impl FnOnce(&mut Ui)) -> Response {
    let p = theme::palette(ui);
    let response = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(HAIRLINE, p.border))
        .corner_radius(CornerRadius::same(TILE_RADIUS))
        .inner_margin(Margin::same(SPACE_3 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(h) = height {
                ui.set_min_height(h - 2.0 * (SPACE_3 + HAIRLINE));
            }
            add(ui);
        })
        .response;
    let response = ui
        .interact(response.rect, response.id.with("tile"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    button_name(&response, name);
    if response.has_focus() {
        focus_ring(ui.painter(), response.rect, TILE_RADIUS);
    }
    response
}

/// One row with an `.ico`: the tile, `add_end` (drawn from the end), then the title and
/// caption; a 1px rule under it.
fn ico_row(
    ui: &mut Ui,
    sense: Sense,
    (tone, icon, glyph): (Tone, Icon, f32),
    (title, sub): (&str, &str),
    mut add_end: impl FnMut(&mut Ui),
) -> (Rect, Response) {
    let p = theme::palette(ui);
    // The `.grow` text takes what the icon and the end group leave and wraps there; the
    // row is as tall as the taller of the text and the icon (`align-items:center`).
    let width = ui.available_width();
    let end = measure_width(ui, ("ico_row", title), |ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_2_5, 0.0);
        add_end(ui);
    });
    let text_width = width - ICO - SPACE_2_5 - end - SPACE_2_5;
    let text_height = T_NAME.galley(ui, title, p.text, Some(text_width)).size().y
        + T_CAP.galley(ui, sub, p.text3, Some(text_width)).size().y;
    let height = text_height.max(ICO) + 2.0 * SPACE_2 + HAIRLINE;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let p = theme::palette(ui);
    let inner = Rect::from_min_max(
        rect.min + vec2(0.0, SPACE_2),
        rect.max - vec2(0.0, SPACE_2 + HAIRLINE),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing = vec2(SPACE_2_5, 0.0);
    surface::ico(&mut row, tone, icon, ICO, glyph);
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_2_5, 0.0);
        add_end(ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            text::text(ui, T_NAME, p.text, title);
            caption(ui, sub);
        });
    });
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - HAIRLINE / 2.0,
        Stroke::new(HAIRLINE, p.border),
    );
    (rect, response)
}

/// Up to five devices as `.rowbtn` rows (an `.ico`, name and role, the connection
/// badge, and a 72px status), then Discover, Manage, and the online count.
fn devices(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    for d in ws.devices.iter().take(DEVICE_ROWS) {
        let icon = crate::ui::pages::device_icon(d.kind);
        let sub = format!("{} · {}", d.role.label(), d.address);
        let (rect, response) = ico_row(
            ui,
            Sense::click(),
            (Tone::Neutral, icon, ICO_GLYPH),
            (&d.name, &sub),
            |ui| {
                ui.allocate_ui_with_layout(
                    vec2(STATUS_WIDTH, ICO),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(STATUS_WIDTH);
                        ui.spacing_mut().item_spacing = vec2(SPACE_1_5, 0.0);
                        badge::dot(ui, if d.online { Tone::Ok } else { Tone::Err });
                        let label = if d.online { "Online" } else { "Offline" };
                        text::text(ui, T_STATUS, p.text, label);
                    },
                );
                badge::badge(ui, Tone::Neutral, None, &d.connection);
            },
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let status = if d.online { "Online" } else { "Offline" };
        button_name(&response, &format!("{}, {status}", d.name));
        if response.clicked() {
            // PLACEHOLDER: Device Details opens without a device until its page lands.
            *intent = route(Page::Devices, "details");
        }
        if response.has_focus() {
            focus_ring(ui.painter(), rect, 0);
        }
    }
    ui.add_space(SPACE_3);
    let online = ws.devices.iter().filter(|d| d.online).count();
    let offline = ws.devices.len() - online;
    device_actions(ui, &format!("{online} online · {offline} offline"), intent);
}

/// `.row` of Discover, Manage, a `.sp`, and the count. The count is a flex item: it
/// keeps at least its longest word's width, so on a narrow card it wraps word by word
/// and runs past the card's edge, as in the browser; the row grows to its height.
fn device_actions(ui: &mut Ui, count: &str, intent: &mut Option<Intent>) {
    let color = theme::palette(ui).text3;
    let buttons = |ui: &mut Ui, intent: &mut Option<Intent>| {
        ui.spacing_mut().item_spacing = vec2(SPACE_2, 0.0);
        if Button::new("Discover devices")
            .icon(Icon::Radio, SMALL_ICON)
            .small()
            .show(ui)
            .clicked()
        {
            *intent = route(Page::Devices, "discovery");
        }
        if Button::new("Manage devices")
            .small()
            .kind(Kind::Ghost)
            .show(ui)
            .clicked()
        {
            *intent = route(Page::Devices, "manager");
        }
    };
    let width = ui.available_width();
    let buttons_width = measure_width(ui, "device actions", |ui| buttons(ui, &mut None));
    let widest = |text: &str| T_CAP.galley(ui, text, color, None).size().x;
    let max_content = widest(count);
    let min_content = count.split_whitespace().map(widest).fold(0.0, f32::max);
    // Two 8px gaps around the `.sp`.
    let room = width - buttons_width - 2.0 * SPACE_2;
    let count_width = room.clamp(min_content, max_content);
    let galley = T_CAP.galley(ui, count, color, Some(count_width));
    let height = galley.size().y.max(button::HEIGHT_SMALL);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    buttons(&mut row, intent);
    let x = rect.left() + buttons_width + 2.0 * SPACE_2 + (room - count_width).max(0.0);
    let at = pos2(x, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
}

/// Totals, the storage `.stack`, and the newest four packages in a `.tbl`.
fn packages(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let s = ws.storage();
    let figures = [
        ("Total packages", ws.packages.len().to_string()),
        ("Storage used", format_size(s.capacity_mb - s.free_mb)),
        ("Available", s.room(s.free_mb)),
    ];
    let cells = auto_fit(ui.available_width(), FIGURE_MIN, SPACE_2_5, figures.len());
    stretch_row(ui, "figures", &cells, |i, ui, _| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        caption(ui, figures[i].0);
        text::text(ui, typography::T_SEC_NUM, p.text, &figures[i].1);
    });
    ui.add_space(SPACE_3_5);
    let segments = [
        ("Packages", s.packages_mb, p.primary),
        ("Backups", s.backups_mb, colors::INFO),
        ("Other", s.other_mb, p.border2),
        ("Available", s.free_mb, p.surface2),
    ];
    stack_with_legend(
        ui,
        &segments.map(|(l, mb, color)| {
            let size = if l == "Available" {
                s.room(mb)
            } else {
                format_size(mb)
            };
            (s.percent(mb), (color, l, size))
        }),
    );
    ui.add_space(SPACE_3_5);
    let rows: Vec<_> = ws.packages.iter().take(PACKAGE_ROWS).collect();
    let cols = [Col::AUTO, Col::NUM, Col::AUTO, Col::AUTO];
    Table::new(&cols, rows.len()).show(
        ui,
        |ui, c| {
            table::th(ui, ["Package", "Size", "Created", "Validation"][c]);
        },
        |ui, r, c| {
            let pkg = rows[r];
            match c {
                0 => {
                    if button::link(ui, &pkg.name, T_NAME.size, p.text, true).clicked() {
                        // PLACEHOLDER: the Package Manager opens on its library until
                        // package details land.
                        *intent = route(Page::Packages, "");
                    }
                }
                1 => {
                    table::td_num(ui, &format_size(pkg.size_mb));
                }
                2 => {
                    let date: String = pkg.created.chars().take(DATE_CHARS).collect();
                    table::td(ui, p.text2, date.trim_end());
                }
                _ => {
                    let (tone, icon, label) = match pkg.validation {
                        Validation::Valid => (Tone::Ok, Icon::Shieldcheck, "Valid"),
                        Validation::Unverified => (Tone::Warn, Icon::Alert, "Unverified"),
                        Validation::Failed => (Tone::Err, Icon::Xc, "Failed check"),
                    };
                    table::td_badge(ui, tone, Some(icon), label);
                }
            }
        },
    );
}

/// The newest six events on a `.tl`, then View migration history.
fn activity(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let events: Vec<_> = ws.activity.iter().take(ACTIVITY_ROWS).collect();
    for (i, e) in events.iter().enumerate() {
        let (tone, icon, label) = match e.kind {
            EventKind::Ok => (Tone::Ok, Icon::Checkc, "Completed"),
            EventKind::Warn => (Tone::Warn, Icon::Alert, "Warning"),
            EventKind::Err => (Tone::Err, Icon::Xc, "Error"),
            EventKind::Info => (Tone::Info, Icon::Info, "Info"),
        };
        surface::timeline_item(ui, tone, icon, SMALL_ICON, i + 1 == events.len(), |ui| {
            ui.set_width(ui.available_width());
            text::text(ui, typography::T_BODY13, p.text, &e.text);
            caption(ui, &format!("{} · {label} · {}", e.time, e.reference));
        });
    }
    ui.add_space(SPACE_3);
    if Button::new("View migration history")
        .small()
        .kind(Kind::Ghost)
        .show(ui)
        .clicked()
    {
        // PLACEHOLDER: the Job Center's History tab waits for its page.
        *intent = route(Page::Jobs, "");
    }
}

/// CPU, RAM, disk, and network with sparklines; the agent and background jobs; the
/// GPU temperature (unavailable unless the sensor is exposed) and how fresh it all is.
fn system(ui: &mut Ui, ws: &WorkspaceState) {
    let p = theme::palette(ui);
    let m = &ws.metrics;
    // A metric with no sample has not been read: it is not zero.
    let shown = |metric: &Metric, text: String| {
        if metric.samples.is_empty() {
            "Unavailable".to_owned()
        } else {
            text
        }
    };
    let pct = |metric: &Metric| shown(metric, format!("{}%", metric.current().round()));
    let rows = [
        ("CPU", Icon::Cpu, pct(&m.cpu), &m.cpu, colors::INFO),
        (
            "RAM",
            Icon::Ram,
            shown(&m.ram, format!("{} of {} GB", pct(&m.ram), m.ram_total_gb)),
            &m.ram,
            p.primary,
        ),
        (
            "Disk activity",
            Icon::Drive,
            pct(&m.disk),
            &m.disk,
            colors::WARNING,
        ),
        (
            "Network",
            Icon::Wifi,
            shown(&m.network, format!("{} Mbps", m.network.current().round())),
            &m.network,
            colors::SUCCESS,
        ),
    ];
    ui.spacing_mut().item_spacing = vec2(0.0, SPACE_3);
    for (label, icon, value, metric, color) in rows {
        let width = ui.available_width();
        // The label and the value (which may wrap) decide the row height; the sparkline
        // is centered on it.
        let g_label = T_CAP.galley(ui, label, p.text3, None);
        let g_value = typography::T_METRIC.galley(ui, &value, p.text, Some(METRIC_VALUE_WIDTH));
        let column = g_label.size().y + g_value.size().y;
        let (rect, _) =
            ui.allocate_exact_size(vec2(width, column.max(SPARK_HEIGHT)), Sense::hover());
        let cy = rect.center().y;
        let icon_rect = Rect::from_min_size(
            pos2(rect.left(), cy - METRIC_ICON / 2.0),
            Vec2::splat(METRIC_ICON),
        );
        icons::paint(ui.painter(), icon_rect, icon, p.text3);
        // `.row{gap:12px}`: the icon's box, the label and value, the sparkline.
        let x = rect.left() + METRIC_ICON_BOX + SPACE_3;
        let top = cy - column / 2.0;
        let value_top = top + g_label.size().y;
        ui.painter().galley(pos2(x, top), g_label, p.text3);
        ui.painter().galley(pos2(x, value_top), g_value, p.text);
        let spark = Rect::from_min_max(
            pos2(x + METRIC_VALUE_WIDTH + SPACE_3, cy - SPARK_HEIGHT / 2.0),
            pos2(rect.right(), cy + SPARK_HEIGHT / 2.0),
        );
        sparkline(ui, spark, metric, color);
    }
    surface::hr(ui);
    let tasks = &ws.background_tasks;
    let agent = &ws.agent;
    let agent_line = if agent.version.is_empty() {
        "Not installed".to_owned()
    } else {
        format!(
            "{} · v{} · started {}",
            if agent.running { "Running" } else { "Stopped" },
            agent.version,
            agent.started
        )
    };
    let tasks_line = tasks.join(", ");
    let items = [
        (
            if agent.running { Tone::Ok } else { Tone::Err },
            Icon::Shieldcheck,
            "MigrateX Agent".to_owned(),
            agent_line.as_str(),
        ),
        (
            Tone::Neutral,
            Icon::Layers,
            format!("Background jobs: {}", tasks.len()),
            tasks_line.as_str(),
        ),
    ];
    let cells = auto_fit(ui.available_width(), AGENT_MIN, SPACE_2_5, items.len());
    // `.g2{gap:10px}`: its rows are 10 apart, inside the body's 12px spacing.
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = SPACE_2_5;
        for (r, chunk) in items.chunks(cells.len()).enumerate() {
            stretch_row(ui, ("agent", r), &cells[..chunk.len()], |i, ui, height| {
                let (tone, icon, title, sub) = &chunk[i];
                let h = height.unwrap_or(0.0);
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), h),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_height(h);
                        ui.spacing_mut().item_spacing = vec2(SPACE_2_5, 0.0);
                        surface::ico(ui, *tone, *icon, ICO, ICO_GLYPH);
                        // As tall as its two texts, so the row centers it: a
                        // plain `vertical` takes the row's height and starts at top.
                        let wide = ui.available_width();
                        let tall = T_NAME.galley(ui, title, p.text, Some(wide)).size().y
                            + T_CAP.galley(ui, sub, p.text3, Some(wide)).size().y;
                        ui.allocate_ui_with_layout(
                            vec2(wide, tall),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                text::text(ui, T_NAME, p.text, title);
                                caption(ui, sub);
                            },
                        );
                    },
                );
            });
        }
    });
    let gpu = match m.gpu_temperature_c {
        Some(c) => format!("{}°C", c.round()),
        None => "Unavailable (sensor not exposed)".to_owned(),
    };
    let fresh = if ws.tick.is_multiple_of(2) {
        "just now"
    } else {
        "1 s ago"
    };
    // `…updated {{w.fresh}}.`: the binding and the period are items of their own.
    if m.cpu.samples.is_empty() {
        let note = format!("GPU temperature: {gpu}.");
        icon_caption(ui, Icon::Info, NOTE_ICON, &[&note]);
    } else {
        let note = format!("GPU temperature: {gpu}. Simulated metrics · updated");
        icon_caption(ui, Icon::Info, NOTE_ICON, &[&note, fresh, "."]);
    }
}

/// `svg.spark`: the samples on the 120×32 view box stretched to `rect`, 2px in from its
/// top and bottom, a 1.6px line over a 12% fill down to the bottom edge.
fn sparkline(ui: &Ui, rect: Rect, metric: &Metric, color: Color32) {
    let n = metric.samples.len();
    if n < 2 {
        return;
    }
    let scale = rect.size() / SPARK_VIEW;
    let span = SPARK_VIEW.y - 2.0 * SPARK_INSET;
    let points: Vec<_> = metric
        .samples
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = i as f32 * SPARK_VIEW.x / (n - 1) as f32;
            let y = SPARK_VIEW.y - SPARK_INSET - v.min(metric.max) / metric.max * span;
            rect.min + vec2(x * scale.x, y * scale.y)
        })
        .collect();
    // The area is not convex: one quad per segment, down to the bottom edge.
    let fill = color.gamma_multiply(SPARK_FILL);
    let mut mesh = Mesh::default();
    for pair in points.windows(2) {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(pair[0], fill);
        mesh.colored_vertex(pair[1], fill);
        mesh.colored_vertex(pos2(pair[1].x, rect.bottom()), fill);
        mesh.colored_vertex(pos2(pair[0].x, rect.bottom()), fill);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    let painter = ui.painter();
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(points, Stroke::new(SPARK_STROKE, color)));
}

/// Seven full-width `.btn` rows, 6 apart: icon, label, and the unread count on View
/// Notifications.
fn quick(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1_5);
    let unread = ws.unread_notifications;
    let actions: [(&str, Icon, Kind, usize, Option<Intent>); 7] = [
        (
            "New Migration",
            Icon::Plus,
            Kind::Primary,
            0,
            Some(Intent::NewMigration),
        ),
        (
            "Manage Devices",
            Icon::Devices,
            Kind::Default,
            0,
            route(Page::Devices, "manager"),
        ),
        (
            "Package Manager",
            Icon::Package,
            Kind::Default,
            0,
            route(Page::Packages, ""),
        ),
        (
            "View Notifications",
            Icon::Bell,
            Kind::Default,
            unread,
            route(Page::Notifications, ""),
        ),
        // PLACEHOLDER: the Job Center's History tab waits for its page.
        (
            "Migration History",
            Icon::History,
            Kind::Default,
            0,
            route(Page::Jobs, ""),
        ),
        (
            "System Diagnostics",
            Icon::Activity,
            Kind::Default,
            0,
            route(Page::Devices, "diagnostics"),
        ),
        (
            "Settings",
            Icon::Settings,
            Kind::Default,
            0,
            route(Page::Settings, ""),
        ),
    ];
    for (label, icon, kind, count, action) in actions {
        if wide_button(ui, label, icon, kind, count).clicked() {
            *intent = action;
        }
    }
}

/// `.btn` stretched to the width with its content at the start
/// (`justify-content:flex-start`): a 15px icon, the label, and a `.count` at the end.
fn wide_button(ui: &mut Ui, label: &str, icon: Icon, kind: Kind, count: usize) -> Response {
    let p = theme::palette(ui);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), button::HEIGHT), Sense::click());
    if count == 0 {
        button_name(&response, label);
    }
    if ui.is_rect_visible(rect) {
        let c = kind.colors(p, response.hovered());
        let painter = ui.painter();
        let radius = CornerRadius::same(button::RADIUS);
        painter.rect_filled(rect, radius, c.fill);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(HAIRLINE, c.border),
            StrokeKind::Inside,
        );
        let x = rect.left() + BUTTON_INSET;
        let icon_rect = Rect::from_min_size(
            pos2(x, rect.center().y - QUICK_ICON / 2.0),
            Vec2::splat(QUICK_ICON),
        );
        icons::paint(painter, icon_rect, icon, c.content);
        let g = T_BUTTON.galley(ui, label, c.content, None);
        let at = pos2(
            x + QUICK_ICON + SPACE_1_5,
            rect.center().y - g.size().y / 2.0,
        );
        painter.galley(at, g, c.content);
        if response.has_focus() {
            focus_ring(painter, rect, button::RADIUS);
        }
    }
    if count > 0 {
        button_name(&response, &format!("{label}, {count} unread"));
        let at = Rect::from_min_max(rect.min, rect.max - vec2(BUTTON_INSET, 0.0));
        let mut end = ui.new_child(
            UiBuilder::new()
                .max_rect(at)
                .layout(Layout::right_to_left(Align::Center)),
        );
        badge::count(&mut end, &count.to_string());
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The running or paused job with its progress and controls, or a way to start one.
fn active_job(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let Some(job) = ws.active_job() else {
        empty_line(
            ui,
            "No job is running. Start a migration to monitor it here.",
            Some(("New Migration", Intent::NewMigration)),
            intent,
        );
        return;
    };
    let paused = job.status == JobStatus::Paused;
    let pct = job.pct.round();
    ui.spacing_mut().item_spacing = vec2(0.0, SPACE_3);
    surface::row(ui, T_PCT.line_height.unwrap_or_default(), SPACE_2, |ui| {
        text::text(ui, T_NAME, p.text, &job.id);
        let tone = if paused { Tone::Warn } else { Tone::Info };
        badge::badge(ui, tone, None, job.status.label());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text::text(ui, T_PCT, p.text, &format!("{pct}%"));
        });
    });
    text::text(ui, typography::T_SUB, p.text2, &job.title);
    surface::bar(
        ui,
        pct,
        if paused { Tone::Warn } else { Tone::Neutral },
        true,
    );
    surface::row(ui, button::HEIGHT_SMALL, SPACE_2, |ui| {
        let (icon, label) = if paused {
            (Icon::Play, "Resume")
        } else {
            (Icon::Pause, "Pause")
        };
        if Button::new(label)
            .icon(icon, SMALL_ICON)
            .small()
            .show(ui)
            .clicked()
        {
            *intent = Some(Intent::SetPaused {
                job: job.id.clone(),
                paused: !paused,
            });
        }
        if Button::new("Open progress")
            .small()
            .kind(Kind::Ghost)
            .show(ui)
            .clicked()
        {
            *intent = Some(Intent::OpenJob {
                job: job.id.clone(),
                sub: "progress",
            });
        }
    });
}

/// `.empty` with `padding:16px`: a `.t-sub` line and an optional small primary button.
fn empty_line(
    ui: &mut Ui,
    line: &str,
    action: Option<(&str, Intent)>,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    Frame::new()
        .inner_margin(Margin::same(SPACE_4 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
                let g = typography::T_SUB.centered(ui, line, p.text2, ui.available_width());
                let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter()
                    .galley(rect.min - g.rect.min.to_vec2(), g, p.text2);
                if let Some((label, action)) = action
                    && Button::new(label).small().primary().show(ui).clicked()
                {
                    *intent = Some(action);
                }
            });
        });
}

/// One Needs Attention row: tone, icon, title, caption, button label, and its intent.
type AttentionRow = (Tone, Icon, String, String, &'static str, Option<Intent>);

/// Interrupted jobs, packages that failed or never ran a check, and plugin updates, each
/// with a way to act on it.
fn attention(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let mut rows: Vec<AttentionRow> = Vec::new();
    for j in ws
        .jobs
        .iter()
        .filter(|j| j.status == JobStatus::Interrupted)
    {
        rows.push((
            Tone::Warn,
            Icon::Undo,
            format!("{} was interrupted", j.id),
            format!("Checkpoint at {}% is available.", j.checkpoint),
            "Recover",
            Some(Intent::OpenJob {
                job: j.id.clone(),
                sub: "recovery",
            }),
        ));
    }
    for pkg in ws
        .packages
        .iter()
        .filter(|p| p.validation != Validation::Valid)
    {
        let failed = pkg.validation == Validation::Failed;
        rows.push((
            if failed { Tone::Err } else { Tone::Warn },
            Icon::Shieldcheck,
            pkg.name.clone(),
            if failed {
                "Integrity check failed.".to_owned()
            } else if ws.simulated {
                "Never validated.".to_owned()
            } else {
                // A check without the passphrase leaves encrypted files unread.
                "Not fully checked.".to_owned()
            },
            "Open",
            route(Page::Packages, ""),
        ));
    }
    for u in &ws.plugin_updates {
        rows.push((
            Tone::Info,
            Icon::Plugins,
            format!("{} {}", u.name, u.version),
            "Update needs your approval.".to_owned(),
            "Review",
            route(Page::Plugins, ""),
        ));
    }
    if rows.is_empty() {
        empty_line(ui, "Nothing needs your attention.", None, intent);
        return;
    }
    ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
    for (tone, icon, title, sub, label, action) in rows {
        ico_row(
            ui,
            Sense::hover(),
            (tone, icon, ATTENTION_GLYPH),
            (&title, &sub),
            |ui| {
                if Button::new(label).small().show(ui).clicked() {
                    *intent = action.clone();
                }
            },
        );
    }
}
