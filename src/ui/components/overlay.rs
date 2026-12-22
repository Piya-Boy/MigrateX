//! Floating surfaces from `shared.css`: `.menu` (with `.mh` headings and `.sep` lines),
//! `.toast` and the `.toasts` stack, and `.tip` tooltips.

use eframe::egui::{
    Align, Align2, Area, Context, CornerRadius, CursorIcon, Frame, Id, InnerResponse, LayerId,
    Layout, Margin, Modal, ModalResponse, Order, Painter, Popup, PopupCloseBehavior, Pos2, Rect,
    RectAlign, Response, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, pos2,
    vec2,
};

use super::badge::Tone;
use super::surface::{self, ico};
use super::text::text;
use super::{BORDER, button};
use crate::ui::theme::colors::{self, Palette};
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::{self, TextSpec};
use crate::ui::theme::{self};

/// `.menu{min-width:200px}`.
pub const MENU_MIN_WIDTH: f32 = 200.0;
/// `.menu button` height and padding.
const ITEM_HEIGHT: f32 = 32.0;
const ITEM_PAD: f32 = 10.0;
/// `.menu button`: 13px, as every mockup button.
const ITEM_TEXT: TextSpec = typography::control(13.0, 400.0);
/// `.menu .mh`: 11px uppercase, `letter-spacing:.04em`, on the 20px line.
const HEADING_TEXT: TextSpec = TextSpec {
    letter_spacing: 0.44,
    ..TextSpec::new(11.0, 20.0, 400.0)
};

/// `.menu`: `elev`, a `border2` border, radius 10, the `pop` shadow, 4px padding.
pub fn menu_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.elev)
        .stroke(Stroke::new(BORDER, p.border2))
        .corner_radius(CornerRadius::same(10))
        .shadow(p.pop)
        .inner_margin(Margin::same(4))
}

/// Opens a `.menu` from `anchor` when it is clicked: `width` wide (at least
/// [`MENU_MIN_WIDTH`]), 4px from it, placed by `align`. Closes on a click.
pub fn menu<R>(
    anchor: &Response,
    width: f32,
    align: RectAlign,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    menu_gap(anchor, width, align, 4.0, add)
}

/// [`menu`] `gap` px from its anchor: the top bar's menus sit at `top:38px` under a
/// 32px button, 6px.
pub fn menu_gap<R>(
    anchor: &Response,
    width: f32,
    align: RectAlign,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let p = colors::palette(anchor.ctx.theme());
    Popup::menu(anchor)
        .width(width.max(MENU_MIN_WIDTH))
        .align(align)
        .gap(gap)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(menu_frame(p))
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add(ui)
        })
        .map(|r| r.inner)
}

/// `.menu button`: 32px high, 10px padding, radius 6, 13px `text`, `surface2` on hover,
/// an optional 15px icon 8px before the label. `checked` marks a select's current
/// option with a trailing check, as a native list marks it.
pub fn menu_item(ui: &mut Ui, icon: Option<Icon>, label: &str, checked: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ITEM_HEIGHT), Sense::click());
    let p = theme::palette(ui);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), p.surface2);
    }
    let mut x = rect.left() + ITEM_PAD;
    if let Some(icon) = icon {
        let at = Rect::from_min_size(pos2(x, rect.center().y - 7.5), Vec2::splat(15.0));
        icons::paint(ui.painter(), at, icon, p.text);
        x += 15.0 + 8.0;
    }
    let g = ITEM_TEXT.galley(ui, label, p.text, None);
    let pos = pos2(x, rect.center().y - g.size().y / 2.0);
    ui.painter().galley(pos, g, p.text);
    if checked {
        let at = Rect::from_center_size(
            pos2(rect.right() - ITEM_PAD - 7.0, rect.center().y),
            Vec2::splat(14.0),
        );
        icons::paint(ui.painter(), at, Icon::Check, p.text2);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// `.menu .mh`: an uppercase `text3` heading, padding 6px 10px 2px.
pub fn menu_heading(ui: &mut Ui, label: &str) -> Response {
    let p = theme::palette(ui);
    let g = HEADING_TEXT.galley(ui, &label.to_uppercase(), p.text3, None);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 6.0 + 20.0 + 2.0), Sense::hover());
    ui.painter()
        .galley(rect.min + vec2(ITEM_PAD, 6.0), g, p.text3);
    response
}

