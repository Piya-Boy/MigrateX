//! Form controls from `shared.css`: `.input` (and `.search`), `.select`, `.field`, `.chk`
//! with its checkbox, `.switch`, the range input, `.seg`, `.tabs`, and `.opt`.
//!
//! The checkbox, the select's arrow, and the range input are the browser's own controls in
//! the mockups. They are drawn here as Edge draws them, from pixels sampled in its renders
//! (`design/fidelity/components.md`).

use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Key, Layout, Margin, Popup,
    PopupCloseBehavior, Rect, Response, Role, Sense, Shadow, Shape, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use super::{BORDER, focus_ring, overlay};
use crate::ui::theme;
use crate::ui::theme::colors;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

/// Height of `.input`, `.select`, and `.btn`.
pub const CONTROL_HEIGHT: f32 = 32.0;
const CONTROL_RADIUS: u8 = 7;
const CONTROL_PAD: f32 = 10.0;
/// Chromium's own inline padding inside a `<select>`, added to the CSS padding.
const SELECT_INNER_PAD: f32 = 4.0;
/// The box Chromium keeps for a `<select>`'s arrow inside its padding: a long label is
/// cut 27px from the right edge (Edge, Migration Methods).
const SELECT_ARROW_BOX: f32 = 16.0;
/// A `<select>`'s width beyond its widest option: padding, border, and the arrow.
const SELECT_CHROME: f32 = 42.6;
/// `.search .input{padding-left:30px}`; the icon sits at 9px.
const SEARCH_PAD: f32 = 30.0;
const SEARCH_ICON_X: f32 = 9.0;
/// `.input[disabled]`, `.select[disabled]`.
const FIELD_DISABLED: f32 = 0.5;
/// `.opt[disabled]`.
const OPT_DISABLED: f32 = 0.55;

/// Text inside inputs and selects: 13px Inter, `line-height:normal`.
const CONTROL_TEXT: TextSpec = typography::control(13.0, 400.0);
/// `.t-mono` inputs: JetBrains Mono, at 13px: `.input` comes after `.t-mono` in the
/// stylesheet, so its `font-size` wins.
const MONO_TEXT: TextSpec = TextSpec {
    face: Face::Mono,
    ..CONTROL_TEXT
};

/// Runs `add` faded to `opacity` when `enabled` is false, as CSS `opacity` fades a box.
fn faded<R>(ui: &mut Ui, enabled: bool, opacity: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        if !enabled {
            ui.multiply_opacity(opacity);
        }
        add(ui)
    })
    .inner
}

/// The box of `.input` and `.select`: `surface`, a 1px `border2` border (`error` when
/// `.err`), radius 7.
fn control_box(ui: &Ui, rect: Rect, error: bool) {
    let p = theme::palette(ui);
    let border = if error { colors::ERROR } else { p.border2 };
    ui.painter().rect(
        rect,
        CornerRadius::same(CONTROL_RADIUS),
        p.surface,
        Stroke::new(BORDER, border),
        StrokeKind::Inside,
    );
}

/// `.input`: a one-line text box, `CONTROL_HEIGHT` high. `.w-full` is the default width.
pub struct Input<'a> {
    text: &'a mut String,
    name: &'a str,
    placeholder: &'a str,
    width: Option<f32>,
    error: bool,
    enabled: bool,
    mono: bool,
    search: bool,
    password: bool,
}

impl<'a> Input<'a> {
    /// `name` is what a screen reader says for the box: its visible label, or the
    /// mockup's `aria-label`.
    pub fn new(text: &'a mut String, name: &'a str) -> Self {
        Self {
            text,
            name,
            placeholder: "",
            width: None,
            error: false,
            enabled: true,
            mono: false,
            search: false,
            password: false,
        }
    }

    /// `type="password"`: each character drawn as a bullet, copying refused, and the
    /// field announced as a password.
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// `placeholder`, in `text3`.
    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// `.input.err`: an `error` border.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// `.t-mono`: JetBrains Mono 13px.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// `.search`: a 14px search icon in `text3` before the text.
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    /// The text edit's response: `changed()` when the text changed.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let enabled = self.enabled;
        faded(ui, enabled, FIELD_DISABLED, |ui| {
            // `CLICK` alone: the text edit is the box's only Tab stop.
            let sense = if enabled {
                Sense::CLICK
            } else {
                Sense::hover()
            };
            let (rect, frame) = ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), sense);
            let p = theme::palette(ui);
            control_box(ui, rect, self.error);
            let left = if self.search { SEARCH_PAD } else { CONTROL_PAD };
            if self.search {
                let icon = Rect::from_min_size(
                    pos2(rect.left() + SEARCH_ICON_X, rect.center().y - 7.0),
                    Vec2::splat(14.0),
                );
                icons::paint(ui.painter(), icon, Icon::Search, p.text3);
            }
            let spec = if self.mono { MONO_TEXT } else { CONTROL_TEXT };
            let height = spec.galley(ui, "", p.text, None).size().y;
            let text_rect = Rect::from_x_y_ranges(
                (rect.left() + BORDER + left)..=(rect.right() - BORDER - CONTROL_PAD),
                (rect.center().y - height / 2.0)..=(rect.center().y + height / 2.0),
            );
            if self.text.is_empty() && !self.placeholder.is_empty() {
                let g = spec.galley(ui, self.placeholder, p.text3, None);
                ui.painter()
                    .with_clip_rect(text_rect)
                    .galley(text_rect.min, g, p.text3);
            }
            let password = self.password;
            // A layouter replaces egui's, which is where egui masks a password.
            let mut layouter = |ui: &Ui, buf: &dyn eframe::egui::TextBuffer, _wrap: f32| {
                if password {
                    let masked = PASSWORD_BULLET.repeat(buf.as_str().chars().count());
                    spec.galley(ui, &masked, p.text, None)
                } else {
                    spec.galley(ui, buf.as_str(), p.text, None)
                }
            };
            let edit = TextEdit::singleline(self.text)
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .desired_width(text_rect.width())
                .text_color(p.text)
                .password(self.password)
                .layouter(&mut layouter);
            // A child at the text rect: `put` or `scope` would count as a layout item and
            // add item spacing after the box.
            let mut child = ui.new_child(UiBuilder::new().max_rect(text_rect));
            child.visuals_mut().text_cursor.stroke = Stroke::new(1.0, p.text);
            let response = child.add_enabled(enabled, edit);
            // Beside egui's own role and value: a password stays a password field.
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_label(self.name));
            if enabled && frame.clicked() {
                response.request_focus();
            }
            if response.has_focus() {
                focus_ring(ui.painter(), rect, CONTROL_RADIUS);
            }
            let cursor = if enabled {
                CursorIcon::Text
            } else {
                CursorIcon::NotAllowed
            };
            frame.on_hover_cursor(cursor);
            response
        })
    }
}

