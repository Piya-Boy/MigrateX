//! The Dashboard (`design/mockups/Dashboard.dc.html`, `DESIGN.md` §6): the page header
//! and the `.dash` grid of widgets, fed by the workspace (simulated, and labeled so).

mod customize;
pub mod layout;
mod widgets;

use std::fmt::Debug;
use std::hash::Hash;

use eframe::egui::{
    Align, CursorIcon, Id, Layout as EguiLayout, Rect, RectAlign, Sense, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use self::customize::Change;
use self::layout::{Layout, Slot, Visibility, WidgetId};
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
/// The card header's 16px icon on the title's 20px line; in Customize mode the 32px
/// `.seg` sets the line.
const WIDGET_ICON: f32 = 16.0;
const WIDGET_HEADER_HEIGHT: f32 = 20.0;
pub(super) const EDIT_HEADER_HEIGHT: f32 = 32.0;
/// How far past its wrap width egui keeps text on one row.
const EGUI_WRAP_SLACK: f32 = 1.0;
/// `.card-h{gap:8px}`.
const HEADER_ITEM_GAP: f32 = SPACE_2;
/// `section.card` border, inside its rect.
const CARD_BORDER: f32 = 1.0;
const SUBTITLE: &str = "Overview of migrations, devices, packages and this PC. Data shown is simulated and refreshes every second.";

/// The Dashboard's view state.
#[derive(Default)]
pub struct DashboardPage {
    pub layout: Layout,
    /// Customize mode.
    edit: bool,
    /// The widget being dragged, and the one under the pointer while it is.
    drag: Option<WidgetId>,
    over: Option<WidgetId>,
}

/// Draws the Dashboard; returns what the user asked for.
pub fn show(ui: &mut Ui, page: &mut DashboardPage, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    let mut change = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    header(ui, page, &mut intent);
    if page.edit {
        customize::callout(ui, &page.layout, &mut change);
    }
    if page.layout.shown().next().is_none() {
        customize::empty(ui, &mut change);
    }
    grid(ui, page, ws, &mut intent, &mut change);
    drop_dragged(ui, page, &mut change);
    if let Some(inform) = change.and_then(|c| c.apply(&mut page.layout)) {
        intent = Some(inform);
    }
    intent
}

/// Ends a drag on release: a drop on another widget moves the dragged one there
/// (`dashMove`); anywhere else it stays.
fn drop_dragged(ui: &Ui, page: &mut DashboardPage, change: &mut Option<Change>) {
    let Some(from) = page.drag else {
        return;
    };
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    if ui.input(|i| !i.pointer.any_down()) {
        if let Some(to) = page.over.filter(|to| *to != from) {
            *change = Some(Change::Move(from, to));
        }
        page.drag = None;
        page.over = None;
    }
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
    let (label, icon) = if page.edit {
        ("Done", Icon::Check)
    } else {
        ("Customize", Icon::Sliders)
    };
    let mut toggle = Button::new(label).icon(icon, HEADER_ICON);
    if page.edit {
        toggle = toggle.primary();
    }
    if toggle.show(ui).clicked() {
        page.edit = !page.edit;
        page.drag = None;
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
    // Only the width counts; a right-to-left cursor has no finite left edge.
    let rect = Rect::from_min_size(ui.max_rect().min, vec2(f32::INFINITY, 0.0));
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
fn grid(
    ui: &mut Ui,
    page: &mut DashboardPage,
    ws: &WorkspaceState,
    intent: &mut Option<Intent>,
    change: &mut Option<Change>,
) {
    let width = ui.available_width();
    let column = (width - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let mut rows: Vec<Vec<(Slot, f32, f32)>> = Vec::new();
    let mut used = COLUMNS;
    for slot in page.layout.shown() {
        let span = slot.span.columns(width);
        if used + span > COLUMNS {
            rows.push(Vec::new());
            used = 0;
        }
        let x = used as f32 * (column + GAP);
        let w = span as f32 * column + (span - 1) as f32 * GAP;
        if let Some(row) = rows.last_mut() {
            row.push((*slot, x, w));
        }
        used += span;
    }
    let mut over = None;
    ui.spacing_mut().item_spacing = vec2(0.0, GAP);
    for row in &rows {
        let cells: Vec<(f32, f32)> = row.iter().map(|&(_, x, w)| (x, w)).collect();
        stretch_row(ui, ("dash", row[0].0.id as u8), &cells, |i, ui, height| {
            let slot = row[i].0;
            let mut asked = None;
            let mut changed = None;
            if height.is_some() && page.edit {
                drag_target(ui, page, slot.id, &mut over);
            }
            widget(ui, slot, height, ws, page.edit, &mut asked, &mut changed);
            if height.is_some() && page.edit && page.drag.is_some() && page.over == Some(slot.id) {
                customize::drop_outline(ui, ui.max_rect());
            }
            // Only the visible pass acts.
            if height.is_some() {
                *intent = asked.or(intent.take());
                *change = changed.or(change.take());
            }
        });
    }
    if page.drag.is_some() {
        page.over = over;
    }
}

/// In Customize mode a whole widget is draggable (`draggable="true"`): the card's rect
/// takes drags not claimed by a control in it. Notes the widget under a drag, and dims
/// the one being dragged.
fn drag_target(ui: &mut Ui, page: &mut DashboardPage, id: WidgetId, over: &mut Option<WidgetId>) {
    let rect = ui.max_rect();
    let response = ui.interact(rect, Id::unique(("dash-drag", id as u8)), Sense::drag());
    if response.drag_started() {
        page.drag = Some(id);
    }
    if let Some(from) = page.drag {
        if from == id {
            ui.set_opacity(customize::DRAG_OPACITY);
        } else if ui.rect_contains_pointer(rect) {
            *over = Some(id);
        }
    }
}

/// `section.card.widget`: the header (icon, title, Live badge, and in Customize mode
/// the grip and the edit tools) and the body, stretched to `height` (the border box)
/// when given.
fn widget(
    ui: &mut Ui,
    slot: Slot,
    height: Option<f32>,
    ws: &WorkspaceState,
    edit: bool,
    intent: &mut Option<Intent>,
    change: &mut Option<Change>,
) {
    let p = theme::palette(ui);
    let id = slot.id;
    surface::card(ui, |ui| {
        if let Some(h) = height {
            ui.set_min_height(h - 2.0 * CARD_BORDER);
        }
        let header = HeaderLayout::new(ui, slot, edit);
        // Tools that run past the card's edge must not widen the card's body: lay the
        // header out in a child and take only the card's width from it.
        let origin = ui.cursor().min;
        let width = ui.available_width();
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(origin, vec2(width, f32::INFINITY)))
                .layout(EguiLayout::top_down(Align::Min)),
        );
        surface::card_header(&mut row, header.height, |ui| {
            if edit {
                customize::grip(ui, WIDGET_ICON);
            }
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(WIDGET_ICON), Sense::hover());
            icons::paint(ui.painter(), rect, id.icon(), p.text3);
            let title = typography::T_CARD.galley(ui, id.title(), p.text, header.wrap);
            let (rect, _) =
                ui.allocate_exact_size(vec2(header.title, title.size().y), Sense::hover());
            ui.painter().galley(rect.min, title, p.text);
            if header.trailing > 0.0 {
                // `.sp`: what the title leaves; then the Live badge and the edit tools,
                // past the card's edge when they do not fit.
                // `add_space` takes no item gap of its own: add the one after the `.sp`.
                ui.add_space(header.spacer + HEADER_ITEM_GAP);
                header_end(ui, slot, edit, change);
            }
        });
        let used = vec2(width, row.min_rect().height());
        ui.allocate_rect(Rect::from_min_size(origin, used), Sense::hover());
        surface::card_body(ui, false, |ui| widgets::body(ui, id, ws, intent));
    });
}

/// The card header's end: the Live badge, then the edit tools.
fn header_end(ui: &mut Ui, slot: Slot, edit: bool, change: &mut Option<Change>) {
    if slot.id.live() {
        badge::badge(ui, Tone::Info, Some(Lead::Dot(colors::INFO)), "Live");
    }
    if edit {
        customize::tools(ui, slot, change);
    }
}

/// A card header row as flex items 8 apart: the grip and the icon keep their size, the
/// `.sp` takes what is left, and only the title shrinks, down to its longest word,
/// wrapping (`.card-h`). The row is as tall as the wrapped title when that is taller.
struct HeaderLayout {
    height: f32,
    /// The title's width, and its wrap width when it shrinks.
    title: f32,
    wrap: Option<f32>,
    /// The `.sp`'s width, and the badge and tools' together (0 without either).
    spacer: f32,
    trailing: f32,
}

impl HeaderLayout {
    fn new(ui: &mut Ui, slot: Slot, edit: bool) -> Self {
        let p = theme::palette(ui);
        let gap = HEADER_ITEM_GAP;
        let row = ui.available_width() - 2.0 * f32::from(surface::CARD_PADDING);
        let trailing = if slot.id.live() || edit {
            measure_width(ui, ("card-h", slot.id as u8), |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                header_end(ui, slot, edit, &mut None);
            })
        } else {
            0.0
        };
        let grip = if edit { WIDGET_ICON + gap } else { 0.0 };
        // The `.sp` and the end group each come one gap after what precedes them.
        let end = if trailing > 0.0 {
            2.0 * gap + trailing
        } else {
            0.0
        };
        let room = row - grip - WIDGET_ICON - gap - end;
        let measure = |text: &str| typography::T_CARD.galley(ui, text, p.text, None).size();
        let natural = measure(slot.id.title());
        let longest_word = slot
            .id
            .title()
            .split_whitespace()
            .map(|w| measure(w).x)
            .fold(0.0, f32::max);
        let title = room.clamp(longest_word, natural.x.max(longest_word));
        // A line's trailing space hangs past the browser's line end, but egui wraps a
        // space that does not fit onto a row of its own: give it room for one. A title
        // shrunk by less than a space must still break, and egui keeps a row up to a
        // pixel past its wrap width: stay a pixel inside that, never below the longest
        // word.
        let space = measure("x x").x - measure("xx").x;
        let wrap = (title < natural.x).then(|| {
            (title + space)
                .min(natural.x - EGUI_WRAP_SLACK - widgets::SHRUNK_WRAP_INSET)
                .max(longest_word)
        });
        let lines = typography::T_CARD
            .galley(ui, slot.id.title(), p.text, wrap)
            .size()
            .y;
        let base = if edit {
            EDIT_HEADER_HEIGHT
        } else {
            WIDGET_HEADER_HEIGHT
        };
        Self {
            height: base.max(lines),
            title,
            wrap,
            spacer: (room - title).max(0.0),
            trailing,
        }
    }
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
    use crate::ui::pages::dashboard::layout::Span;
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

    fn editing() -> DashboardPage {
        let mut page = DashboardPage {
            edit: true,
            ..Default::default()
        };
        page.layout
            .set_visibility(WidgetId::Quick, Visibility::Hidden);
        page
    }

    /// Customize mode with Quick Actions hidden, against Edge's board with
    /// `edit: true` (`board_probe.py … 1176 --replace "edit: false" "edit: true"`).
    #[test]
    fn customize_mode_matches_the_probe() {
        let ctx = ctx();
        let shapes = settle(&ctx, &mut editing(), PAGE);
        let all = rects(&shapes);
        let rect_at = |left: f32, top: f32| {
            all.iter()
                .find(|r| (r.rect.left() - left).abs() < 0.2 && (r.rect.top() - top).abs() < 0.05)
                .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
                .unwrap_or_else(|| panic!("nothing at {left},{top}"))
        };
        // `.callout.info` under the header, 20 apart from it and the grid.
        assert_near(&rect_at(0.0, 74.0), &[0.0, 74.0, 1152.0, 80.0], 0.01);
        let at = |label: &str| {
            let r = text(&shapes, label);
            [r.left(), r.top()]
        };
        assert_near(&at("Hidden:"), &[41.0, 119.0], 0.01);
        // `Show {{h.title}}`: two items 4 apart; the chip 26 high, Reset 6 after it.
        assert_near(&rect_at(91.06, 114.0), &[91.06, 114.0, 162.97, 26.0], 0.05);
        assert_near(&rect_at(260.03, 113.0), &[260.03, 113.0, 117.2, 28.0], 0.05);
        // The grid moves down; card headers are 32 high, so cards grow by 12.
        let expected = [
            [0.0, 174.0, 568.0, 385.0],
            [584.0, 174.0, 568.0, 385.0],
            [0.0, 575.0, 762.66, 386.0],
            [0.0, 977.0, 568.0, 406.0],
            [584.0, 977.0, 568.0, 406.0],
        ];
        for (g, e) in cards(&shapes).iter().zip(expected) {
            assert_near(g, &e, 0.01);
        }
        // Grip, icon, title; the `.seg` with M on; ↑ ↓ hide remove, 8 apart.
        assert_near(&at("Migration Overview"), &[65.0, 195.0], 0.01);
        // The S, M, L, XL glyphs run 0.06px narrower in egui.
        assert_near(&rect_at(282.28, 189.0), &[282.28, 189.0, 132.72, 32.0], 0.1);
        assert_near(&rect_at(315.05, 192.0), &[315.05, 192.0, 30.95, 26.0], 0.1);
        for x in [423.0, 457.0, 491.0, 525.0] {
            assert_near(&rect_at(x, 192.0), &[x, 192.0, 26.0, 26.0], 0.01);
        }
        // A live widget keeps its badge before the `.seg` (0.06 narrower, as above).
        assert_near(&rect_at(222.75, 998.0), &[222.75, 998.0, 51.53, 20.0], 0.1);
        // Done (primary) where Customize was, after Add widget.
        assert_near(&at("Done"), &[961.88, 8.0], 0.05);
    }

    /// A Small card in Customize mode: the title shrinks to "Actions" and wraps, the
    /// header grows to 40, and the tools run past the card's edge (Edge, default layout).
    #[test]
    fn a_narrow_header_wraps_its_title_like_the_probe() {
        let ctx = ctx();
        let mut page = DashboardPage {
            edit: true,
            ..Default::default()
        };
        let shapes = settle(&ctx, &mut page, PAGE);
        let title = text(&shapes, "Quick Actions");
        assert_near(
            &[title.left(), title.top(), title.height()],
            &[843.66, 590.0, 40.0],
            0.05,
        );
        let boxes: Vec<[f32; 4]> = rects(&shapes)
            .iter()
            .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
            .collect();
        // The body keeps the card's width: New Migration ends 17 inside it.
        let label = texts(&shapes)
            .into_iter()
            .find(|t| t.0 == "New Migration" && t.1.top() > 600.0)
            .expect("Quick Actions' New Migration")
            .1;
        let button = rects(&shapes)
            .into_iter()
            .filter(|r| r.rect.contains(label.center()) && r.rect.height() >= 28.0)
            .map(|r| r.rect)
            .min_by(|a, b| a.width().total_cmp(&b.width()))
            .expect("New Migration button");
        assert!((button.right() - 1135.0).abs() < 0.01, "{button:?}");
        // Hide at 1119.89; Remove follows at 1153.89, past the 1152px test screen.
        for e in [[911.17, 594.0, 132.72, 32.0], [1119.89, 597.0, 26.0, 26.0]] {
            assert!(
                boxes
                    .iter()
                    .any(|b| b.iter().zip(e).all(|(a, e)| (a - e).abs() <= 0.1)),
                "no box at {e:?}"
            );
        }
    }

    /// Customize mode on the 672 page: titles wrap beside the tools, so headers grow
    /// to 40 and the cards by 20 (Edge, `board_probe.py … 696`, default layout).
    #[test]
    fn customize_mode_matches_the_probe_on_the_minimum_page() {
        let ctx = ctx();
        let mut page = DashboardPage {
            edit: true,
            ..Default::default()
        };
        let shapes = settle(&ctx, &mut page, 672.0);
        let expected = [
            [0.0, 258.0, 328.0, 573.0],
            [344.0, 258.0, 328.0, 573.0],
            [0.0, 847.0, 672.0, 386.0],
            [0.0, 1249.0, 328.0, 534.0],
            [344.0, 1249.0, 328.0, 534.0],
            [0.0, 1799.0, 328.0, 471.0],
        ];
        let got = cards(&shapes);
        assert_eq!(got.len(), expected.len(), "{got:?}");
        for (g, e) in got.iter().zip(expected) {
            assert_near(g, &e, 0.01);
        }
        let boxes: Vec<[f32; 4]> = rects(&shapes)
            .iter()
            .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
            .collect();
        for e in [
            [0.0, 140.0, 672.0, 98.0],
            [41.0, 197.0, 117.2, 28.0],
            [145.5, 277.0, 132.72, 32.0],
            [386.28, 862.0, 132.72, 32.0],
            [132.52, 1268.0, 132.72, 32.0],
        ] {
            assert!(
                boxes
                    .iter()
                    .any(|b| b.iter().zip(e).all(|(a, e)| (a - e).abs() <= 0.1)),
                "no box at {e:?}"
            );
        }
    }

    /// A title shrunk by less than a space still wraps: at a 1010 page "Migration
    /// Overview" gives up 2px and breaks, the header grows to 40 and the row to 393
    /// (Edge, `board_probe.py … 1034`).
    #[test]
    fn a_title_shrunk_by_a_little_still_wraps() {
        let ctx = ctx();
        let mut page = DashboardPage {
            edit: true,
            ..Default::default()
        };
        let shapes = settle(&ctx, &mut page, 1010.0);
        for label in ["Migration Overview", "Connected Devices"] {
            assert_near(&[text(&shapes, label).height()], &[40.0], 0.01);
        }
        assert_near(&cards(&shapes)[0], &[0.0, 222.0, 497.0, 393.0], 0.01);
    }

    /// Press at `from`, move to `to` in steps, release; what the page asked for.
    fn drag(ctx: &Context, page: &mut DashboardPage, from: Pos2, to: Pos2) -> Option<Intent> {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, page, PAGE, vec![Event::PointerMoved(from)]);
        frame(ctx, page, PAGE, vec![button(from, true)]);
        for k in 1..=4 {
            let at = from + (to - from) * (k as f32 / 4.0);
            frame(ctx, page, PAGE, vec![Event::PointerMoved(at)]);
        }
        frame(ctx, page, PAGE, vec![]);
        frame(ctx, page, PAGE, vec![button(to, false)]).1
    }

    fn order(page: &DashboardPage) -> Vec<WidgetId> {
        page.layout.shown().map(|s| s.id).collect()
    }

    fn span_of(page: &DashboardPage, id: WidgetId) -> Span {
        page.layout
            .shown()
            .find(|s| s.id == id)
            .expect("shown")
            .span
    }

    /// Each header tool changes its widget; the chip shows a hidden one again; Reset
    /// layout restores the default and says so; Done leaves Customize mode.
    #[test]
    fn customize_tools_change_the_layout() {
        let ctx = ctx();
        let header = 205.0;
        let fresh = || {
            let mut page = editing();
            settle(&ctx, &mut page, PAGE);
            page
        };
        let mut page = fresh();
        click(&ctx, &mut page, pos2(361.0, header));
        assert_eq!(span_of(&page, WidgetId::Overview), Span::Large);
        let mut page = fresh();
        click(&ctx, &mut page, pos2(470.0, header));
        assert_eq!(order(&page)[..2], [WidgetId::Devices, WidgetId::Overview]);
        // Devices' ↑ (1007): earlier, before Overview.
        let mut page = fresh();
        click(&ctx, &mut page, pos2(1020.0, header));
        assert_eq!(order(&page)[..2], [WidgetId::Devices, WidgetId::Overview]);
        let mut page = fresh();
        click(&ctx, &mut page, pos2(504.0, header));
        assert_eq!(
            page.layout.with(Visibility::Hidden).collect::<Vec<_>>(),
            [WidgetId::Overview, WidgetId::Quick]
        );
        let mut page = fresh();
        click(&ctx, &mut page, pos2(538.0, header));
        assert!(
            page.layout
                .with(Visibility::Removed)
                .any(|id| id == WidgetId::Overview)
        );
        let mut page = fresh();
        click(&ctx, &mut page, pos2(170.0, 127.0));
        assert!(order(&page).contains(&WidgetId::Quick));
        let mut page = fresh();
        assert_eq!(
            click(&ctx, &mut page, pos2(318.0, 127.0)),
            Some(Intent::Inform("Dashboard layout reset to default."))
        );
        assert_eq!(page.layout, Layout::default());
        let mut page = fresh();
        click(&ctx, &mut page, pos2(965.0, 16.0));
        assert!(!page.edit);
    }

    /// Customize starts from the header; a widget dragged onto another takes its place
    /// (`dashMove`); dropped on no widget, it stays.
    #[test]
    fn dragging_a_widget_moves_it() {
        let ctx = ctx();
        let mut page = DashboardPage::default();
        settle(&ctx, &mut page, PAGE);
        // Not in Customize mode: a drag does nothing.
        drag(&ctx, &mut page, pos2(300.0, 300.0), pos2(800.0, 300.0));
        assert_eq!(order(&page)[0], WidgetId::Overview);
        click(&ctx, &mut page, pos2(950.0, 16.0));
        assert!(page.edit);
        settle(&ctx, &mut page, PAGE);
        drag(&ctx, &mut page, pos2(300.0, 400.0), pos2(800.0, 400.0));
        assert_eq!(order(&page)[..2], [WidgetId::Devices, WidgetId::Overview]);
        assert_eq!(page.drag, None);
        // Released in the gap between rows: no move.
        settle(&ctx, &mut page, PAGE);
        drag(&ctx, &mut page, pos2(300.0, 400.0), pos2(300.0, 567.0));
        assert_eq!(order(&page)[..2], [WidgetId::Devices, WidgetId::Overview]);
    }

    /// While dragging, the dragged card is dimmed and the target gets a dashed outline.
    #[test]
    fn a_drag_dims_its_widget_and_outlines_the_target() {
        let ctx = ctx();
        let mut page = editing();
        settle(&ctx, &mut page, PAGE);
        page.drag = Some(WidgetId::Overview);
        page.over = Some(WidgetId::Devices);
        // One frame: with no button down, the drag ends after it.
        let shapes = frame(&ctx, &mut page, PAGE, vec![]).0;
        assert_eq!(page.drag, None);
        let primary = LIGHT.primary;
        let dashes = |s: &Shape| matches!(s, Shape::LineSegment { stroke, .. } if stroke.color == primary && stroke.width == 2.0);
        let outline: Vec<Pos2> = shapes
            .iter()
            .filter(|s| dashes(s))
            .flat_map(|s| match s {
                Shape::LineSegment { points, .. } => points.to_vec(),
                _ => vec![],
            })
            .collect();
        assert!(!outline.is_empty(), "no outline");
        // Dashes as long as the 2px line is wide, times three: 6 on, 6 off.
        let longest = outline
            .chunks(2)
            .map(|d| d[0].distance(d[1]))
            .fold(0.0, f32::max);
        assert!((longest - 6.0).abs() < 0.01, "{longest}");
        let left = outline.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        // `outline-offset:2px` and 2px wide: centered 3 outside the card.
        assert!((left - (584.0 - 3.0)).abs() < 0.01, "{left}");
        let card = rects(&shapes)
            .into_iter()
            .find(|r| r.rect.left() == 0.0 && r.rect.top() == 174.0 && r.rect.height() > 250.0)
            .expect("dragged card");
        assert_eq!(
            card.fill.a(),
            (255.0 * customize::DRAG_OPACITY).round() as u8
        );
    }

    /// With every widget hidden, `.empty` offers Reset layout.
    #[test]
    fn an_empty_dashboard_offers_a_reset() {
        let ctx = ctx();
        let mut page = editing();
        for id in WidgetId::ALL {
            page.layout.set_visibility(id, Visibility::Hidden);
        }
        let shapes = settle(&ctx, &mut page, PAGE);
        // Edge with every widget hidden: the chips wrap to a second line (26 + 6 + 28),
        // and `.card > .empty` follows 20 below.
        let boxes: Vec<[f32; 4]> = rects(&shapes)
            .iter()
            .map(|r| [r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height()])
            .collect();
        for e in [
            [0.0, 74.0, 1152.0, 112.0],
            [91.06, 113.0, 198.03, 26.0],
            [41.0, 146.0, 165.98, 26.0],
            [544.33, 145.0, 117.2, 28.0],
            [0.0, 206.0, 1152.0, 216.0],
            [556.0, 247.0, 40.0, 40.0],
            [524.89, 349.0, 102.2, 32.0],
        ] {
            assert!(
                boxes
                    .iter()
                    .any(|b| b.iter().zip(e).all(|(a, e)| (a - e).abs() <= 0.1)),
                "no box at {e:?}"
            );
        }
        let title = text(&shapes, "No widgets on the dashboard");
        assert!((title.top() - 295.0).abs() < 0.01, "{title:?}");
        let reset = texts(&shapes)
            .into_iter()
            .filter(|t| t.0 == "Reset layout")
            .map(|t| t.1)
            .next_back()
            .expect("empty state's reset");
        assert_eq!(
            click(&ctx, &mut page, reset.center()),
            Some(Intent::Inform("Dashboard layout reset to default."))
        );
        assert_eq!(page.layout, Layout::default());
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

    /// Customize mode's icon buttons and size picks are named by their `title`.
    #[test]
    fn customize_tools_have_accessible_names() {
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut page = editing();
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
            "Move earlier",
            "Move later",
            "Hide widget",
            "Remove widget",
            "Small",
            "Full width",
            "Show Quick Actions",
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
