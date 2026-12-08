//! Floating surfaces from `shared.css`: `.menu` (with `.mh` headings and `.sep` lines),
//! `.toast` and the `.toasts` stack, and `.tip` tooltips.

use eframe::egui::{
    Align, Align2, Area, Context, CornerRadius, CursorIcon, Frame, Id, InnerResponse, LayerId,
    Layout, Margin, Order, Painter, Popup, PopupCloseBehavior, Pos2, Rect, RectAlign, Response,
    Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::badge::Tone;
use super::surface::ico;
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
    let p = colors::palette(anchor.ctx.theme());
    Popup::menu(anchor)
        .width(width.max(MENU_MIN_WIDTH))
        .align(align)
        .gap(4.0)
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
                Shape::Text(t) if t.galley.text() == message => Some(t.pos),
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
}