/// A `<select>`'s automatic width in Chromium: its widest option, the padding, and the
/// arrow (`SELECT_CHROME`, from Edge: 123 wide for "Unsupported").
pub fn select_width(ui: &Ui, options: &[&str]) -> f32 {
    let widest = options
        .iter()
        .map(|o| {
            CONTROL_TEXT
                .galley(ui, o, Color32::PLACEHOLDER, None)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    widest + SELECT_CHROME
}

/// `.select`: a closed `<select>` showing `options[selected]`, with Chromium's arrow.
/// Clicking opens a list in the `.menu` style; arrow keys step through the options when
/// it has focus. The response is `changed()` when the selection changed.
pub fn select(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    selected: &mut usize,
    options: &[&str],
    width: Option<f32>,
    enabled: bool,
) -> Response {
    let width = width.unwrap_or_else(|| ui.available_width());
    faded(ui, enabled, FIELD_DISABLED, |ui| {
        let id = ui.make_persistent_id(id_salt);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::hover());
        let mut response = ui.interact(rect, id, sense);
        let p = theme::palette(ui);
        control_box(ui, rect, false);
        if let Some(label) = options.get(*selected) {
            let g = CONTROL_TEXT.galley(ui, label, p.text, None);
            let x = rect.left() + BORDER + CONTROL_PAD + SELECT_INNER_PAD;
            let right = rect.right() - BORDER - CONTROL_PAD - SELECT_ARROW_BOX;
            let clip = Rect::from_x_y_ranges(x..=right, rect.y_range());
            let pos = pos2(x, rect.center().y - g.size().y / 2.0);
            ui.painter().with_clip_rect(clip).galley(pos, g, p.text);
        }
        select_arrow(ui.painter(), rect, p.text);
        if response.has_focus() {
            focus_ring(ui.painter(), rect, CONTROL_RADIUS);
            let step = ui.input(|i| {
                i.key_pressed(Key::ArrowDown) as isize - i.key_pressed(Key::ArrowUp) as isize
            });
            if step != 0 && !options.is_empty() {
                let next = (*selected as isize + step).clamp(0, options.len() as isize - 1);
                if next as usize != *selected {
                    *selected = next as usize;
                    response.mark_changed();
                }
            }
        }
        if enabled {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        let picked = Popup::menu(&response)
            .width(rect.width())
            .gap(4.0)
            .close_behavior(PopupCloseBehavior::CloseOnClick)
            .frame(overlay::menu_frame(p))
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let mut picked = None;
                for (i, option) in options.iter().enumerate() {
                    if overlay::menu_item(ui, None, option, i == *selected).clicked() {
                        picked = Some(i);
                    }
                }
                picked
            })
            .and_then(|r| r.inner);
        if let Some(i) = picked.filter(|i| i != selected) {
            *selected = i;
            response.mark_changed();
        }
        // A screen reader says the name and the option picked, this frame's pick included.
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, name);
            info.current_text_value = options.get(*selected).map(|o| (*o).to_owned());
            info
        });
        response
    })
}

/// Chromium's `<select>` arrow: a chevron with 3.5px arms at 45° and a 2px stroke, its
/// point 9px from the right edge and 2px below the middle (sampled from Edge).
fn select_arrow(painter: &eframe::egui::Painter, rect: Rect, color: Color32) {
    let tip = pos2(rect.right() - 9.0, rect.center().y + 2.0);
    let points = vec![tip + vec2(-3.5, -3.5), tip, tip + vec2(3.5, -3.5)];
    painter.add(Shape::line(points, Stroke::new(2.0, color)));
}

/// `.field`: a 12px 500 `text2` label on a 20px line, 6px above the control `add` draws.
pub fn field<R>(ui: &mut Ui, label: &[Run<'_>], add: impl FnOnce(&mut Ui) -> R) -> R {
    field_on(ui, 20.0, label, add)
}

/// A `.field` whose label inherits a `line_height` other than 20 (19 in `.modal-b`).
pub fn field_on<R>(
    ui: &mut Ui,
    line_height: f32,
    label: &[Run<'_>],
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        let p = theme::palette(ui);
        let spec = TextSpec {
            line_height: Some(line_height),
            ..typography::T_LABEL
        };
        super::text::rich(ui, spec, p.text2, label);
        add(ui)
    })
    .inner
}

/// Native checkbox colors in Edge, by theme (`color-scheme`), as sampled.
struct CheckColors {
    off_border: Color32,
    off_fill: Color32,
    disabled_off_border: Color32,
    disabled_off_fill: Color32,
    disabled_on_fill: Color32,
    disabled_on_mark: Color32,
}

const CHECK_LIGHT: CheckColors = CheckColors {
    off_border: Color32::from_rgb(0x76, 0x76, 0x76),
    off_fill: Color32::WHITE,
    disabled_off_border: Color32::from_rgb(0xCE, 0xCF, 0xD0),
    disabled_off_fill: Color32::from_rgb(0xF6, 0xF7, 0xF7),
    disabled_on_fill: Color32::from_rgb(0xD0, 0xD0, 0xD0),
    disabled_on_mark: Color32::from_rgb(0xEC, 0xEC, 0xEC),
};

const CHECK_DARK: CheckColors = CheckColors {
    off_border: Color32::from_rgb(0x85, 0x85, 0x85),
    off_fill: Color32::from_rgb(0x3B, 0x3B, 0x3B),
    disabled_off_border: Color32::from_rgb(0x62, 0x62, 0x62),
    disabled_off_fill: Color32::from_rgb(0x3B, 0x3B, 0x3B),
    disabled_on_fill: Color32::from_rgb(0x75, 0x75, 0x75),
    disabled_on_mark: Color32::from_rgb(0x3B, 0x3B, 0x3B),
};

/// Side of the native checkbox (`.chk input{width:16px;height:16px}`).
pub const CHECKBOX: f32 = 16.0;
/// `.chk{gap:8px}` between the box and its label.
const CHECK_GAP: f32 = 8.0;
/// Chromium's mask for each character of a password field.
const PASSWORD_BULLET: &str = "•";

/// Draws Edge's checkbox in the 16px `rect`: radius 2; checked, an `accent-color`
/// (`primary`) fill with a white check.
fn paint_checkbox(ui: &Ui, rect: Rect, checked: bool, enabled: bool) {
    let p = theme::palette(ui);
    let c = if ui.visuals().dark_mode {
        &CHECK_DARK
    } else {
        &CHECK_LIGHT
    };
    let radius = CornerRadius::same(2);
    let painter = ui.painter();
    let (fill, border, mark) = match (checked, enabled) {
        (true, true) => (p.primary, None, Some(Color32::WHITE)),
        (true, false) => (c.disabled_on_fill, None, Some(c.disabled_on_mark)),
        (false, true) => (c.off_fill, Some(c.off_border), None),
        (false, false) => (c.disabled_off_fill, Some(c.disabled_off_border), None),
    };
    painter.rect_filled(rect, radius, fill);
    if let Some(border) = border {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    }
    if let Some(mark) = mark {
        // Chromium's check, inside the box less 1px: from (0.2, 0.5) down to
        // (0.4, 0.7), up to (0.8, 0.2), stroke 0.16 of the side. Matches Edge's pixels.
        let inner = rect.shrink(1.0);
        let at = |x: f32, y: f32| inner.min + vec2(x * inner.width(), y * inner.height());
        let points = vec![at(0.2, 0.5), at(0.4, 0.7), at(0.8, 0.2)];
        painter.add(Shape::line(
            points,
            Stroke::new(0.16 * inner.height(), mark),
        ));
    }
}

/// A bare checkbox, as in a table's `.cb` column. The response is `changed()` when
/// toggled.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(CHECKBOX), sense);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    paint_checkbox(ui, rect, *checked, enabled);
    if response.has_focus() {
        focus_ring(ui.painter(), rect, 2);
    }
    let cursor = if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    };
    response.on_hover_cursor(cursor)
}

/// `.chk`: a checkbox (1px down), 8px gap, then the label in 13/18 `text`, wrapped.
/// Clicking the label toggles too.
pub fn check(ui: &mut Ui, checked: &mut bool, label: &[Run<'_>], enabled: bool) -> Response {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let galley = typography::T_SUB.rich(ui, label, p.text, Some(width - CHECKBOX - 8.0));
    let height = galley.size().y.max(CHECKBOX + 1.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), sense);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let name: String = label.iter().map(|run| run.text).collect();
    let on = *checked;
    response.widget_info(|| {
        eframe::egui::WidgetInfo::selected(eframe::egui::Role::CheckBox, enabled, on, &name)
    });
    let boxed = Rect::from_min_size(rect.min + vec2(0.0, 1.0), Vec2::splat(CHECKBOX));
    paint_checkbox(ui, boxed, *checked, enabled);
    ui.painter()
        .galley(rect.min + vec2(CHECKBOX + 8.0, 0.0), galley, p.text);
    if response.has_focus() {
        focus_ring(ui.painter(), boxed, 2);
    }
    let cursor = if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    };
    response.on_hover_cursor(cursor)
}

