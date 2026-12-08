//! The Dashboard (`design/mockups/Dashboard.dc.html`, `DESIGN.md` §6): the page header
//! and the `.dash` grid of widgets, fed by the workspace (simulated, and labeled so).

pub mod layout;
mod widgets;

use std::fmt::Debug;
use std::hash::Hash;

use eframe::egui::{
    Align, Layout as EguiLayout, Rect, RectAlign, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};

use self::layout::{Layout, Visibility, WidgetId};
use super::Intent;
use crate::application::services::workspace::WorkspaceState;
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::{Lead, overlay, surface, text};
use crate::ui::theme::colors;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{SPACE_1, SPACE_2, SPACE_4};
use crate::ui::theme::{self, typography};

/// `.dash`: 12 columns, 16 apart, rows 16 apart.
const COLUMNS: usize = 12;
const GAP: f32 = SPACE_4;
/// `.page{gap:20px}` between the header and the grid.
const PAGE_GAP: f32 = 20.0;
/// `.ph{gap:16px}` between the title block and the actions.
const HEADER_GAP: f32 = SPACE_4;
/// Header button icons, `size="14"`; the Add widget menu, `width:240px`.
const HEADER_ICON: f32 = 14.0;
const ADD_MENU_WIDTH: f32 = 240.0;
/// The card header's 16px icon on the title's 20px line.
const WIDGET_ICON: f32 = 16.0;
const WIDGET_HEADER_HEIGHT: f32 = 20.0;
/// `section.card` border, inside its rect.
const CARD_BORDER: f32 = 1.0;
const CUSTOMIZE_NOT_BUILT: &str = "Customize mode is not built yet";
const SUBTITLE: &str = "Overview of migrations, devices, packages and this PC. Data shown is simulated and refreshes every second.";

/// The Dashboard's view state.
#[derive(Default)]
pub struct DashboardPage {
    pub layout: Layout,
}

/// Draws the Dashboard; returns what the user asked for.
pub fn show(ui: &mut Ui, page: &mut DashboardPage, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    header(ui, page, &mut intent);
    grid(ui, &page.layout, ws, &mut intent);
    intent
}

/// `.ph`: the title and subtitle, then the actions at the end of the row; when both do
/// not fit, the actions wrap to a line of their own (`flex-wrap:wrap`).
fn header(ui: &mut Ui, page: &mut DashboardPage, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let title_width = typography::T_SUB
        .galley(ui, SUBTITLE, p.text2, None)
        .size()
        .x
        .max(
            typography::T_PAGE
                .galley(ui, "Dashboard", p.text, None)
                .size()
                .x,
        );
    let actions_width = measure_width(ui, "ph-measure", |ui| actions(ui, page, &mut None));
    let one_line = title_width + HEADER_GAP + actions_width <= width;
    let top = ui.cursor().top();
    let left = ui.cursor().left();
    let block = ui.allocate_ui_with_layout(
        vec2(title_width.min(width), 0.0),
        EguiLayout::top_down(Align::Min),
        |ui| {
            ui.set_width(title_width.min(width));
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1);
            text::text(ui, typography::T_PAGE, p.text, "Dashboard");
            text::text(ui, typography::T_SUB, p.text2, SUBTITLE);
        },
    );
    let actions_rect = if one_line {
        Rect::from_min_size(
            pos2(left + width - actions_width, top),
            vec2(actions_width, button::HEIGHT),
        )
    } else {
        let y = block.response.rect.bottom() + HEADER_GAP;
        Rect::from_min_size(pos2(left, y), vec2(actions_width, button::HEIGHT))
    };
    let mut row = ui.new_child(
        UiBuilder::new()
            .id_salt("ph-actions")
            .max_rect(actions_rect)
            .layout(EguiLayout::left_to_right(Align::Center)),
    );
    actions(&mut row, page, intent);
    let bottom = block.response.rect.bottom().max(actions_rect.bottom());
    ui.allocate_rect(
        Rect::from_min_max(pos2(left, top), pos2(left + width, bottom)),
        Sense::hover(),
    );
}