/// `.menu .sep`: a 1px `border` line with 4px above and below.
pub fn menu_sep(ui: &mut Ui) {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_x_y_ranges(rect.x_range(), rect.top() + 4.0..=rect.top() + 5.0),
        0,
        p.border,
    );
}

/// `.toasts`: a column 16px from the bottom-right corner, `min(360px, 100% - 32px)` wide,
/// toasts 8px apart.
pub fn toasts<R>(ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let width = 360.0_f32.min(ctx.content_rect().width() - 32.0).max(0.0);
    Area::new(Id::unique("toasts"))
        .order(Order::Foreground)
        // `.toast` has no entry animation.
        .fade_in(false)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
            ui.with_layout(Layout::top_down(Align::Min), add).inner
        })
}

/// `.toast`: `elev`, a `border2` border, radius 10, the `pop` shadow, padding 10px 12px;
/// a 24px tile, the message (13/18, 3px down, wrapping), and a 24px dismiss button,
/// 10px apart. Returns whether dismiss was clicked.
pub fn toast(ui: &mut Ui, tone: Tone, icon: Icon, message: &str) -> bool {
    let p = theme::palette(ui);
    let mut dismissed = false;
    Frame::new()
        .fill(p.elev)
        .stroke(Stroke::new(BORDER, p.border2))
        .corner_radius(CornerRadius::same(10))
        .shadow(p.pop)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ico(ui, tone, icon, 24.0, 14.0);
                let message_w = ui.available_width() - 10.0 - 24.0;
                ui.allocate_ui_with_layout(
                    vec2(message_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(message_w);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        ui.add_space(3.0);
                        text(ui, typography::T_SUB, p.text, message);
                    },
                );
                // `aria-label="Dismiss"`: a screen-reader name, no visible tooltip.
                let close = button::icon_button_sized(ui, Icon::X, 14.0, 24.0);
                close.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Dismiss"));
                dismissed = close.clicked();
            });
        });
    dismissed
}

/// `.tip` text: 12/16 500, `bg` on `text`, padding 4px 8px, radius 6, one line.
const TIP_TEXT: TextSpec = TextSpec::new(12.0, 16.0, 500.0);

/// Where a `.tip` shows: to the right (8px from the anchor, centered), or below
/// (`.tip-b`, 6px under it, centered).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipSide {
    Right,
    Below,
}

/// `.tip[data-tip]`: shows `label` beside `anchor` while it is hovered or keyboard-focused,
/// with no delay, as the CSS `::after` does. An empty label shows nothing.
pub fn tip(ui: &Ui, anchor: &Response, label: &str, side: TipSide) {
    if label.is_empty() || !(anchor.hovered() || anchor.has_focus()) {
        return;
    }
    let p = theme::palette(ui);
    let size = TIP_TEXT.galley(ui, label, p.bg, None).size() + vec2(16.0, 8.0);
    let a = anchor.rect;
    let min = match side {
        TipSide::Right => pos2(a.right() + 8.0, a.center().y - size.y / 2.0),
        TipSide::Below => pos2(a.center().x - size.x / 2.0, a.bottom() + 6.0),
    };
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, anchor.id.with("tip")));
    paint_tip(ui, &painter, min, label);
}

/// Paints a `.tip` box with its top-left corner at `min`; returns its rect.
pub fn paint_tip(ui: &Ui, painter: &Painter, min: Pos2, label: &str) -> Rect {
    let p = theme::palette(ui);
    let g = TIP_TEXT.galley(ui, label, p.bg, None);
    let rect = Rect::from_min_size(min, g.size() + vec2(16.0, 8.0));
    painter.rect_filled(rect, CornerRadius::same(6), p.text);
    painter.galley(rect.min + vec2(8.0, 4.0), g, p.bg);
    rect
}

/// `.modal-f` and `.drawer-f`: a `border` line, then 12px above and below a 32px row of
/// buttons, right-aligned and 8px apart.
pub const FOOTER_HEIGHT: f32 = BORDER + 12.0 + 32.0 + 12.0;

/// The backdrop of `.scrim`: `--scrim`, closing the dialog when clicked (and, as egui's
/// modals do, on Escape).
fn dialog(ctx: &Context, area: Area, frame: Frame) -> Modal {
    let p = colors::palette(ctx.theme());
    // `.scrim` and its dialog appear at once: no fade.
    Modal::new(area.layer().id)
        .area(area.fade_in(false))
        .backdrop_color(p.scrim)
        .frame(frame)
}