/// `.chk` whose label is a bold title, a line break, and a `.t-sub` note in `text2`.
/// Clicking the label toggles too.
pub fn check_note(ui: &mut Ui, checked: &mut bool, title: &str, note: &str) -> Response {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let wrap = Some(width - CHECKBOX - CHECK_GAP);
    let head = typography::T_SUB.rich(ui, &[Run::bold(title)], p.text, wrap);
    let body = typography::T_SUB.rich(ui, &[Run::plain(note)], p.text2, wrap);
    let head_height = head.size().y;
    let height = (head_height + body.size().y).max(CHECKBOX + 1.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let on = *checked;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, title));
    let boxed = Rect::from_min_size(rect.min + vec2(0.0, 1.0), Vec2::splat(CHECKBOX));
    paint_checkbox(ui, boxed, *checked, true);
    let x = rect.left() + CHECKBOX + CHECK_GAP;
    ui.painter().galley(pos2(x, rect.top()), head, p.text);
    ui.painter()
        .galley(pos2(x, rect.top() + head_height), body, p.text2);
    if response.has_focus() {
        focus_ring(ui.painter(), boxed, 2);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// `.switch`: a 36×20 pill, `primary` when on, `border2` when off, with a 16px white
/// knob 2px in and its `0 1px 2px rgba(0,0,0,.3)` shadow. No mockup disables a switch,
/// and `.switch[disabled]` fades the whole control as one layer, which egui cannot do
/// (the knob would turn grey), so there is no disabled state. `label` is its
/// `aria-label`; it is announced as a switch, checked when on.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let checked = *on;
    response.widget_info(|| {
        eframe::egui::WidgetInfo::selected(eframe::egui::Role::Switch, true, checked, label)
    });
    let p = theme::palette(ui);
    let painter = ui.painter();
    let track = if *on { p.primary } else { p.border2 };
    painter.rect_filled(rect, CornerRadius::same(10), track);
    let x = if *on { 18.0 } else { 2.0 };
    let knob = Rect::from_min_size(rect.min + vec2(x, 2.0), Vec2::splat(16.0));
    let shadow = Shadow {
        offset: [0, 1],
        blur: 2,
        spread: 0,
        color: Color32::from_black_alpha(77),
    };
    painter.add(shadow.as_shape(knob, CornerRadius::same(8)));
    painter.circle_filled(knob.center(), 8.0, Color32::WHITE);
    if response.has_focus() {
        focus_ring(painter, rect, 10);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Edge's range input (`accent-color:var(--primary)`), the same in both themes: a 2px
/// margin, an 8px track with radius 4 (filled with `primary` up to the thumb, the rest
/// `#EFEFEF` with a `#B2B2B2` border), and a 16px `primary` thumb.
/// `name` is the field's visible label.
pub fn range(ui: &mut Ui, name: &str, value: &mut f32, min: f32, max: f32, step: f32) -> Response {
    const TRACK_FILL: Color32 = Color32::from_rgb(0xEF, 0xEF, 0xEF);
    const TRACK_BORDER: Color32 = Color32::from_rgb(0xB2, 0xB2, 0xB2);
    let (outer, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click_and_drag());
    let rect = outer.shrink(2.0);
    let span = (max - min).max(f32::EPSILON);
    let travel = rect.width() - 16.0;
    let snap = |v: f32| {
        let stepped = if step > 0.0 {
            min + ((v - min) / step).round() * step
        } else {
            v
        };
        stepped.clamp(min, max)
    };
    if let Some(pos) = response.interact_pointer_pos() {
        let t = ((pos.x - rect.left() - 8.0) / travel).clamp(0.0, 1.0);
        let v = snap(min + t * span);
        if v != *value {
            *value = v;
            response.mark_changed();
        }
    }
    if response.has_focus() {
        let dir = ui.input(|i| {
            (i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp)) as i32
                - (i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown)) as i32
        });
        if dir != 0 {
            let v = snap(*value + dir as f32 * step.max(span / 100.0));
            if v != *value {
                *value = v;
                response.mark_changed();
            }
        }
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::slider(enabled, f64::from(*value), name));
    let p = theme::palette(ui);
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let thumb = pos2(rect.left() + 8.0 + t * travel, rect.center().y);
    let track = Rect::from_x_y_ranges(
        (rect.left() + 1.0)..=(rect.right() - 1.0),
        (rect.center().y - 4.0)..=(rect.center().y + 4.0),
    );
    let painter = ui.painter();
    let round = CornerRadius::same(4);
    painter.rect(
        track,
        round,
        TRACK_FILL,
        Stroke::new(1.0, TRACK_BORDER),
        StrokeKind::Inside,
    );
    let filled = Rect::from_x_y_ranges(track.left()..=thumb.x, track.y_range());
    painter.rect_filled(filled, round, p.primary);
    // Edge's 16px thumb shows 7.4px of radius at the edge pixels it covers.
    painter.circle_filled(thumb, 7.4, p.primary);
    if response.has_focus() {
        focus_ring(painter, Rect::from_center_size(thumb, Vec2::splat(16.0)), 8);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// One button of a [`seg`] control: a label and an optional leading icon.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    /// The button's `title`: a tip below it, and its accessible name.
    pub title: Option<&'a str>,
}

impl<'a> Item<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            title: None,
        }
    }

    pub const fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// `.seg button{height:26px}`.
const SEG_BUTTON_HEIGHT: f32 = 26.0;
/// `.seg button{padding:0 10px}`; a leading icon is 13 wide, 6 from the label.
const SEG_PAD_X: f32 = 10.0;
const SEG_ICON: f32 = 13.0;
const SEG_ICON_GAP: f32 = 6.0;
/// `.seg{padding:2px;gap:2px}`.
const SEG_INSET: f32 = 2.0;