/// `.ph-a`: Add widget (when a widget is removed), Customize, New Migration; 8 apart.
fn actions(ui: &mut Ui, page: &mut DashboardPage, intent: &mut Option<Intent>) {
    ui.spacing_mut().item_spacing = vec2(SPACE_2, 0.0);
    let removed: Vec<WidgetId> = page.layout.with(Visibility::Removed).collect();
    if !removed.is_empty() {
        let add = Button::new("Add widget")
            .icon(Icon::Plus, HEADER_ICON)
            .show(ui);
        overlay::menu(&add, ADD_MENU_WIDTH, RectAlign::BOTTOM_END, |ui| {
            overlay::menu_heading(ui, "Removed widgets");
            for id in &removed {
                if overlay::menu_item(ui, Some(id.icon()), id.title(), false).clicked() {
                    page.layout.set_visibility(*id, Visibility::Shown);
                }
            }
        });
    }
    // PLACEHOLDER: Customize mode (sizes, order, hide, remove, reset) is the next slice.
    let customize = Button::new("Customize")
        .icon(Icon::Sliders, HEADER_ICON)
        .show(ui);
    overlay::tip(ui, &customize, CUSTOMIZE_NOT_BUILT, overlay::TipSide::Below);
    if customize.clicked() {
        *intent = Some(Intent::NotBuilt(CUSTOMIZE_NOT_BUILT));
    }
    if Button::new("New Migration")
        .icon(Icon::Plus, HEADER_ICON)
        .primary()
        .show(ui)
        .clicked()
    {
        *intent = Some(Intent::NewMigration);
    }
}

/// The width `add` takes in a row, from a hidden pass.
fn measure_width(ui: &mut Ui, salt: impl Hash + Debug, add: impl FnOnce(&mut Ui)) -> f32 {
    let rect = Rect::from_min_size(ui.cursor().min, vec2(f32::INFINITY, 0.0));
    let mut m = ui.new_child(
        UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(EguiLayout::left_to_right(Align::Center))
            .invisible(),
    );
    add(&mut m);
    m.min_rect().width()
}

/// Cells side by side, each `(x offset, width)`, all as tall as the tallest: a CSS grid
/// row (`align-items:stretch`). `add(i, ui, height)` draws cell `i`; `height` is `None`
/// in the hidden pass that measures it, then the row height.
pub(super) fn stretch_row(
    ui: &mut Ui,
    salt: impl Hash + Debug + Copy,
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
                .layout(EguiLayout::top_down(Align::Min))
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
                .layout(EguiLayout::top_down(Align::Min)),
        );
        add(i, &mut c, Some(height));
    }
    let right = cells.iter().map(|(x, w)| x + w).fold(0.0, f32::max);
    ui.allocate_rect(
        Rect::from_min_size(origin, vec2(right, height)),
        Sense::hover(),
    );
}