/// `.scrim` with a `.modal`: centered, `min(480px, 100% - 32px)` wide (`.modal.lg`: 640),
/// at most 90% of the window high, scrolling beyond. `elev`, a `border2` border, radius 12,
/// the `pop` shadow. `add` draws [`modal_header`], [`modal_body`], and [`modal_footer`].
/// Close it when the response's `should_close()` is true.
pub fn modal<R>(
    ctx: &Context,
    id: Id,
    large: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> ModalResponse<R> {
    let p = colors::palette(ctx.theme());
    let screen = ctx.content_rect();
    let width = (if large { 640.0 } else { 480.0_f32 }).min(screen.width() - 32.0);
    let frame = Frame::new()
        .fill(p.elev)
        .stroke(Stroke::new(BORDER, p.border2))
        .corner_radius(CornerRadius::same(12))
        .shadow(p.pop);
    dialog(ctx, Modal::default_area(id), frame).show(ctx, |ui| {
        let inner = width - 2.0 * BORDER;
        ui.set_width(inner);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        // The area's own height starts small: scrolling begins only at `max-height`.
        let max_height = screen.height() * 0.9 - 2.0 * BORDER;
        ScrollArea::vertical()
            .max_height(max_height)
            .min_scrolled_height(max_height)
            .show(ui, |ui| {
                ui.set_width(inner);
                add(ui)
            })
            .inner
    })
}

/// `.modal-h`: padding 16px 20px 0; a 32px `.ico` tile and the `.t-sec` title, 10px apart.
pub fn modal_header(ui: &mut Ui, tone: Tone, icon: Icon, title: &str) {
    let p = theme::palette(ui);
    Frame::new()
        .inner_margin(Margin {
            left: 20,
            right: 20,
            top: 16,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                ico(ui, tone, icon, 32.0, 16.0);
                text(ui, typography::T_SEC, p.text, title);
            });
        });
}

/// `.modal-b`: padding 12px 20px 16px, children 12px apart, 13px text on a 19px line
/// ([`typography::T_MODAL`]; fields use [`super::form::field_on`] with 19).
pub fn modal_body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .inner_margin(Margin {
            left: 20,
            right: 20,
            top: 12,
            bottom: 16,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
            add(ui)
        })
        .inner
}

/// Plain `.modal-b` text: 13/19 in `text`, wrapping (`white-space:pre-line` keeps line
/// breaks, as egui does).
pub fn modal_text(ui: &mut Ui, body: &str) -> Response {
    let p = theme::palette(ui);
    text(ui, typography::T_MODAL, p.text, body)
}

/// `.modal-f`: a `border` line, then the buttons right-aligned with 20px side padding.
/// `add` draws them in document order, left to right; it runs twice a frame (see
/// [`drawer_footer`]).
pub fn modal_footer(ui: &mut Ui, add: impl FnMut(&mut Ui)) {
    footer(ui, 20.0, add);
}

/// `justify-content:flex-end` with focus in document order: a hidden pass measures the
/// buttons, then the row starts that far from the right. (A right-to-left layout would
/// put the last button first in the Tab order.)
fn footer(ui: &mut Ui, pad_x: f32, mut add: impl FnMut(&mut Ui)) {
    footer_split(ui, pad_x, |ui, spare| {
        ui.add_space(spare);
        add(ui);
    });
}

/// [`footer`] that hands `add` the spare width, to place where the mockup's `.sp`
/// (`flex:1`) stands; the hidden pass hands it none.
fn footer_split(ui: &mut Ui, pad_x: f32, mut add: impl FnMut(&mut Ui, f32)) {
    let p = theme::palette(ui);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), FOOTER_HEIGHT), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, vec2(rect.width(), BORDER)),
        0,
        p.border,
    );
    let row = Rect::from_min_max(
        pos2(rect.left() + pad_x, rect.top() + BORDER + 12.0),
        pos2(rect.right() - pad_x, rect.bottom() - 12.0),
    );
    let row_ui = |ui: &mut Ui, builder: UiBuilder| {
        let mut child = ui.new_child(
            builder
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(8.0, 0.0);
        child
    };
    let mut measure = row_ui(
        ui,
        UiBuilder::new()
            .id_salt("footer-measure")
            .sizing_pass()
            .invisible(),
    );
    add(&mut measure, 0.0);
    let width = measure.min_rect().width();
    let mut real = row_ui(ui, UiBuilder::new().id_salt("footer"));
    add(&mut real, row.width() - width);
}