/// The width [`seg`] takes for `items`, to place it before drawing it.
pub fn seg_width(ui: &Ui, items: &[Item<'_>]) -> f32 {
    let text = typography::control(12.0, 500.0);
    let buttons: f32 = items
        .iter()
        .map(|item| {
            let label = text
                .galley(ui, item.label, Color32::PLACEHOLDER, None)
                .size()
                .x;
            let icon = item.icon.map_or(0.0, |_| SEG_ICON + SEG_ICON_GAP);
            2.0 * SEG_PAD_X + icon + label
        })
        .sum();
    let gaps = SEG_INSET * items.len().saturating_sub(1) as f32;
    buttons + gaps + 2.0 * (SEG_INSET + BORDER)
}

/// `.seg`: a `surface2` group (2px padding and gap, a `border` border, radius 8) of
/// 26px buttons in 12px 500 `text2`; the selected one is `surface` (`border2` in Dark)
/// with `text` and a `0 1px 2px rgba(15,23,42,.12)` shadow. `changed()` on a new pick.
pub fn seg(ui: &mut Ui, selected: &mut usize, items: &[Item<'_>]) -> Response {
    seg_in(ui, selected, items, false)
}

/// [`seg`] stretched across its column, buttons at the start: a `.seg` in a `.col`,
/// whose `align-items:stretch` widens the group (Migration Progress's speed).
pub fn seg_stretched(ui: &mut Ui, selected: &mut usize, items: &[Item<'_>]) -> Response {
    seg_in(ui, selected, items, true)
}

fn seg_in(ui: &mut Ui, selected: &mut usize, items: &[Item<'_>], stretch: bool) -> Response {
    let p = theme::palette(ui);
    let dark = ui.visuals().dark_mode;
    let text = typography::control(12.0, 500.0);
    let mut picked = None;
    let mut response = Frame::new()
        .fill(p.surface2)
        .stroke(Stroke::new(BORDER, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(SEG_INSET as i8))
        .show(ui, |ui| {
            if stretch {
                ui.set_min_width(ui.available_width());
            }
            ui.spacing_mut().item_spacing = vec2(SEG_INSET, 0.0);
            // The row is as tall as its buttons, not `interact_size`.
            ui.spacing_mut().interact_size.y = SEG_BUTTON_HEIGHT;
            ui.horizontal(|ui| {
                for (i, item) in items.iter().enumerate() {
                    let on = i == *selected;
                    let shadow = ui.painter().add(Shape::Noop);
                    let r = super::Inline {
                        height: SEG_BUTTON_HEIGHT,
                        pad_x: SEG_PAD_X,
                        min_width: 0.0,
                        radius: 6,
                        text,
                        gap: SEG_ICON_GAP,
                        border: super::Border::None,
                        lead: item.icon.map(|icon| super::Lead::Icon(icon, SEG_ICON)),
                        label: item.label,
                        note: None,
                        trail: None,
                        sense: Sense::click(),
                        square: false,
                        text_up: false,
                        first: None,
                        start: false,
                    }
                    .show(
                        ui,
                        |_| super::Colors {
                            fill: match (on, dark) {
                                (false, _) => Color32::TRANSPARENT,
                                (true, false) => p.surface,
                                (true, true) => p.border2,
                            },
                            border: Color32::TRANSPARENT,
                            content: if on { p.text } else { p.text2 },
                        },
                        1.0,
                    );
                    if on {
                        let s = Shadow {
                            offset: [0, 1],
                            blur: 2,
                            spread: 0,
                            color: Color32::from_rgba_unmultiplied(15, 23, 42, 31),
                        };
                        ui.painter()
                            .set(shadow, s.as_shape(r.rect, CornerRadius::same(6)));
                    }
                    if let Some(title) = item.title {
                        overlay::tip(ui, &r, title, overlay::TipSide::Below);
                    }
                    // Named by its `title`, else its label, and said when picked.
                    let name = item.title.unwrap_or(item.label);
                    r.widget_info(|| {
                        let button = eframe::egui::Role::Button;
                        eframe::egui::WidgetInfo::selected(button, true, on, name)
                    });
                    if r.clicked() {
                        picked = Some(i);
                    }
                }
            });
        })
        .response;
    if let Some(i) = picked.filter(|i| i != selected) {
        *selected = i;
        response.mark_changed();
    }
    response
}

/// One `.tab`: a label, an optional 14px leading icon, and an optional `.cnt` count.
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub count: Option<&'a str>,
}

impl<'a> Tab<'a> {
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            count: None,
        }
    }

    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn count(mut self, count: &'a str) -> Self {
        self.count = Some(count);
        self
    }
}

/// `.tabs`: tabs 4px apart over a 1px `border` line across the width. Each `.tab` is 36px
/// high with 12px padding, 13px 500 `text` (the `button` cascade overrides `text2`), and a
/// 2px bottom border, `primary` on the selected tab, of which the browser shows the upper
/// pixel, above the line. Content is centered above that border. `changed()` on a new pick.
pub fn tabs(ui: &mut Ui, selected: &mut usize, tabs: &[Tab<'_>]) -> Response {
    let p = theme::palette(ui);
    let label = typography::control(13.0, 500.0);
    // `.cnt` inherits the tab's weight 500.
    let count = typography::control(11.0, 500.0);
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let mut response = ui.interact(outer, ui.auto_id_with("tabs"), Sense::hover());
    ui.painter().hline(
        outer.x_range(),
        outer.bottom() - 0.5,
        Stroke::new(BORDER, p.border),
    );
    let mut x = outer.left();
    let mut picked = None;
    for (i, tab) in tabs.iter().enumerate() {
        let g = label.galley(ui, tab.label, p.text, None);
        let c = tab.count.map(|n| count.galley(ui, n, p.text2, None));
        let icon_w = if tab.icon.is_some() { 14.0 + 6.0 } else { 0.0 };
        let count_w = c.as_ref().map_or(0.0, |c| 6.0 + c.size().x + 12.0);
        let width = 12.0 + icon_w + g.size().x + count_w + 12.0;
        let rect = Rect::from_min_size(pos2(x, outer.top()), vec2(width, 36.0));
        let r = ui
            .interact(rect, ui.auto_id_with(("tab", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let on = i == *selected;
        let name = tab.count.map(|n| format!("{} {n}", tab.label));
        r.widget_info(|| {
            let name = name.as_deref().unwrap_or(tab.label);
            eframe::egui::WidgetInfo::selected(eframe::egui::Role::Tab, true, on, name)
        });
        // The 2px bottom border is part of the tab's height: content centers above it.
        let cy = rect.top() + 17.0;
        let painter = ui.painter();
        let mut cx = rect.left() + 12.0;
        if let Some(icon) = tab.icon {
            let ir = Rect::from_min_size(pos2(cx, cy - 7.0), Vec2::splat(14.0));
            icons::paint(painter, ir, icon, p.text);
            cx += 20.0;
        }
        let gw = g.size().x;
        painter.galley(pos2(cx, cy - g.size().y / 2.0), g, p.text);
        cx += gw;
        if let Some(c) = c {
            let pill = Rect::from_min_size(pos2(cx + 6.0, cy - 7.0), vec2(c.size().x + 12.0, 14.0));
            painter.rect_filled(pill, CornerRadius::same(7), p.surface2);
            let pos = pos2(pill.left() + 6.0, pill.center().y - c.size().y / 2.0);
            painter.galley(pos, c, p.text2);
        }
        if i == *selected {
            let line = Rect::from_x_y_ranges(
                rect.x_range(),
                (rect.bottom() - 2.0)..=(rect.bottom() - BORDER),
            );
            painter.rect_filled(line, 0.0, p.primary);
        }
        if r.has_focus() {
            focus_ring(painter, rect, 0);
        }
        if r.clicked() {
            picked = Some(i);
        }
        x += width + 4.0;
    }
    if let Some(i) = picked.filter(|i| i != selected) {
        *selected = i;
        response.mark_changed();
    }
    response
}

/// `.opt`: a full-width choice button, 12px/14px padding, children 12px apart and
/// top-aligned, a `border` border with radius 8 on `surface`. Hover: `border2` and
/// `surface2`. `on`: a `primary` border and a 1px `primary` inset shadow; on hover the
/// border turns `border2` and the inset stays (`.opt:hover:not([disabled])` outranks
/// `.opt.on`). Disabled: opacity .55. `add` draws the children; the response is the
/// button's.
pub fn opt(
    ui: &mut Ui,
    on: bool,
    enabled: bool,
    name: &str,
    add: impl FnOnce(&mut Ui),
) -> Response {
    faded(ui, enabled, OPT_DISABLED, |ui| {
        let p = theme::palette(ui);
        let mut prepared = Frame::new()
            .stroke(Stroke::new(BORDER, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(14, 12))
            .begin(ui);
        prepared
            .content_ui
            .set_width(prepared.content_ui.available_width());
        prepared
            .content_ui
            .with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                add(ui);
            });
        let rect = prepared.allocate_space(ui).rect;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.auto_id_with("opt"), sense);
        response.widget_info(|| {
            eframe::egui::WidgetInfo::selected(eframe::egui::Role::Button, enabled, on, name)
        });
        let hovered = enabled && response.hovered();
        let (fill, border) = match (hovered, on) {
            (true, _) => (p.surface2, p.border2),
            (false, true) => (p.surface, p.primary),
            (false, false) => (p.surface, p.border),
        };
        prepared.frame.fill = fill;
        prepared.frame.stroke = Stroke::new(BORDER, border);
        prepared.paint(ui);
        if on {
            ui.painter().rect_stroke(
                rect.shrink(BORDER),
                CornerRadius::same(7),
                Stroke::new(1.0, p.primary),
                StrokeKind::Inside,
            );
        }
        if response.has_focus() {
            focus_ring(ui.painter(), rect, 8);
        }
        let cursor = if enabled {
            CursorIcon::PointingHand
        } else {
            CursorIcon::NotAllowed
        };
        response.on_hover_cursor(cursor)
    })
}

/// Where a wizard step stands: `.st`, `.st.done`, `.st.cur`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Todo,
    Done,
    Current,
}

/// One `.st` button: its number, label, and state.
#[derive(Clone, Copy, Debug)]
pub struct Step<'a> {
    pub n: &'a str,
    pub label: &'a str,
    pub state: StepState,
    /// `[disabled]`: faded and not clickable, done or not.
    pub locked: bool,
    /// The button's `title`: a tip below it.
    pub title: &'a str,
}

/// One `.sg` group: an uppercase label over its steps.
#[derive(Clone, Copy, Debug)]
pub struct StepGroup<'a> {
    pub label: &'a str,
    pub steps: &'a [Step<'a>],
}