/// `.dash`: widgets in order, each `span` columns wide, starting a new row when it does
/// not fit in the current one (no dense packing).
fn grid(ui: &mut Ui, layout: &Layout, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let width = ui.available_width();
    let column = (width - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let mut rows: Vec<Vec<(WidgetId, f32, f32)>> = Vec::new();
    let mut used = COLUMNS;
    for slot in layout.shown() {
        let span = slot.span.columns(width);
        if used + span > COLUMNS {
            rows.push(Vec::new());
            used = 0;
        }
        let x = used as f32 * (column + GAP);
        let w = span as f32 * column + (span - 1) as f32 * GAP;
        if let Some(row) = rows.last_mut() {
            row.push((slot.id, x, w));
        }
        used += span;
    }
    ui.spacing_mut().item_spacing = vec2(0.0, GAP);
    for row in &rows {
        let cells: Vec<(f32, f32)> = row.iter().map(|&(_, x, w)| (x, w)).collect();
        stretch_row(ui, ("dash", row[0].0 as u8), &cells, |i, ui, height| {
            let id = row[i].0;
            let mut asked = None;
            widget(ui, id, height, ws, &mut asked);
            // Only the visible pass acts.
            if height.is_some() && asked.is_some() {
                *intent = asked;
            }
        });
    }
}

/// `section.card.widget`: the header (icon, title, Live badge) and the body, stretched
/// to `height` (the border box) when given.
fn widget(
    ui: &mut Ui,
    id: WidgetId,
    height: Option<f32>,
    ws: &WorkspaceState,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    surface::card(ui, |ui| {
        if let Some(h) = height {
            ui.set_min_height(h - 2.0 * CARD_BORDER);
        }
        surface::card_header(ui, WIDGET_HEADER_HEIGHT, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(WIDGET_ICON), Sense::hover());
            icons::paint(ui.painter(), rect, id.icon(), p.text3);
            surface::card_title(ui, id.title());
            if id.live() {
                ui.with_layout(EguiLayout::right_to_left(Align::Center), |ui| {
                    badge::badge(ui, Tone::Info, Some(Lead::Dot(colors::INFO)), "Live");
                });
            }
        });
        surface::card_body(ui, false, |ui| widgets::body(ui, id, ws, intent));
    });
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Context, Event, Modifiers, PointerButton, Pos2, RawInput, ThemePreference, UiBuilder, pos2,
        vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::components::DOT;
    use crate::ui::navigation::{Page, Route};
    use crate::ui::theme::colors::LIGHT;

    /// The probe's `.page` (`dash_probe.py` at a 1176px viewport): 1152 wide.
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    /// One frame of the Dashboard at the top left of a `width` page, on the fixture at
    /// tick 0.
    fn frame(
        ctx: &Context,
        page: &mut DashboardPage,
        width: f32,
        events: Vec<Event>,
    ) -> (Vec<Shape>, Option<Intent>) {
        let ws = SimulatedWorkspace::new(1);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0));
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(screen)
                    .layout(EguiLayout::top_down(Align::Min)),
            );
            col.set_width(width);
            intent = show(&mut col, page, ws.state());
        });
        out.textures_delta.clear();
        (out.shapes.into_iter().map(|c| c.shape).collect(), intent)
    }

    fn settle(ctx: &Context, page: &mut DashboardPage, width: f32) -> Vec<Shape> {
        frame(ctx, page, width, vec![]);
        frame(ctx, page, width, vec![]).0
    }

    /// Press and release at `at`; what the page asked for on release.
    fn click(ctx: &Context, page: &mut DashboardPage, at: Pos2) -> Option<Intent> {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, page, PAGE, vec![Event::PointerMoved(at)]);
        frame(ctx, page, PAGE, vec![button(true)]);
        frame(ctx, page, PAGE, vec![button(false)]).1
    }

    fn all_shown() -> DashboardPage {
        let mut page = DashboardPage::default();
        for id in WidgetId::ALL {
            page.layout.set_visibility(id, Visibility::Shown);
        }
        page
    }

    /// Widget cards: the `surface` fill inside a 1px border, taller than any control.
    fn cards(shapes: &[Shape]) -> Vec<[f32; 4]> {
        rects(shapes)
            .into_iter()
            .filter(|r| r.fill == LIGHT.surface && r.stroke.width == 1.0 && r.rect.height() > 250.0)
            .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
            .collect()
    }

    fn rects(shapes: &[Shape]) -> Vec<eframe::egui::epaint::RectShape> {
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

    fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
        fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                Shape::Text(t) => out.push((
                    t.galley.text().to_owned(),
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

    fn text(shapes: &[Shape], label: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .find(|t| t.0 == label)
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("no {label}"))
    }

    fn assert_near(actual: &[f32], expected: &[f32], tolerance: f32) {
        assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() <= tolerance, "{actual:?} vs {expected:?}");
        }
    }

    /// The default layout's grid: rows of 2 and 2 and 2, each as tall as its tallest
    /// widget (`section.widget` boxes from the probe).
    #[test]
    fn the_default_grid_matches_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), PAGE);
        let expected = [
            [0.0, 74.0, 568.0, 373.0],
            [584.0, 74.0, 568.0, 373.0],
            [0.0, 463.0, 762.66, 374.0],
            [778.66, 463.0, 373.34, 374.0],
            [0.0, 853.0, 568.0, 394.0],
            [584.0, 853.0, 568.0, 394.0],
        ];
        let cards = cards(&shapes);
        assert_eq!(cards.len(), expected.len(), "{cards:?}");
        for (card, e) in cards.iter().zip(expected) {
            assert_near(card, &e, 0.01);
        }
    }

    /// The header, the card headers, and the widget bodies sit where the probe has them.
    #[test]
    fn widget_contents_match_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), PAGE);
        let at = |label: &str| {
            let r = text(&shapes, label);
            [r.left(), r.top()]
        };
        assert_near(&at("Dashboard"), &[0.0, 0.0], 0.01);
        assert_near(&[text(&shapes, "Dashboard").height()], &[32.0], 0.01);
        assert_near(&at("Migration Overview"), &[41.0, 89.0], 0.01);
        assert_near(&at("Quick Actions"), &[819.66, 478.0], 0.01);
        assert_near(&at("System Status"), &[625.0, 868.0], 0.01);
        // `.stat b`: below a wrapped caption, and below a one-line one.
        assert_near(&at("9"), &[30.0, 174.0], 0.01);
        assert_near(&at("2 queued"), &[166.0, 192.0], 0.01);
        // Device rows: the name, 53 apart.
        assert_near(&at("WORKSTATION-OLD"), &[643.0, 133.0], 0.01);
        assert_near(&at("NAS-DS920"), &[643.0, 345.0], 0.01);
        // Package figures (`.t-sec`) and the table's first cell (`td` + 12, centered).
        assert_near(&at("383.6 GB"), &[263.22, 530.0], 0.01);
        // `table-layout:auto` widths follow the text widths: within 0.2.
        assert_near(&at("29 Nov 2026"), &[410.38, 663.5], 0.2);
        // System values (`b.t-num`); RAM wraps in its 96px column.
        for (label, y) in [("31%", 920.0), ("60% of 32 GB", 968.0), ("9%", 1036.0)] {
            assert_near(&[at(label)[0], at(label)[1]], &[633.0, y], 0.01);
        }
        assert_near(&[text(&shapes, "60% of 32 GB").height()], &[40.0], 0.01);
        // The agent and the GPU note come from the workspace; tick 0 is "just now".
        text(&shapes, "Running · v0.9.2 · started on demand");
        text(&shapes, "Background jobs: 3");
        // `updated {{w.fresh}}.`: three flex items; Edge shrinks "just now" to 46.86 at
        // 1078.67, and it wraps to two lines.
        text(
            &shapes,
            "GPU temperature: Unavailable (sensor not exposed). Simulated metrics · updated",
        );
        let fresh = text(&shapes, "just now");
        assert_near(
            &[fresh.left(), fresh.top(), fresh.height()],
            &[1078.67, 1193.0, 32.0],
            0.05,
        );
        // The timeline: the newest item first, 50 apart.
        assert_near(
            &at("MX-2038 interrupted at 61%. Checkpoint cp-12 saved."),
            &[53.0, 904.0],
            0.01,
        );
        assert_near(
            &at("MX-2040 started: Documents to NAS-DS920."),
            &[53.0, 1154.0],
            0.01,
        );
        let rects = rects(&shapes);
        let find = |pred: &dyn Fn(&eframe::egui::epaint::RectShape) -> bool| {
            rects
                .iter()
                .find(|r| pred(r))
                .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
                .expect("rect")
        };
        // `.count` on View Notifications.
        assert_near(
            &find(&|r| r.fill == colors::ERROR && r.rect.width() == 18.0),
            &[1104.0, 635.0, 18.0, 18.0],
            0.01,
        );
        // Quick Actions: the first and the last full-width button.
        assert_near(
            &find(&|r| r.fill == LIGHT.primary && r.rect.height() == 32.0 && r.rect.top() > 400.0),
            &[795.66, 514.0, 339.34, 32.0],
            0.01,
        );
        // Header buttons (`.ph-a`), the last at the end of the row.
        assert_near(
            &find(&|r| r.fill == LIGHT.primary && r.rect.top() == 0.0),
            &[1015.58, 0.0, 136.42, 32.0],
            0.05,
        );
        // Small buttons depend on the label's width.
        let discover = find(&|r| r.rect.height() == 28.0 && r.rect.left() == 601.0);
        assert_near(&discover, &[601.0, 402.0, 147.44, 28.0], 0.1);
    }

    /// The storage bar fills the track: segments shrink with `flex-shrink:1` to make room
    /// for the 2px gaps.
    #[test]
    fn the_storage_stack_shrinks_like_flex_items() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), PAGE);
        let widths: Vec<f32> = rects(&shapes)
            .iter()
            .filter(|r| r.rect.top() == 570.0 && r.rect.height() == 10.0)
            .map(|r| r.rect.width())
            .collect();
        // The track, then Packages, Backups, Other, Available.
        assert_near(&widths, &[728.66, 69.19, 54.03, 147.48, 451.95], 0.05);
    }

    /// The overview legend: a dot, 4px, the label, then 12px to the next item. Edge's
    /// dots sit at 17, 96.25, 193.45, 279.78, and 422.5.
    #[test]
    fn the_legend_spaces_its_items_like_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), PAGE);
        let lefts: Vec<f32> = [
            "Running",
            "Completed",
            "Warnings",
            "Failed / interrupted",
            "Queued",
        ]
        .iter()
        .map(|l| {
            // The legend row, not the tiles' captions.
            let r = texts(&shapes)
                .into_iter()
                .find(|t| t.0 == *l && t.1.top() == 267.0)
                .map(|t| t.1)
                .unwrap_or_else(|| panic!("no {l} in the legend"));
            r.left() - DOT - SPACE_1
        })
        .collect();
        assert_near(&lefts, &[17.0, 96.25, 193.45, 279.78, 422.5], 0.1);
        // The figures, 4 past their labels: "1" at 79.36, "2" at 174.13.
        let figures: Vec<f32> = texts(&shapes)
            .into_iter()
            .filter(|t| t.1.top() == 267.0 && (t.0 == "1" || t.0 == "2"))
            .map(|t| t.1.left())
            .take(2)
            .collect();
        assert_near(&figures, &[79.36, 174.13], 0.1);
    }

    /// Active Job and Needs Attention, added from the menu, fill a fourth row.
    #[test]
    fn the_optional_widgets_match_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut all_shown(), PAGE);
        let cards = cards(&shapes);
        assert_eq!(cards.len(), 8);
        assert_near(&cards[6], &[0.0, 1263.0, 568.0, 304.0], 0.01);
        assert_near(&cards[7], &[584.0, 1263.0, 568.0, 304.0], 0.01);
        let at = |label: &str| {
            let r = text(&shapes, label);
            [r.left(), r.top()]
        };
        assert_near(&at("MX-2041"), &[17.0, 1314.0], 0.01);
        assert_near(&at("43%"), &[519.09, 1314.0], 0.05);
        assert_near(&at("Dev workstation to STUDIO-PC"), &[17.0, 1346.0], 0.01);
        assert_near(&at("MX-2038 was interrupted"), &[643.0, 1322.0], 0.01);
        assert_near(
            &at("Checkpoint at 60% is available."),
            &[643.0, 1342.0],
            0.01,
        );
        assert_near(
            &at("docker-image-exporter 0.3.1-beta"),
            &[643.0, 1505.0],
            0.01,
        );
        // The attention rows' `.ico`s, 61 apart: warn, warn, err, info.
        let icos: Vec<f32> = rects(&shapes)
            .iter()
            .filter(|r| r.rect.left() == 601.0 && r.rect.width() == 32.0 && r.rect.top() > 1263.0)
            .map(|r| r.rect.top())
            .collect();
        assert_near(&icos, &[1324.0, 1385.0, 1446.0, 1507.0], 0.01);
    }

    /// `@container (max-width:980px)` halves small and medium widgets and widens large
    /// ones; `(max-width:620px)` stacks every widget.
    #[test]
    fn narrow_pages_reflow_the_grid() {
        let ctx = ctx();
        let xw = |width: f32| -> Vec<[f32; 2]> {
            cards(&settle(&ctx, &mut DashboardPage::default(), width))
                .iter()
                .map(|c| [c[0], c[2]])
                .collect()
        };
        // 900: column 60.33; six columns are 442.
        let half = 442.0;
        let expected = [
            [0.0, half],
            [458.0, half],
            [0.0, 900.0],
            [0.0, half],
            [458.0, half],
            [0.0, half],
        ];
        let got = xw(900.0);
        assert_eq!(got.len(), 6);
        for (g, e) in got.iter().zip(expected) {
            assert_near(g, &e, 0.01);
        }
        for g in xw(600.0) {
            assert_near(&g, &[0.0, 600.0], 0.01);
        }
    }

    /// The app's minimum window leaves a 672px page, inside the ≤980 container query:
    /// Edge's board at that width (`board_probe.py … 696`).
    #[test]
    fn the_minimum_page_matches_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), 672.0);
        let expected = [
            [0.0, 140.0, 328.0, 553.0],
            [344.0, 140.0, 328.0, 553.0],
            [0.0, 709.0, 672.0, 374.0],
            [0.0, 1099.0, 328.0, 514.0],
            [344.0, 1099.0, 328.0, 514.0],
            [0.0, 1629.0, 328.0, 451.0],
        ];
        let got = cards(&shapes);
        assert_eq!(got.len(), expected.len(), "{got:?}");
        for (g, e) in got.iter().zip(expected) {
            assert_near(g, &e, 0.01);
        }
        let top = |label: &str| text(&shapes, label).top();
        // Device rows grow with their wrapped names and captions: 73, 89, 89, 69, 89.
        let subs: Vec<f32> = [
            "Source · 192.168.1.24",
            "Source · 192.168.1.37",
            "Destination · 192.168.1.41",
            "Destination · 169.254.18.5",
            "Storage · 192.168.1.5",
        ]
        .map(top)
        .to_vec();
        assert_near(&subs, &[239.0, 312.0, 401.0, 470.0, 559.0], 0.01);
        // The count keeps its longest word's width and runs past the card, four lines.
        let count = text(&shapes, "5 online · 1 offline");
        assert_near(
            &[count.left(), count.top(), count.height()],
            &[656.36, 612.0, 64.0],
            0.05,
        );
        // `.g2` rows 10 apart; the note's items shrink to 236.14, 24.39, and 3.47.
        assert_near(&[top("Background jobs: 3")], &[1951.0], 0.01);
        let fresh = text(&shapes, "just now");
        assert_near(
            &[fresh.left(), fresh.top(), fresh.height()],
            &[277.14, 2023.0, 32.0],
            0.05,
        );
        // The legend wraps 12 below its first line.
        assert_near(
            &[
                text(&shapes, "Queued").left() - DOT - SPACE_1,
                top("Queued"),
            ],
            &[159.72, 451.0],
            0.05,
        );
    }

    /// Active Job and Needs Attention at the 672px page (Edge, all widgets shown).
    #[test]
    fn the_optional_widgets_match_the_probe_on_the_minimum_page() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut all_shown(), 672.0);
        let cards = cards(&shapes);
        assert_eq!(cards.len(), 8);
        assert_near(&cards[6], &[344.0, 1629.0, 328.0, 451.0], 0.01);
        assert_near(&cards[7], &[0.0, 2096.0, 328.0, 340.0], 0.01);
        // In Needs Attention, not the package table above it.
        let top = |label: &str| {
            texts(&shapes)
                .into_iter()
                .find(|t| t.0 == label && t.1.top() > 2096.0)
                .map(|t| t.1.top())
                .unwrap_or_else(|| panic!("no {label} in Needs Attention"))
        };
        // Attention rows grow with their wrapped captions and names: 77, 61, 61, 77.
        let names: Vec<f32> = [
            "MX-2038 was interrupted",
            "laptop-baseline-2026-10",
            "studio-pc-config",
            "docker-image-exporter 0.3.1-beta",
        ]
        .map(top)
        .to_vec();
        assert_near(&names, &[2155.0, 2232.0, 2293.0, 2354.0], 0.01);
        // Buttons centered on their rows: Edge's 28px buttons at 2167 and 2368.
        assert_near(&[text(&shapes, "Recover").center().y], &[2181.0], 0.05);
        assert_near(&[text(&shapes, "Review").center().y], &[2382.0], 0.05);
        // Active Job's buttons at 1764, the second at 448.14.
        assert_near(&[text(&shapes, "Pause").center().y], &[1778.0], 0.05);
        let label = text(&shapes, "Open progress");
        let button = rects(&shapes)
            .into_iter()
            .find(|r| r.rect.height() == 28.0 && r.rect.contains(label.center()))
            .expect("Open progress button");
        assert_near(&[button.rect.left()], &[448.14], 0.05);
    }

    /// When the title and the actions do not fit side by side, the actions wrap below.
    #[test]
    fn the_header_actions_wrap_on_a_narrow_page() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut DashboardPage::default(), 900.0);
        let sub = text(&shapes, SUBTITLE);
        let customize = text(&shapes, "Customize");
        assert!(customize.top() > sub.bottom() + HEADER_GAP, "{customize:?}");
    }

    #[test]
    fn buttons_ask_the_shell_to_act() {
        let ctx = ctx();
        let mut page = DashboardPage::default();
        settle(&ctx, &mut page, PAGE);
        assert_eq!(
            click(&ctx, &mut page, pos2(1080.0, 16.0)),
            Some(Intent::NewMigration)
        );
        // Customize is a marked placeholder: it says so.
        assert_eq!(
            click(&ctx, &mut page, pos2(950.0, 16.0)),
            Some(Intent::NotBuilt(CUSTOMIZE_NOT_BUILT))
        );
        // Quick Actions: Settings, the last button.
        assert_eq!(
            click(&ctx, &mut page, pos2(965.0, 758.0)),
            Some(Intent::Go(Route::page(Page::Settings)))
        );
        // A device row opens Devices.
        assert_eq!(
            click(&ctx, &mut page, pos2(800.0, 150.0)),
            Some(Intent::Go(Route::new(Page::Devices, "details")))
        );

        let mut page = all_shown();
        settle(&ctx, &mut page, PAGE);
        assert_eq!(
            click(&ctx, &mut page, pos2(50.0, 1412.0)),
            Some(Intent::SetPaused {
                job: "MX-2041".to_owned(),
                paused: true
            })
        );
    }

    /// Custom click targets carry their `<button>` text as their name.
    #[test]
    fn click_targets_have_accessible_names() {
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut page = DashboardPage::default();
        frame(&ctx, &mut page, PAGE, vec![]);
        let ws = SimulatedWorkspace::new(1);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 1600.0));
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                show(ui, &mut page, ws.state());
            },
        );
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        for name in [
            "Total migrations: 9",
            "Running: 1",
            "WORKSTATION-OLD, Online",
            "DEV-LAPTOP-2022, Offline",
            "Settings",
            "View Notifications, 4 unread",
        ] {
            assert!(labels.iter().any(|l| l == name), "{name} in {labels:?}");
        }
    }

    /// Add widget lists the removed widgets; choosing one shows it at its place.
    #[test]
    fn add_widget_restores_a_removed_widget() {
        let ctx = ctx();
        let mut page = DashboardPage::default();
        settle(&ctx, &mut page, PAGE);
        assert_eq!(click(&ctx, &mut page, pos2(829.0, 16.0)), None);
        let shapes = frame(&ctx, &mut page, PAGE, vec![]).0;
        let item = text(&shapes, "Needs Attention").center();
        assert!(texts(&shapes).iter().any(|t| t.0 == "Active Job"));
        click(&ctx, &mut page, item);
        assert_eq!(
            page.layout.with(Visibility::Removed).collect::<Vec<_>>(),
            vec![WidgetId::ActiveJob]
        );
        let shapes = settle(&ctx, &mut page, PAGE);
        assert_eq!(cards(&shapes).len(), 7);
        assert!(
            texts(&shapes)
                .iter()
                .any(|t| t.0 == "MX-2038 was interrupted")
        );
    }
}
