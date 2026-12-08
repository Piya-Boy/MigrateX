//! Customize mode (`Dashboard.dc.html`, `{{edit}}`): the callout with the hidden
//! widgets and Reset layout, each widget's size picker and move, hide, and remove
//! buttons, drag and drop between widgets, and the empty state.

use eframe::egui::{CursorIcon, Rect, Response, Sense, Stroke, Ui, vec2};

use super::layout::{Layout, Slot, Span, Visibility, WidgetId};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form::{self, Item};
use crate::ui::components::{BINDING, Lead, button_name, dashed_rect, overlay, surface, text};
use crate::ui::pages::Intent;
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{CARD_RADIUS, SPACE_1_5, SPACE_2};
use crate::ui::theme::typography::{self, Run};

/// `.icon-btn` in a card header: 26px with a 14px icon.
const TOOL_SIDE: f32 = 26.0;
const TOOL_ICON: f32 = 14.0;
/// The hidden-widget chips' eye, `size="12"`; Reset layout's undo, `size="13"`.
const CHIP_ICON: f32 = 12.0;
const RESET_ICON: f32 = 13.0;
/// `.widget.drag{opacity:.45}`.
pub(super) const DRAG_OPACITY: f32 = 0.45;
/// `.widget.over{outline:2px dashed var(--primary);outline-offset:2px}`.
const OUTLINE_WIDTH: f32 = 2.0;
const OUTLINE_OFFSET: f32 = 2.0;

const INTRO: &str = " Drag the grip to reorder, or use the arrows. Pick a size, hide, or remove a widget. Changes save automatically.";
const RESET_TOAST: &str = "Dashboard layout reset to default.";

/// One change to the layout, applied after the frame's drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    Span(WidgetId, Span),
    Shift(WidgetId, isize),
    Visibility(WidgetId, Visibility),
    Move(WidgetId, WidgetId),
    Reset,
}

impl Change {
    /// Applies it; a reset also says so in a toast (`dashReset`).
    pub(super) fn apply(self, layout: &mut Layout) -> Option<Intent> {
        match self {
            Change::Span(id, span) => layout.set_span(id, span),
            Change::Shift(id, dir) => layout.shift(id, dir),
            Change::Visibility(id, v) => layout.set_visibility(id, v),
            Change::Move(from, to) => layout.move_to(from, to),
            Change::Reset => {
                *layout = Layout::default();
                return Some(Intent::Inform(RESET_TOAST));
            }
        }
        None
    }
}

/// `.callout.info`: what Customize does, then `Hidden:` and a chip per hidden widget,
/// and Reset layout, wrapping 6 apart.
pub(super) fn callout(ui: &mut Ui, layout: &Layout, change: &mut Option<Change>) {
    surface::callout(ui, Tone::Info, Icon::Sliders, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
        surface::callout_text(
            ui,
            &[Run::bold("Customizing the dashboard."), Run::plain(INTRO)],
        );
        let hidden: Vec<WidgetId> = layout.with(Visibility::Hidden).collect();
        // `Hidden:` when any, a chip per hidden widget, then Reset layout.
        let lead = usize::from(!hidden.is_empty());
        let color = theme::palette(ui).text3;
        surface::wrap_row(ui, SPACE_1_5, lead + hidden.len() + 1, |i, ui| {
            if i < lead {
                text::text(ui, typography::T_CAP, color, "Hidden:");
            } else if let Some(&id) = hidden.get(i - lead) {
                let label = format!("Show{BINDING}{}", id.title());
                let icon = Some(Lead::Icon(Icon::Eye, CHIP_ICON));
                let chip = badge::chip(ui, &label, icon, false);
                button_name(&chip, &format!("Show {}", id.title()));
                if chip.clicked() {
                    *change = Some(Change::Visibility(id, Visibility::Shown));
                }
            } else if reset_button(ui, false).clicked() {
                *change = Some(Change::Reset);
            }
        });
    });
}

/// Reset layout: small with its undo icon in the callout, primary in the empty state.
fn reset_button(ui: &mut Ui, primary: bool) -> Response {
    if primary {
        Button::new("Reset layout").primary().show(ui)
    } else {
        Button::new("Reset layout")
            .icon(Icon::Undo, RESET_ICON)
            .small()
            .show(ui)
    }
}

/// `.card > .empty`, when no widget is shown.
pub(super) fn empty(ui: &mut Ui, change: &mut Option<Change>) {
    surface::card(ui, |ui| {
        surface::empty(
            ui,
            Icon::Grid,
            Tone::Neutral,
            "No widgets on the dashboard",
            "Add a widget or reset the layout to the default.",
            |ui| {
                if reset_button(ui, true).clicked() {
                    *change = Some(Change::Reset);
                }
            },
        );
    });
}

/// `.grip`: 16px in `text3`, with the grab cursor.
pub(super) fn grip(ui: &mut Ui, size: f32) {
    let color = theme::palette(ui).text3;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    icons::paint(ui.painter(), rect, Icon::Grip, color);
    overlay::tip(ui, &response, "Drag to reorder", overlay::TipSide::Below);
    response.on_hover_cursor(CursorIcon::Grab);
}

/// The header's edit tools, in order: the size `.seg` (S, M, L, XL), then 26px
/// buttons to move earlier and later, hide, and remove.
pub(super) fn tools(ui: &mut Ui, slot: Slot, change: &mut Option<Change>) {
    let id = slot.id;
    let items = Span::ALL.map(|s| {
        let (label, title) = s.label();
        Item::new(label).title(title)
    });
    let mut selected = Span::ALL.iter().position(|s| *s == slot.span).unwrap_or(0);
    if form::seg(ui, &mut selected, &items).changed() {
        *change = Some(Change::Span(id, Span::ALL[selected]));
    }
    let tool = |ui: &mut Ui, icon: Icon, label: &str| {
        let r = button::icon_button_sized(ui, icon, TOOL_ICON, TOOL_SIDE);
        button_name(&r, label);
        overlay::tip(ui, &r, label, overlay::TipSide::Below);
        r.clicked()
    };
    if tool(ui, Icon::ArrowU, "Move earlier") {
        *change = Some(Change::Shift(id, -1));
    }
    if tool(ui, Icon::ArrowD, "Move later") {
        *change = Some(Change::Shift(id, 1));
    }
    if tool(ui, Icon::Eyeoff, "Hide widget") {
        *change = Some(Change::Visibility(id, Visibility::Hidden));
    }
    if tool(ui, Icon::X, "Remove widget") {
        *change = Some(Change::Visibility(id, Visibility::Removed));
    }
}

/// `.widget.over`: a 2px dashed `primary` outline 2px outside the card, following its
/// rounded corners.
pub(super) fn drop_outline(ui: &Ui, card: Rect) {
    let color = theme::palette(ui).primary;
    let out = OUTLINE_OFFSET + OUTLINE_WIDTH / 2.0;
    let radius = f32::from(CARD_RADIUS) + out;
    dashed_rect(
        ui.painter(),
        card.expand(out),
        radius,
        Stroke::new(OUTLINE_WIDTH, color),
    );
}