/// `.sg-l`: 11px 500 uppercase, `letter-spacing:.05em`, `text3`, on the 20px line.
const STEP_GROUP_TEXT: TextSpec = TextSpec {
    letter_spacing: 0.55,
    ..TextSpec::new(11.0, 20.0, 500.0)
};
/// `.st`: 13px 500 (the button rule outranks `.st{font-size:12px}`).
const STEP_TEXT: TextSpec = typography::control(13.0, 500.0);
/// `.st .n`: 10px 600.
const STEP_NUMBER_TEXT: TextSpec = typography::control(10.0, 600.0);

/// `.stepper`: groups 6px apart in a row that scrolls sideways, 2px of bottom padding.
/// Each `.sg` is a `surface` box (a `border` border, radius 8, padding 6px 8px) holding
/// its label and, 4px under it, its steps 2px apart. Returns the `(group, step)` clicked.
pub fn stepper(ui: &mut Ui, groups: &[StepGroup<'_>]) -> Option<(usize, usize)> {
    let p = theme::palette(ui);
    let mut clicked = None;
    ui.scope(|ui| {
        eframe::egui::ScrollArea::horizontal()
            .id_salt("stepper")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    for (g, group) in groups.iter().enumerate() {
                        Frame::new()
                            .fill(p.surface)
                            .stroke(Stroke::new(BORDER, p.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
                                ui.vertical(|ui| {
                                    let label = group.label.to_uppercase();
                                    // `.sg{flex:none}`: past the viewport the label keeps
                                    // its line instead of wrapping in no room.
                                    let galley = STEP_GROUP_TEXT.galley(ui, &label, p.text3, None);
                                    let (r, _) =
                                        ui.allocate_exact_size(galley.size(), Sense::hover());
                                    ui.painter().galley(r.min, galley, p.text3);
                                    ui.horizontal(|ui| {
                                        for (s, step) in group.steps.iter().enumerate() {
                                            let r = step_button(ui, step);
                                            r.widget_info(|| {
                                                eframe::egui::WidgetInfo::labeled(
                                                    eframe::egui::Role::Button,
                                                    !step.locked,
                                                    step.label,
                                                )
                                            });
                                            if !step.title.is_empty() {
                                                super::overlay::tip(
                                                    ui,
                                                    &r,
                                                    step.title,
                                                    super::overlay::TipSide::Below,
                                                );
                                            }
                                            if r.clicked() {
                                                clicked = Some((g, s));
                                            }
                                        }
                                    });
                                });
                            });
                    }
                });
                ui.add_space(2.0);
            });
    });
    clicked
}