/// [`drawer_footer`] with a `.sp` in it: see [`footer_split`].
pub fn drawer_footer_split(ui: &mut Ui, add: impl FnMut(&mut Ui, f32)) {
    footer_split(ui, 16.0, add);
}

/// `.scrim.right` with a `.drawer`: full height at the right edge, `min(460px, 100%)` wide,
/// `elev` with a `border2` left border and the `pop` shadow. `add` draws
/// [`drawer_header`], [`drawer_body`], and [`drawer_footer`]. Close it when the
/// response's `should_close()` is true.
pub fn drawer<R>(ctx: &Context, id: Id, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    drawer_sized(ctx, id, 460.0, add)
}

/// [`drawer`] at another width (`style="width:480px"`).
pub fn drawer_sized<R>(
    ctx: &Context,
    id: Id,
    width: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> ModalResponse<R> {
    let p = colors::palette(ctx.theme());
    let screen = ctx.content_rect();
    let size = vec2(width.min(screen.width()), screen.height());
    let area = Modal::default_area(id).anchor(Align2::RIGHT_TOP, Vec2::ZERO);
    let frame = Frame::new().fill(p.elev).shadow(p.pop);
    dialog(ctx, area, frame).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(BORDER, rect.height())),
            0,
            p.border2,
        );
        let inner = Rect::from_min_max(pos2(rect.left() + BORDER, rect.top()), rect.max);
        let mut content = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        content.spacing_mut().item_spacing = Vec2::ZERO;
        add(&mut content)
    })
}

/// `.drawer-h`: padding 14px 16px, children 8px apart and centered on a row `height` high
/// (the tallest child: 36 for a name over a caption), a `border` line under.
pub fn drawer_header(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui);
    Frame::new()
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            surface::row(ui, height, 8.0, add);
        });
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), BORDER), Sense::hover());
    ui.painter().rect_filled(line, 0, p.border);
}

/// `.drawer-b`: fills the height left above the footer and scrolls; padding 16, children
/// 16px apart.
pub fn drawer_body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let height = (ui.available_height() - FOOTER_HEIGHT).max(0.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let mut body = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    ScrollArea::vertical()
        .id_salt("drawer-b")
        .max_height(height)
        .show(&mut body, |ui| {
            Frame::new()
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(rect.width() - 32.0);
                    ui.spacing_mut().item_spacing = vec2(8.0, 16.0);
                    add(ui)
                })
                .inner
        })
        .inner
}

/// `.drawer-f`: a `border` line, then the buttons right-aligned with 16px side padding.
/// `add` draws them in document order, left to right. It runs twice a frame: once hidden
/// to measure the row, then for real, so it must draw the same buttons both times and act
/// only on the responses (the hidden pass reports no clicks).
pub fn drawer_footer(ui: &mut Ui, add: impl FnMut(&mut Ui)) {
    footer(ui, 16.0, add);
}

#[cfg(test)]
mod tests {
    use eframe::egui::{
        Event, Modifiers, PointerButton, RawInput, Shape, ThemePreference, Ui, UiBuilder,
    };