/// `.st`: 26px high, 8px padding, radius 6, a 16px `.n` circle 6px before the label.
/// `text`: `:is(.mx,.page) button{color:inherit}` outranks `.st{color:var(--text2)}`
/// (Edge computes `text`); `.done` has a `success` circle; `.cur` is `surface` on `text`.
/// Hover fills `surface2`, and `.st:hover:not([disabled])` outranks `.st.cur`, so a
/// hovered current step is `surface` on `surface2`. Locked steps fade to .45.
fn step_button(ui: &mut Ui, step: &Step<'_>) -> Response {
    let p = theme::palette(ui);
    let enabled = !step.locked;
    let g = STEP_TEXT.galley(ui, step.label, p.text, None);
    let size = vec2(8.0 + 16.0 + 6.0 + g.size().x + 8.0, 26.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let fade = |c: Color32| {
        if enabled {
            c
        } else {
            c.gamma_multiply(super::DISABLED_OPACITY)
        }
    };
    let content = match step.state {
        StepState::Current => p.surface,
        StepState::Done => p.text,
        StepState::Todo => p.text,
    };
    let fill = if enabled && response.hovered() {
        Some(p.surface2)
    } else if step.state == StepState::Current {
        Some(p.text)
    } else {
        None
    };
    let painter = ui.painter();
    if let Some(fill) = fill {
        painter.rect_filled(rect, CornerRadius::same(6), fade(fill));
    }
    let center = pos2(rect.left() + 8.0 + 8.0, rect.center().y);
    let number = if step.state == StepState::Done {
        painter.circle_filled(center, 8.0, fade(colors::SUCCESS));
        Color32::WHITE
    } else {
        painter.circle_stroke(center, 7.5, Stroke::new(1.0, fade(content)));
        content
    };
    let n = STEP_NUMBER_TEXT.galley(ui, step.n, number, None);
    painter.galley_with_override_text_color(center - n.size() / 2.0, n, fade(number));
    let pos = pos2(
        rect.left() + 8.0 + 16.0 + 6.0,
        rect.center().y - g.size().y / 2.0,
    );
    painter.galley_with_override_text_color(pos, g, fade(content));
    if response.has_focus() {
        focus_ring(painter, rect, 6);
    }
    let cursor = if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::NotAllowed
    };
    response.on_hover_cursor(cursor)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{
        Context, Event, Modifiers, PointerButton, Pos2, RawInput, ThemePreference, Ui, pos2,
    };

    use super::*;

    /// A label longer than the select is cut where Edge cuts it: 27px from the right
    /// edge, short of the arrow.
    #[test]
    fn a_long_label_is_cut_before_the_arrow() {
        let ctx = ctx(ThemePreference::Light);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let mut picked = 0;
            let long = ["Export / import configuration (recommended)"];
            select(ui, "long", "Keep", &mut picked, &long, Some(120.0), true);
        });
        out.textures_delta.clear();
        let left = out.shapes.iter().find_map(|c| match &c.shape {
            eframe::egui::Shape::Text(t) if t.galley.text().starts_with("Export") => {
                Some((t.pos.x, c.clip_rect.max.x))
            }
            _ => None,
        });
        let (x, cut) = left.expect("the label");
        let start = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                eframe::egui::Shape::Rect(r) if r.rect.width() == 120.0 => Some(r.rect.min.x),
                _ => None,
            })
            .expect("the box");
        assert_eq!(cut - start, 120.0 - 27.0);
        assert_eq!(x - start, 15.0);
    }

    /// Edge sizes the Support filter of Item Selection 123 wide.
    #[test]
    fn select_width_matches_edge() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let w = select_width(ui, &["All", "Supported", "Partial", "Unsupported"]);
            assert!((w - 123.0).abs() <= 0.1, "{w}");
        });
        out.textures_delta.clear();
    }
    /// Edge sizes the Dependencies decision 191.38 wide; an icon adds 19 to a button.
    #[test]
    fn seg_width_matches_edge() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let items = [Item::new("Install on destination"), Item::new("Skip")];
            let w = seg_width(ui, &items);
            assert!((w - 191.38).abs() <= 0.01, "{w}");
            let one = seg_width(ui, &items[1..]);
            assert!((one - 50.91).abs() <= 0.01, "{one}");
            let iconed = seg_width(ui, &[Item::new("Skip").icon(Icon::Check)]);
            assert!((iconed - one - 19.0).abs() <= 0.01, "{iconed}");
        });
        out.textures_delta.clear();
    }
    use crate::ui::theme::colors::{DARK, LIGHT};

    const WIDTH: f32 = 420.0;

    fn ctx(theme: ThemePreference) -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, theme);
        ctx
    }

    /// One frame with `events`, `add` in a 420px column at (0, 0).
    fn frame(ctx: &Context, events: Vec<Event>, add: &mut dyn FnMut(&mut Ui)) -> Vec<Shape> {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                add(ui);
            });
        });
        output.textures_delta.clear();
        output.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Moves the pointer to `at`, presses, and releases, a frame each.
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

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn rect_of(ctx: &Context, add: &mut dyn FnMut(&mut Ui) -> Response) -> Rect {
        let mut rect = Rect::NOTHING;
        frame(ctx, vec![], &mut |ui| rect = add(ui).rect);
        rect
    }

    /// Boxes from the Edge probe of the same markup (`design/fidelity/components.md`).
    #[test]
    fn sizes_match_the_rendered_mockup_css() {
        let ctx = ctx(ThemePreference::Light);
        let mut text = String::from("x");
        let field_h = {
            let mut h = 0.0;
            frame(&ctx, vec![], &mut |ui| {
                let top = ui.cursor().top();
                field(ui, &[Run::plain("Keep backups for")], |ui| {
                    Input::new(&mut text, "Box").show(ui)
                });
                h = ui.cursor().top() - top;
            });
            h
        };
        assert_eq!(field_h, 58.0, "label 20 + gap 6 + input 32");
        let text_rect = rect_of(&ctx, &mut |ui| Input::new(&mut text, "Box").show(ui));
        assert_eq!(text_rect.left(), 11.0, "1px border + 10px padding");
        assert_eq!(text_rect.right(), WIDTH - 11.0);
        let search = rect_of(&ctx, &mut |ui| {
            Input::new(&mut text, "Box").search().show(ui)
        });
        assert_eq!(search.left(), 31.0, ".search .input padding-left 30px");
        let mut i = 0;
        let sel = rect_of(&ctx, &mut |ui| {
            select(ui, "s", "Keep", &mut i, &["30 days"], None, true)
        });
        assert_eq!(sel.size(), vec2(WIDTH, 32.0));
        let mut on = true;
        let sw = rect_of(&ctx, &mut |ui| switch(ui, &mut on, "Switch"));
        assert_eq!(sw.size(), vec2(36.0, 20.0));
        let long = rect_of(&ctx, &mut |ui| {
            check(
                ui,
                &mut on,
                &[Run::plain(
                    "I reviewed the migration preview and the method chosen for each item.",
                )],
                true,
            )
        });
        assert_eq!(long.height(), 36.0, "two 18px lines");
        let short = rect_of(&ctx, &mut |ui| {
            check(ui, &mut on, &[Run::plain("Verify after restore")], true)
        });
        assert_eq!(short.height(), 18.0);
        let mut v = 200.0;
        let r = rect_of(&ctx, &mut |ui| range(ui, "Box", &mut v, 0.0, 500.0, 50.0));
        assert_eq!(r.height(), 20.0, "16px plus Edge's 2px margins");
        let mut s = 0;
        let items = [
            Item::new("S"),
            Item::new("M"),
            Item::new("L"),
            Item::new("XL"),
        ];
        let g = rect_of(&ctx, &mut |ui| seg(ui, &mut s, &items));
        assert!((g.width() - 132.72).abs() < 0.1, "{}", g.width());
        assert_eq!(g.height(), 32.0);
        let o = rect_of(&ctx, &mut |ui| {
            opt(ui, false, true, "x", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    super::super::text::text(ui, typography::T_BODY13, LIGHT.text, "LAN");
                    super::super::text::text(ui, typography::T_SUB, LIGHT.text2, "Fast.");
                });
            })
        });
        assert_eq!(
            o.size(),
            vec2(WIDTH, 64.0),
            "38 of content, 12 + 1 each side"
        );
    }

    #[test]
    fn tab_widths_and_the_selected_underline() {
        let ctx = ctx(ThemePreference::Light);
        let tabs_list = [
            Tab::new("Overview"),
            Tab::new("Items").count("214"),
            Tab::new("History").icon(Icon::Clock),
        ];
        let mut selected = 1;
        let shapes = frame(&ctx, vec![], &mut |ui| {
            tabs(ui, &mut selected, &tabs_list);
        });
        let underline = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.fill == LIGHT.primary => Some(r.rect),
                _ => None,
            })
            .expect("underline");
        assert!(
            (underline.left() - (83.02 + 4.0)).abs() < 0.1,
            "{underline:?}"
        );
        assert!((underline.width() - 94.78).abs() < 0.1, "{underline:?}");
        // Edge draws one pixel of the 2px border: the strip's `overflow-x:auto` clips
        // the row `margin-bottom:-1px` pushes out, so the line shows under it.
        assert_eq!(underline.height(), 1.0);
        assert_eq!(underline.bottom(), 35.0);
        click(&ctx, pos2(20.0, 18.0), &mut |ui| {
            tabs(ui, &mut selected, &tabs_list);
        });
        assert_eq!(selected, 0);
    }

    #[test]
    fn clicks_toggle_checkboxes_and_switches() {
        let ctx = ctx(ThemePreference::Light);
        let mut checked = false;
        let mut changed = false;
        click(&ctx, pos2(100.0, 8.0), &mut |ui| {
            changed |= check(ui, &mut checked, &[Run::plain("Verify")], true).changed();
        });
        assert!(checked && changed, "clicking the label toggles");
        let mut locked = true;
        click(&ctx, pos2(8.0, 8.0), &mut |ui| {
            check(ui, &mut locked, &[Run::plain("Locked")], false);
        });
        assert!(locked, "a disabled checkbox ignores clicks");
        let mut on = false;
        click(&ctx, pos2(10.0, 10.0), &mut |ui| {
            switch(ui, &mut on, "Switch");
        });
        assert!(on);
        let knob = frame(&ctx, vec![], &mut |ui| {
            switch(ui, &mut on, "Switch");
        })
        .into_iter()
        .find_map(|s| match s {
            Shape::Circle(c) if c.fill == Color32::WHITE => Some(c.center),
            _ => None,
        })
        .expect("knob");
        assert_eq!(knob, pos2(18.0 + 8.0, 10.0), "on: knob 18px in");
    }

    #[test]
    fn checkbox_colors_follow_edge() {
        let fills = |theme, checked, enabled| {
            let ctx = ctx(theme);
            let mut c = checked;
            frame(&ctx, vec![], &mut |ui| {
                checkbox(ui, &mut c, enabled);
            })
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        assert!(fills(ThemePreference::Light, true, true).contains(&LIGHT.primary));
        assert!(fills(ThemePreference::Dark, true, true).contains(&DARK.primary));
        assert!(fills(ThemePreference::Light, false, true).contains(&Color32::WHITE));
        assert!(fills(ThemePreference::Dark, false, true).contains(&CHECK_DARK.off_fill));
        assert!(fills(ThemePreference::Light, true, false).contains(&CHECK_LIGHT.disabled_on_fill));
    }

    #[test]
    fn range_snaps_clicks_and_steps_with_arrow_keys() {
        let ctx = ctx(ThemePreference::Light);
        let mut v = 200.0;
        // Track from x 2 to 418; the thumb center travels 10..410 (400px for 0..500).
        click(&ctx, pos2(10.0 + 400.0 * 0.62, 10.0), &mut |ui| {
            range(ui, "Box", &mut v, 0.0, 500.0, 50.0);
        });
        assert_eq!(v, 300.0, "310 snaps to the 50 step");
        let mut id = None;
        frame(&ctx, vec![], &mut |ui| {
            id = Some(range(ui, "Box", &mut v, 0.0, 500.0, 50.0).id);
        });
        ctx.memory_mut(|m| m.request_focus(id.expect("id")));
        frame(&ctx, vec![key(Key::ArrowRight)], &mut |ui| {
            range(ui, "Box", &mut v, 0.0, 500.0, 50.0);
        });
        assert_eq!(v, 350.0);
    }

    #[test]
    fn a_focused_select_steps_with_arrow_keys() {
        let ctx = ctx(ThemePreference::Light);
        let options = ["7 days", "30 days", "90 days"];
        let mut selected = 0;
        let mut id = None;
        frame(&ctx, vec![], &mut |ui| {
            id = Some(select(ui, "keep", "Keep", &mut selected, &options, None, true).id);
        });
        ctx.memory_mut(|m| m.request_focus(id.expect("id")));
        let mut changed = false;
        frame(&ctx, vec![key(Key::ArrowDown)], &mut |ui| {
            changed = select(ui, "keep", "Keep", &mut selected, &options, None, true).changed();
        });
        assert_eq!(selected, 1);
        assert!(changed);
        // One step per frame: `key_pressed` does not count repeats within a frame.
        for _ in 0..2 {
            frame(&ctx, vec![key(Key::ArrowUp)], &mut |ui| {
                select(ui, "keep", "Keep", &mut selected, &options, None, true);
            });
        }
        assert_eq!(selected, 0, "clamped at the first option, no wrap");
    }

    fn texts(shapes: Vec<Shape>) -> Vec<(Color32, f32)> {
        shapes
            .into_iter()
            .filter_map(|s| match s {
                Shape::Text(t) => Some((t.fallback_color, t.galley.size().x)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn input_options() {
        let ctx = ctx(ThemePreference::Light);
        let mut text = String::new();
        let narrow = rect_of(&ctx, &mut |ui| {
            Input::new(&mut text, "Box").width(260.0).show(ui)
        });
        assert_eq!(narrow.right(), 260.0 - 11.0);
        let shapes = frame(&ctx, vec![], &mut |ui| {
            Input::new(&mut text, "Box").placeholder("Filter").show(ui);
        });
        assert!(
            texts(shapes).iter().any(|(c, _)| *c == LIGHT.text3),
            "placeholder"
        );
        let strokes = |error| {
            let mut t = String::from("x");
            frame(&ctx, vec![], &mut |ui| {
                Input::new(&mut t, "Box").error(error).show(ui);
            })
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r) => Some(r.stroke.color),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        assert!(strokes(true).contains(&colors::ERROR));
        assert!(!strokes(false).contains(&colors::ERROR));
        let mut mono = String::from("iiii");
        let width = |mono_face: bool, t: &mut String| {
            let shapes = frame(&ctx, vec![], &mut |ui| {
                let input = Input::new(t, "Box");
                if mono_face { input.mono() } else { input }.show(ui);
            });
            texts(shapes).iter().map(|(_, w)| *w).fold(0.0, f32::max)
        };
        assert!(
            width(true, &mut mono) > width(false, &mut mono) + 10.0,
            "monospace i"
        );
    }

    #[test]
    fn a_disabled_input_does_not_take_focus() {
        let ctx = ctx(ThemePreference::Light);
        let mut text = String::from("Disabled");
        let mut focused = true;
        click(&ctx, pos2(100.0, 16.0), &mut |ui| {
            focused = Input::new(&mut text, "Box")
                .enabled(false)
                .show(ui)
                .has_focus();
        });
        assert!(!focused);
        click(&ctx, pos2(100.0, 16.0), &mut |ui| {
            focused = Input::new(&mut text, "Box").show(ui).has_focus();
        });
        assert!(
            focused,
            "an enabled input takes focus from a click on its box"
        );
    }

    /// A segment's 12px label on `line-height:normal` (a `<button>`): half a pixel
    /// below its 26px button's grid, which egui rounds down the screen as Edge does
    /// (`design/fidelity/components.md`).
    #[test]
    fn a_segment_label_stays_half_a_pixel_down() {
        let ctx = ctx(ThemePreference::Light);
        let mut s = 0;
        let mut top = 0.0;
        let shapes = frame(&ctx, vec![], &mut |ui| {
            top = seg(ui, &mut s, &[Item::new("Skip")]).rect.top();
        });
        let label = shapes
            .into_iter()
            .find_map(|s| match s {
                Shape::Text(t) => Some(t.pos.y),
                _ => None,
            })
            .expect("label");
        // The seg's 1px border and 2px padding, then (26 - 15) / 2.
        assert_eq!(label - top, 3.0 + 5.5);
    }

    #[test]
    fn a_segment_icon_adds_its_width_and_gap() {
        let ctx = ctx(ThemePreference::Light);
        let mut s = 0;
        let plain = rect_of(&ctx, &mut |ui| seg(ui, &mut s, &[Item::new("Skip")]));
        let with_icon = rect_of(&ctx, &mut |ui| {
            seg(ui, &mut s, &[Item::new("Skip").icon(Icon::Check)])
        });
        assert_eq!(with_icon.width() - plain.width(), 13.0 + 6.0);
    }

    #[test]
    fn picking_from_the_popup_selects_the_option() {
        let ctx = ctx(ThemePreference::Light);
        let options = ["7 days", "30 days", "90 days"];
        let mut selected = 0;
        let mut changed = false;
        let mut add = |ui: &mut Ui| {
            changed |= select(ui, "keep", "Keep", &mut selected, &options, None, true).changed();
        };
        click(&ctx, pos2(50.0, 16.0), &mut add);
        // The menu opens 4px below: border 1, padding 4, then 32px rows.
        click(
            &ctx,
            pos2(50.0, 32.0 + 4.0 + 1.0 + 4.0 + 32.0 + 16.0),
            &mut add,
        );
        assert_eq!(selected, 1);
        assert!(changed);
    }

    #[test]
    fn a_focused_select_with_no_options_ignores_arrow_keys() {
        let ctx = ctx(ThemePreference::Light);
        let mut selected = 0;
        let mut id = None;
        frame(&ctx, vec![], &mut |ui| {
            id = Some(select(ui, "none", "Keep", &mut selected, &[], None, true).id);
        });
        ctx.memory_mut(|m| m.request_focus(id.expect("id")));
        frame(&ctx, vec![key(Key::ArrowDown)], &mut |ui| {
            select(ui, "none", "Keep", &mut selected, &[], None, true);
        });
        assert_eq!(selected, 0);
    }

    /// `.seg button.on` is `surface` in Light and `border2` in Dark.
    #[test]
    fn the_selected_segment_fills_by_theme() {
        let fills = |theme| {
            let ctx = ctx(theme);
            let mut s = 1;
            let mut out = Vec::new();
            for shape in frame(&ctx, vec![], &mut |ui| {
                seg(ui, &mut s, &[Item::new("S"), Item::new("M")]);
            }) {
                match shape {
                    Shape::Rect(r) => out.push(r.fill),
                    Shape::Vec(v) => out.extend(v.into_iter().filter_map(|s| match s {
                        Shape::Rect(r) => Some(r.fill),
                        _ => None,
                    })),
                    _ => {}
                }
            }
            out
        };
        let light = fills(ThemePreference::Light);
        assert!(light.contains(&LIGHT.surface), "{light:?}");
        let dark = fills(ThemePreference::Dark);
        assert!(dark.contains(&DARK.border2), "{dark:?}");
    }

    /// `.opt:hover:not([disabled])` outranks `.opt.on`: hovering a selected option shows
    /// a `border2` border, while the 1px `primary` inset stays.
    /// `.opt:hover:not([disabled])`: a disabled option keeps its look under the pointer.
    #[test]
    fn a_hovered_disabled_option_does_not_change() {
        let ctx = ctx(ThemePreference::Light);
        let mut add = |ui: &mut Ui| {
            opt(ui, false, false, "x", |ui| {
                ui.label("x");
            });
        };
        frame(&ctx, vec![Event::PointerMoved(pos2(50.0, 10.0))], &mut add);
        let rects: Vec<(Color32, Color32)> = frame(&ctx, vec![], &mut add)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r) => Some((r.fill, r.stroke.color)),
                _ => None,
            })
            .collect();
        let faded = |c: Color32| c.gamma_multiply(OPT_DISABLED);
        assert_eq!(rects, vec![(faded(LIGHT.surface), faded(LIGHT.border))]);
    }

    #[test]
    fn a_hovered_selected_option_keeps_its_inset() {
        let ctx = ctx(ThemePreference::Light);
        let mut add = |ui: &mut Ui| {
            opt(ui, true, true, "x", |ui| {
                ui.label("x");
            });
        };
        frame(&ctx, vec![Event::PointerMoved(pos2(50.0, 10.0))], &mut add);
        let strokes: Vec<Color32> = frame(&ctx, vec![], &mut add)
            .into_iter()
            .flat_map(|s| match s {
                Shape::Rect(r) => vec![r.stroke.color],
                Shape::Vec(v) => v
                    .into_iter()
                    .filter_map(|s| match s {
                        Shape::Rect(r) => Some(r.stroke.color),
                        _ => None,
                    })
                    .collect(),
                _ => vec![],
            })
            .collect();
        assert!(strokes.contains(&LIGHT.border2), "{strokes:?}");
        assert!(strokes.contains(&LIGHT.primary), "{strokes:?}");
    }

    const STEPS: [Step<'static>; 4] = [
        Step {
            n: "1",
            label: "Source",
            state: StepState::Done,
            locked: false,
            title: "",
        },
        Step {
            n: "2",
            label: "Scan",
            state: StepState::Current,
            locked: false,
            title: "",
        },
        Step {
            n: "4",
            label: "Methods",
            state: StepState::Todo,
            locked: true,
            title: "",
        },
        Step {
            n: "3",
            label: "Items",
            state: StepState::Todo,
            locked: false,
            title: "",
        },
    ];

    /// `.st` inherits `text` (Edge's computed color in `Main.dc.html`), `.st.done` is
    /// `text`, `.st.cur` `surface`.
    #[test]
    fn step_labels_follow_their_state() {
        let ctx = ctx(ThemePreference::Light);
        let groups = [StepGroup {
            label: "Prepare",
            steps: &[STEPS[0], STEPS[1], STEPS[3]],
        }];
        let colors: Vec<(String, Option<Color32>)> = frame(&ctx, vec![], &mut |ui| {
            stepper(ui, &groups);
        })
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.override_text_color)),
            _ => None,
        })
        .collect();
        let of = |label: &str| {
            colors
                .iter()
                .find(|(t, _)| t == label)
                .and_then(|(_, c)| *c)
        };
        assert_eq!(of("Source"), Some(LIGHT.text));
        assert_eq!(of("Scan"), Some(LIGHT.surface));
        assert_eq!(of("Items"), Some(LIGHT.text));
    }

    /// Edge: the `.sg` is 64 high; `Source` (done) is 82 wide and `Scan` 69.23, 2px apart,
    /// at (9, 31) inside the group.
    #[test]
    fn stepper_matches_the_probe() {
        let ctx = ctx(ThemePreference::Light);
        let groups = [StepGroup {
            label: "Prepare",
            steps: &STEPS[..2],
        }];
        let shapes = frame(&ctx, vec![], &mut |ui| {
            stepper(ui, &groups);
        });
        let group = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.stroke.color == LIGHT.border => Some(r.rect),
                _ => None,
            })
            .expect("group");
        assert_eq!(group.height(), 64.0);
        let current = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.fill == LIGHT.text => Some(r.rect),
                _ => None,
            })
            .expect("current step");
        assert_eq!(current.min, group.min + vec2(9.0 + 82.0 + 2.0, 31.0));
        assert!((current.width() - 69.23).abs() < 0.1, "{current:?}");
        assert_eq!(current.height(), 26.0);
    }

    #[test]
    fn steps_report_clicks_except_locked_ones() {
        let ctx = ctx(ThemePreference::Light);
        let groups = [StepGroup {
            label: "Prepare",
            steps: &STEPS,
        }];
        let clicked = std::cell::Cell::new(None);
        let mut add = |ui: &mut Ui| {
            if let Some(at) = stepper(ui, &groups) {
                clicked.set(Some(at));
            }
        };
        click(&ctx, pos2(9.0 + 40.0, 31.0 + 13.0), &mut add);
        assert_eq!(clicked.take(), Some((0, 0)));
        click(
            &ctx,
            pos2(9.0 + 82.0 + 2.0 + 69.23 + 2.0 + 30.0, 44.0),
            &mut add,
        );
        assert_eq!(clicked.get(), None, "a locked step ignores clicks");
    }

    /// `.st:hover:not([disabled])` outranks `.st.cur`: a hovered current step is
    /// `surface2`, its label still `surface`.
    #[test]
    fn a_hovered_current_step_turns_surface2() {
        let ctx = ctx(ThemePreference::Light);
        let groups = [StepGroup {
            label: "Prepare",
            steps: &STEPS[..2],
        }];
        let mut add = |ui: &mut Ui| {
            stepper(ui, &groups);
        };
        frame(
            &ctx,
            vec![Event::PointerMoved(pos2(9.0 + 82.0 + 2.0 + 30.0, 44.0))],
            &mut add,
        );
        let fills: Vec<Color32> = frame(&ctx, vec![], &mut add)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
            .collect();
        assert!(fills.contains(&LIGHT.surface2), "{fills:?}");
        assert!(!fills.contains(&LIGHT.text), "{fills:?}");
    }

    /// A select is named, and says which option is picked.
    #[test]
    fn a_select_says_its_name_and_value() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx.enable_accesskit();
        let mut picked = 1;
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            select(
                ui,
                "n",
                "Keep",
                &mut picked,
                &["7 days", "30 days"],
                None,
                true,
            );
        });
        out.textures_delta.clear();
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let said: Vec<_> = update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::ComboBox)
            .map(|(_, n)| (n.label(), n.value()))
            .collect();
        assert_eq!(said, [(Some("Keep"), Some("30 days"))]);
    }

    /// A text box is named beside its typed value, and a password stays one.
    #[test]
    fn an_input_says_its_name_and_value() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx.enable_accesskit();
        let mut plain = "typed".to_owned();
        let mut secret = "hidden".to_owned();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            Input::new(&mut plain, "Name").show(ui);
            Input::new(&mut secret, "Passphrase")
                .password(true)
                .show(ui);
        });
        out.textures_delta.clear();
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let node = |name| {
            update
                .nodes
                .iter()
                .map(|(_, n)| n)
                .find(|n| n.label() == Some(name))
                .unwrap_or_else(|| panic!("no node named {name}"))
        };
        assert_eq!(node("Name").role(), Role::TextInput);
        assert_eq!(node("Name").value(), Some("typed"));
        assert_eq!(node("Passphrase").role(), Role::PasswordInput);
        assert_ne!(node("Passphrase").value(), Some("hidden"));
    }

    /// The note checkbox and the slider are named, and say their state.
    #[test]
    fn a_note_checkbox_and_a_slider_say_their_names() {
        use eframe::egui::accesskit::Toggled;
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx.enable_accesskit();
        let mut on = true;
        let mut v = 100.0;
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            check_note(ui, &mut on, "Verify", "Checks each file.");
            range(ui, "Limit: 100", &mut v, 0.0, 500.0, 50.0);
        });
        out.textures_delta.clear();
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let node = |role| {
            update
                .nodes
                .iter()
                .map(|(_, n)| n)
                .find(|n| n.role() == role)
                .expect("the node")
        };
        assert_eq!(node(Role::CheckBox).label(), Some("Verify"));
        assert_eq!(node(Role::CheckBox).toggled(), Some(Toggled::True));
        assert_eq!(node(Role::Slider).label(), Some("Limit: 100"));
        assert_eq!(node(Role::Slider).numeric_value(), Some(100.0));
    }

    /// Tab goes from one box straight to the next, and a click on a search box's icon
    /// still focuses its text.
    #[test]
    fn a_text_box_is_one_tab_stop() {
        use eframe::egui::{Event, Key, Modifiers, PointerButton};
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut a = String::new();
        let mut b = String::new();
        let mut run = |events: Vec<Event>| {
            let mut ids = Vec::new();
            let mut icon = pos2(0.0, 0.0);
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                icon = ui.cursor().min + vec2(14.0, 16.0);
                ids.push(Input::new(&mut a, "A").search().width(200.0).show(ui).id);
                ids.push(Input::new(&mut b, "B").width(200.0).show(ui).id);
            });
            out.textures_delta.clear();
            (ids, icon)
        };
        let tab = Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(vec![]);
        let (ids, icon) = run(vec![]);
        for want in [ids[0], ids[1]] {
            run(vec![tab.clone()]);
            run(vec![]);
            assert_eq!(ctx.memory(|m| m.focused()), Some(want));
        }
        let button = |pressed| Event::PointerButton {
            pos: icon,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(vec![Event::PointerMoved(icon)]);
        run(vec![button(true)]);
        run(vec![button(false)]);
        run(vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(ids[0]));
    }
}