    use super::*;
    use crate::ui::theme::colors::LIGHT;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    /// One frame with `events`, `add` in a 360px column at (0, 0).
    fn frame(ctx: &Context, events: Vec<Event>, add: &mut dyn FnMut(&mut Ui)) -> Vec<Shape> {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(Pos2::ZERO, vec2(360.0, 800.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.spacing_mut().item_spacing = Vec2::ZERO;
            add(&mut col);
        });
        output.textures_delta.clear();
        output.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn click(ctx: &Context, at: Pos2, add: &mut dyn FnMut(&mut Ui)) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, vec![Event::PointerMoved(at)], add);
        frame(ctx, vec![button(true)], add);
        frame(ctx, vec![button(false)], add);
    }

    /// Edge: the probe's 240px menu is 143 high: 1 + 4, heading 28, two 32px items, a
    /// 9px separator, one item, 4 + 1.
    #[test]
    fn menu_parts_match_the_probe() {
        let ctx = ctx();
        let mut rect = Rect::NOTHING;
        frame(&ctx, vec![], &mut |ui| {
            rect = menu_frame(&LIGHT)
                .show(ui, |ui| {
                    ui.set_width(230.0);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    menu_heading(ui, "Removed widgets");
                    menu_item(ui, Some(Icon::Clock), "Recent activity", false);
                    menu_item(ui, Some(Icon::Drive), "Storage", false);
                    menu_sep(ui);
                    menu_item(ui, None, "Reset layout", false);
                })
                .response
                .rect;
        });
        assert_eq!(rect.size(), vec2(240.0, 143.0));
    }

    #[test]
    fn a_menu_opens_from_its_anchor_and_reports_the_pick() {
        let ctx = ctx();
        let picked = std::cell::Cell::new(None);
        let mut add = |ui: &mut Ui| {
            let anchor = ui.allocate_response(vec2(100.0, 32.0), Sense::click());
            if let Some(Some(i)) = menu(&anchor, 0.0, RectAlign::BOTTOM_START, |ui| {
                (0..2).find(|&i| menu_item(ui, None, ["One", "Two"][i], false).clicked())
            }) {
                picked.set(Some(i));
            }
        };
        click(&ctx, pos2(50.0, 16.0), &mut add);
        // Below the anchor, 4px gap, then the border and padding, then 32px rows: the
        // first row ends at y 73.
        click(&ctx, pos2(50.0, 32.0 + 4.0 + 1.0 + 4.0 + 31.0), &mut add);
        assert_eq!(picked.get(), Some(0));
        click(&ctx, pos2(50.0, 16.0), &mut add);
        click(
            &ctx,
            pos2(50.0, 32.0 + 4.0 + 1.0 + 4.0 + 32.0 + 16.0),
            &mut add,
        );
        assert_eq!(picked.get(), Some(1));
    }

    /// Edge: a two-line toast at 360px is 61 high; the message starts 47px in.
    #[test]
    fn toast_matches_the_probe_and_dismisses() {
        let ctx = ctx();
        let message = "Package LAPTOP-07 created and verified. It is ready to transfer.";
        let shapes = frame(&ctx, vec![], &mut |ui| {
            toast(ui, Tone::Ok, Icon::Check, message);
            ui.label("after");
        });
        let after = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Text(t) if t.galley.text() == "after" => Some(t.pos.y),
                _ => None,
            })
            .expect("label");
        assert_eq!(after, 61.0);
        let text_x = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Text(t)
                    if crate::ui::pages::test_support::unwrapped(t.galley.text()) == message =>
                {
                    Some(t.pos)
                }
                _ => None,
            })
            .expect("message");
        assert_eq!(text_x, pos2(47.0, 1.0 + 10.0 + 3.0));
        let mut dismissed = false;
        click(
            &ctx,
            pos2(360.0 - 1.0 - 12.0 - 12.0, 1.0 + 10.0 + 12.0),
            &mut |ui| {
                dismissed |= toast(ui, Tone::Ok, Icon::Check, message);
            },
        );
        assert!(dismissed);
    }

    #[test]
    fn a_tip_shows_on_hover_beside_or_below() {
        let ctx = ctx();
        let tip_rect = |side, pointer: Pos2| {
            let mut add = |ui: &mut Ui| {
                let anchor = ui.allocate_response(vec2(40.0, 40.0), Sense::hover());
                tip(ui, &anchor, "Prototype", side);
            };
            frame(&ctx, vec![Event::PointerMoved(pointer)], &mut add);
            frame(&ctx, vec![], &mut add)
                .into_iter()
                .find_map(|s| match s {
                    Shape::Rect(r) if r.fill == LIGHT.text => Some(r.rect),
                    _ => None,
                })
        };
        let right = tip_rect(TipSide::Right, pos2(20.0, 20.0)).expect("shown on hover");
        assert_eq!(right.left(), 48.0);
        assert_eq!(right.height(), 24.0);
        assert_eq!(right.center().y, 20.0);
        let below = tip_rect(TipSide::Below, pos2(20.0, 20.0)).expect("shown on hover");
        assert_eq!(below.top(), 46.0);
        assert_eq!(below.center().x, 20.0);
        assert_eq!(
            tip_rect(TipSide::Right, pos2(200.0, 200.0)),
            None,
            "hidden otherwise"
        );
    }

    /// `.toasts`: 16px from the bottom-right corner, 360 wide, toasts 8px apart.
    #[test]
    fn toasts_stack_in_the_bottom_right_corner() {
        let ctx = ctx();
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                toasts(ui.ctx(), |ui| {
                    toast(ui, Tone::Ok, Icon::Check, "Saved.");
                    toast(ui, Tone::Err, Icon::X, "Failed.");
                });
            });
            output.textures_delta.clear();
            shapes = output.shapes.into_iter().map(|c| c.shape).collect();
        }
        fn boxes(shapes: &[Shape], out: &mut Vec<Rect>) {
            for s in shapes {
                match s {
                    Shape::Rect(r) if r.stroke.color == LIGHT.border2 => out.push(r.rect),
                    Shape::Vec(v) => boxes(v, out),
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        boxes(&shapes, &mut found);
        let boxes = found;
        assert_eq!(boxes.len(), 2, "full opacity at once: {boxes:?}");
        assert_eq!(boxes[1].right_bottom(), pos2(1440.0 - 16.0, 900.0 - 16.0));
        assert_eq!(boxes[0].width(), 360.0);
        assert_eq!(boxes[1].top() - boxes[0].bottom(), 8.0);
    }

    /// The dismiss button has `aria-label`, not `title`: hovering shows no tooltip.
    #[test]
    fn toast_dismiss_shows_no_tooltip() {
        let ctx = ctx();
        let at = pos2(360.0 - 1.0 - 12.0 - 12.0, 1.0 + 10.0 + 12.0);
        let mut shapes = Vec::new();
        for i in 0..20 {
            let input = RawInput {
                time: Some(f64::from(i) * 0.25),
                // Move once, then rest: egui shows a tooltip after the pointer stays.
                events: if i == 0 {
                    vec![Event::PointerMoved(at)]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut col = ui.new_child(
                    UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, vec2(360.0, 800.0))),
                );
                toast(&mut col, Tone::Ok, Icon::Check, "Saved.");
            });
            output.textures_delta.clear();
            shapes = output.shapes.into_iter().map(|c| c.shape).collect();
        }
        let texts: Vec<String> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, vec!["Saved.".to_owned()]);
    }

    /// Frames on the probe's 1416×808 window; `add` gets the context to open a dialog.
    fn window(ctx: &Context, events: Vec<Event>, add: &mut dyn FnMut(&Context)) -> Vec<Shape> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1416.0, 808.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| add(&ui.ctx().clone()));
        output.textures_delta.clear();
        output.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn near(a: Pos2, b: Pos2) -> bool {
        (a - b).length() < 0.05
    }

    /// Edge, `frag_modal`: a 480×266 modal centered on the window. Header 48 (ico at
    /// +21,+17, title 10 to its right), body 159 (field 57, callout 62, gap 12), footer
    /// 57 with the buttons 12 below its line, 20 from the right, 8 apart.
    #[test]
    fn modal_matches_the_probe() {
        use super::super::{button::Button, form, surface};
        use crate::ui::theme::typography::Run;
        let ctx = ctx();
        let mut r = [Rect::NOTHING; 6];
        let mut name = String::new();
        for _ in 0..3 {
            window(&ctx, vec![], &mut |ctx| {
                r[0] = modal(ctx, Id::unique("add"), false, |ui| {
                    modal_header(ui, Tone::Neutral, Icon::Plus, "Add device manually");
                    r[1] = ui.min_rect();
                    modal_body(ui, |ui| {
                        r[2] = ui
                            .scope(|ui| {
                                form::field_on(ui, 19.0, &[Run::plain("Device name")], |ui| {
                                    form::Input::new(&mut name, "Name")
                                        .placeholder("e.g. OFFICE-PC-07")
                                        .show(ui)
                                })
                            })
                            .response
                            .rect;
                        r[3] = surface::callout(ui, Tone::Info, Icon::Info, |ui| {
                            surface::callout_text(
                                ui,
                                &[Run::plain(
                                    "The device is added as trusted only after a pairing \
                                     code matches on both PCs. This prototype skips that \
                                     step.",
                                )],
                            )
                        })
                        .response
                        .rect;
                    });
                    modal_footer(ui, |ui| {
                        r[4] = Button::new("Cancel").show(ui).rect;
                        r[5] = Button::new("Add device").primary().show(ui).rect;
                    });
                })
                .response
                .rect;
            });
        }
        let [m, head, input, call, cancel, ok] = r;
        assert_eq!(
            m,
            Rect::from_min_size(pos2(468.0, 271.0), vec2(480.0, 266.0))
        );
        assert_eq!(
            head,
            Rect::from_min_size(pos2(469.0, 272.0), vec2(478.0, 48.0))
        );
        assert_eq!(
            input,
            Rect::from_min_size(pos2(489.0, 332.0), vec2(438.0, 57.0))
        );
        assert_eq!(
            call,
            Rect::from_min_size(pos2(489.0, 401.0), vec2(438.0, 62.0))
        );
        assert_eq!(ok.max, pos2(927.0, 524.0));
        assert_eq!(ok.top(), 492.0);
        assert!(near(cancel.min, pos2(753.86, 492.0)), "{cancel:?}");
    }

    /// The modal header's title (`.t-sec`, 26px line) sits 3px under the 32px tile's top
    /// and 10px right of it; `.modal-b` text is 13/19.
    #[test]
    fn modal_header_and_body_text() {
        let ctx = ctx();
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = window(&ctx, vec![], &mut |ctx| {
                modal(ctx, Id::unique("t"), true, |ui| {
                    modal_header(ui, Tone::Neutral, Icon::Plus, "Title");
                    modal_body(ui, |ui| modal_text(ui, "Body"));
                });
            });
        }
        let galleys: Vec<(String, Pos2, f32)> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos, t.galley.size().y)),
                _ => None,
            })
            .collect();
        // `.modal.lg`: 640 wide, so the modal starts at (1416 - 640) / 2 = 388.
        let title = galleys.iter().find(|g| g.0 == "Title").expect("title");
        let body = galleys.iter().find(|g| g.0 == "Body").expect("body");
        assert_eq!(title.1.x, 388.0 + 1.0 + 20.0 + 32.0 + 10.0);
        assert_eq!(title.2, 26.0);
        assert_eq!(body.1.x, 388.0 + 1.0 + 20.0);
        assert_eq!(body.2, 19.0);
        assert_eq!(body.1.y - title.1.y, 26.0 + 3.0 + 12.0);
    }

    /// Edge, `frag_drawer`: 460 wide at the right edge, full height. Header 64 + line;
    /// body from 65 with 16 padding and 16 gaps; footer 57 at the bottom.
    #[test]
    fn drawer_matches_the_probe() {
        use super::super::{badge, button::Button, surface};
        use crate::ui::theme::typography::Run;
        let ctx = ctx();
        let mut r = [Rect::NOTHING; 8];
        for _ in 0..3 {
            window(&ctx, vec![], &mut |ctx| {
                r[0] = drawer(ctx, Id::unique("item"), |ui| {
                    drawer_header(ui, 36.0, |ui| {
                        r[1] = ico(ui, Tone::Neutral, Icon::Package, 32.0, 16.0).rect;
                        let w = ui.available_width() - 8.0 - 32.0;
                        ui.allocate_ui_with_layout(
                            vec2(w, 36.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(w);
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                text(ui, typography::T_BODY13, LIGHT.text, "Google Chrome");
                                text(ui, typography::T_CAP, LIGHT.text3, "Google LLC · 131.0");
                            },
                        );
                        r[2] = button::icon_button(ui, Icon::X, 16.0).rect;
                    });
                    drawer_body(ui, |ui| {
                        r[3] = badge::badge(ui, Tone::Ok, None, "Supported").rect;
                        r[4] = surface::callout(ui, Tone::Info, Icon::Info, |ui| {
                            surface::callout_text(
                                ui,
                                &[Run::plain(
                                    "Installs fresh on the destination, then restores your \
                                     profile.",
                                )],
                            )
                        })
                        .response
                        .rect;
                    });
                    drawer_footer(ui, |ui| {
                        r[5] = Button::new("Close").show(ui).rect;
                        r[6] = Button::new("Exclude item").primary().show(ui).rect;
                    });
                })
                .response
                .rect;
            });
        }
        let [d, tile, close, badge, call, cancel, ok, _] = r;
        assert_eq!(d, Rect::from_min_size(pos2(956.0, 0.0), vec2(460.0, 808.0)));
        assert_eq!(tile.min, pos2(973.0, 16.0));
        assert_eq!(close.min, pos2(1368.0, 16.0));
        assert_eq!(badge.min, pos2(973.0, 81.0));
        assert_eq!(
            call,
            Rect::from_min_size(pos2(973.0, 117.0), vec2(427.0, 44.0))
        );
        assert_eq!(ok.max, pos2(1400.0, 796.0));
        assert!(near(cancel.min, pos2(1225.39, 764.0)), "{cancel:?}");
    }

    /// `.scrim` is `--scrim` over the whole window; clicking it, or Escape, closes.
    #[test]
    fn the_scrim_covers_the_window_and_closes() {
        let ctx = ctx();
        let open = |ctx: &Context, events| {
            let mut close = false;
            let shapes = window(ctx, events, &mut |ctx| {
                close = drawer(ctx, Id::unique("d"), |_| {}).should_close();
            });
            (shapes, close)
        };
        open(&ctx, vec![]);
        let (shapes, _) = open(&ctx, vec![]);
        assert!(shapes.iter().any(|s| matches!(s, Shape::Rect(r)
            if r.rect == Rect::from_min_size(Pos2::ZERO, vec2(1416.0, 808.0))
                && r.fill == LIGHT.scrim)));
        let at = pos2(100.0, 100.0);
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        open(&ctx, vec![Event::PointerMoved(at), press(true)]);
        assert!(
            open(&ctx, vec![press(false)]).1,
            "a click on the scrim closes"
        );
        let esc = Event::Key {
            key: eframe::egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert!(open(&ctx, vec![esc]).1, "Escape closes");
        // A click inside the drawer does not.
        let inside = pos2(1200.0, 400.0);
        let press = |pressed| Event::PointerButton {
            pos: inside,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        open(&ctx, vec![Event::PointerMoved(inside), press(true)]);
        assert!(!open(&ctx, vec![press(false)]).1);
    }

    /// `max-height:90vh`: taller content scrolls inside a modal 90% of the window high.
    #[test]
    fn a_tall_modal_stops_at_90_percent() {
        let ctx = ctx();
        let mut rect = Rect::NOTHING;
        for _ in 0..3 {
            window(&ctx, vec![], &mut |ctx| {
                rect = modal(ctx, Id::unique("tall"), false, |ui| {
                    ui.allocate_exact_size(vec2(10.0, 2000.0), Sense::hover());
                })
                .response
                .rect;
            });
        }
        // egui snaps sizes to 1/16 px: 727.1875 (Chromium's 1/64 layout unit agrees).
        assert!((rect.height() - 808.0 * 0.9).abs() < 0.02, "{rect:?}");
        // Centered: CSS puts the top at 40.4; egui's area snaps to whole pixels.
        assert!((rect.top() - 40.4).abs() <= 0.5, "{rect:?}");
    }

    /// Footer buttons are added in document order, so Tab reaches Cancel before the
    /// primary button, as in the mockup.
    #[test]
    fn footer_tab_order_follows_the_document() {
        use super::super::button::Button;
        let ctx = ctx();
        let tab = Event::Key {
            key: eframe::egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut focus = (false, false);
        let mut rects = (Rect::NOTHING, Rect::NOTHING);
        for events in [vec![], vec![], vec![tab]] {
            window(&ctx, events, &mut |ctx| {
                modal(ctx, Id::unique("tab"), false, |ui| {
                    modal_footer(ui, |ui| {
                        let cancel = Button::new("Cancel").show(ui);
                        let ok = Button::new("Add device").primary().show(ui);
                        focus = (cancel.has_focus(), ok.has_focus());
                        rects = (cancel.rect, ok.rect);
                    });
                });
            });
        }
        // One more frame for the focus change to show.
        window(&ctx, vec![], &mut |ctx| {
            modal(ctx, Id::unique("tab"), false, |ui| {
                modal_footer(ui, |ui| {
                    let cancel = Button::new("Cancel").show(ui);
                    let ok = Button::new("Add device").primary().show(ui);
                    focus = (cancel.has_focus(), ok.has_focus());
                });
            });
        });
        assert_eq!(focus, (true, false));
        assert_eq!(
            rects.0.right() + 8.0,
            rects.1.left(),
            "Cancel, then the primary"
        );
        assert_eq!(rects.1.right(), 1416.0 / 2.0 + 240.0 - 1.0 - 20.0);
    }

    /// A footer button reports one click, from the visible pass only.
    #[test]
    fn a_footer_button_clicks_once() {
        use super::super::button::Button;
        let ctx = ctx();
        let clicks = std::cell::Cell::new(0);
        let mut add = |ctx: &Context| {
            drawer(ctx, Id::unique("click"), |ui| {
                ui.add_space(100.0);
                drawer_footer(ui, |ui| {
                    if Button::new("Close").show(ui).clicked() {
                        clicks.set(clicks.get() + 1);
                    }
                });
            });
        };
        // `Close` is the only button: 16px from the right, 12px under the footer line,
        // which follows the 100px of content.
        let at = pos2(1416.0 - 16.0 - 10.0, 100.0 + 1.0 + 12.0 + 16.0);
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        window(&ctx, vec![], &mut add);
        window(&ctx, vec![Event::PointerMoved(at)], &mut add);
        window(&ctx, vec![press(true)], &mut add);
        window(&ctx, vec![press(false)], &mut add);
        assert_eq!(clicks.get(), 1);
    }
}
