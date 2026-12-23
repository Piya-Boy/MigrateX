//! Buttons from `shared.css`: `.btn` with the `-p`, `-d`, `-g`, `-s`, `-i` modifiers,
//! `.icon-btn`, and `.lnk`.

use eframe::egui::{Color32, CursorIcon, Response, Sense, Stroke, Ui};

use super::{Border, Colors, DISABLED_OPACITY, Inline, Lead, focus_ring};
use crate::ui::theme::colors::{self, Palette};
use crate::ui::theme::icons::Icon;
use crate::ui::theme::{self, typography};

/// `.btn` height, and `.btn-s`.
pub const HEIGHT: f32 = 32.0;
pub const HEIGHT_SMALL: f32 = 28.0;
/// Horizontal padding of `.btn`, and `.btn-s`.
const PAD_X: f32 = 12.0;
const PAD_X_SMALL: f32 = 10.0;
/// Gap between icon and label.
const GAP: f32 = 6.0;
pub const RADIUS: u8 = 7;
/// Label text: 13px, weight 500, `line-height:1`.
///
/// `.btn-s` declares 12px, but `:is(.mx,.page) button{font-size:13px}` is more specific,
/// so every button label renders at 13px (computed style in the rendered mockup).
const FONT: f32 = 13.0;
const WEIGHT: f32 = 500.0;

/// `.btn` color modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Default,
    /// `.btn-p`
    Primary,
    /// `.btn-d`
    Danger,
    /// `.btn-g`
    Ghost,
}

impl Kind {
    /// Colors from the `.btn*` rules, with `:hover` applied when `hovered`.
    ///
    /// Content is always `text`: `:is(.mx,.page) button{color:inherit}` outranks the
    /// `color` of `.btn`, `.btn-p`, and `.btn-d`, so the rendered mockup shows dark labels
    /// on primary and danger fills in Light, light labels in Dark.
    pub fn colors(self, p: &Palette, hovered: bool) -> Colors {
        match self {
            Self::Default => Colors {
                fill: if hovered { p.surface2 } else { p.surface },
                border: p.border2,
                content: p.text,
            },
            Self::Primary => {
                let fill = if hovered { p.primary_h } else { p.primary };
                Colors {
                    fill,
                    border: fill,
                    content: p.text,
                }
            }
            Self::Danger => {
                let fill = if hovered {
                    colors::DANGER_HOVER
                } else {
                    colors::ERROR
                };
                Colors {
                    fill,
                    border: fill,
                    content: p.text,
                }
            }
            Self::Ghost => Colors {
                fill: if hovered {
                    p.surface2
                } else {
                    Color32::TRANSPARENT
                },
                border: Color32::TRANSPARENT,
                content: p.text,
            },
        }
    }
}

/// A `.btn`. Build it, then call [`Button::show`].
#[must_use]
#[derive(Clone, Copy)]
pub struct Button<'a> {
    label: &'a str,
    icon: Option<(Icon, f32)>,
    icon_end: Option<(Icon, f32)>,
    kind: Kind,
    small: bool,
    /// `style="height:…;font-size:…"`: another height and label size.
    size: Option<(f32, f32)>,
    /// Stretched to the width available (a flex column's `align-items:stretch`).
    full_width: bool,
    /// Content against the left padding (`justify-content:flex-start`).
    start: bool,
    enabled: bool,
    color: Option<Color32>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            icon_end: None,
            kind: Kind::Default,
            small: false,
            size: None,
            full_width: false,
            start: false,
            enabled: true,
            color: None,
        }
    }

    /// Label and icon color when the parent sets one: `color:inherit` makes a button take
    /// its parent's color (`text2` inside `.empty`, for instance). Default `text`.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// A square `.btn-i` with only an icon.
    pub fn icon_only(icon: Icon, size: f32) -> Self {
        Self::new("").icon(icon, size)
    }

    /// Leading icon at `size` px, as `<dc-import name="Icon" size=…>` inside the button.
    pub fn icon(mut self, icon: Icon, size: f32) -> Self {
        self.icon = Some((icon, size));
        self
    }

    /// Trailing icon at `size` px, after the label (Continue's arrow).
    pub fn icon_end(mut self, icon: Icon, size: f32) -> Self {
        self.icon_end = Some((icon, size));
        self
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub fn primary(self) -> Self {
        self.kind(Kind::Primary)
    }

    /// `.btn-s`
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// An inline `height` and `font-size` (Final Confirmation's 40px Start button at
    /// 14px).
    pub fn size(mut self, height: f32, font: f32) -> Self {
        self.size = Some((height, font));
        self
    }

    /// As wide as the space available, the content centered (`justify-content:center`).
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// The content at the left, not centered: `justify-content:flex-start`.
    pub fn align_start(mut self) -> Self {
        self.start = true;
        self
    }

    /// `false` is the `[disabled]` attribute: faded, no hover, not clickable.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (height, pad_x) = if self.small {
            (HEIGHT_SMALL, PAD_X_SMALL)
        } else {
            (HEIGHT, PAD_X)
        };
        let (height, font) = self.size.unwrap_or((height, FONT));
        let min_width = if self.full_width {
            ui.available_width()
        } else {
            0.0
        };
        let p = theme::palette(ui);
        let enabled = self.enabled;
        let kind = self.kind;
        let color = self.color;
        let response = Inline {
            height,
            pad_x,
            min_width,
            radius: RADIUS,
            text: typography::control(font, WEIGHT),
            gap: GAP,
            border: Border::Solid,
            lead: self.icon.map(|(i, s)| Lead::Icon(i, s)),
            label: self.label,
            note: None,
            trail: self.icon_end.map(|(i, s)| Lead::Icon(i, s)),
            sense: if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
            square: self.label.is_empty(),
            text_up: false,
            first: None,
            start: self.start,
        }
        .show(
            ui,
            |hovered| {
                let mut c = kind.colors(p, enabled && hovered);
                if let Some(color) = color {
                    c.content = color;
                }
                c
            },
            if enabled { 1.0 } else { DISABLED_OPACITY },
        );
        // Named by its label and disabled with it; icon buttons are named by the caller.
        let label = self.label;
        if !label.is_empty() {
            response.widget_info(|| {
                eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, enabled, label)
            });
        }
        if enabled {
            response
        } else {
            response.on_hover_cursor(CursorIcon::NotAllowed)
        }
    }
}

/// [`icon_button`] named for screen readers, with the mockup's `title` as a tip below.
pub fn named_icon_button(ui: &mut Ui, icon: Icon, size: f32, name: &str, title: &str) -> Response {
    use eframe::egui::{Role, WidgetInfo};
    let response = icon_button(ui, icon, size);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    super::overlay::tip(ui, &response, title, super::overlay::TipSide::Below);
    response
}

/// `.icon-btn`: a borderless 32px square showing `icon` in `text`, `surface2` on hover.
///
/// `.icon-btn` declares `text2`, but `color:inherit` on buttons outranks it.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32) -> Response {
    icon_button_sized(ui, icon, size, HEIGHT)
}

/// An `.icon-btn` resized by an inline `width`/`height` (24px in `.toast`).
pub fn icon_button_sized(ui: &mut Ui, icon: Icon, size: f32, side: f32) -> Response {
    let p = theme::palette(ui);
    Inline {
        height: side,
        pad_x: 0.0,
        min_width: 0.0,
        radius: RADIUS,
        text: typography::control(FONT, WEIGHT),
        gap: 0.0,
        border: Border::None,
        lead: Some(Lead::Icon(icon, size)),
        label: "",
        note: None,
        trail: None,
        sense: Sense::click(),
        square: true,
        text_up: false,
        first: None,
        start: false,
    }
    .show(
        ui,
        |hovered| Colors {
            fill: if hovered {
                p.surface2
            } else {
                Color32::TRANSPARENT
            },
            border: Color32::TRANSPARENT,
            content: p.text,
        },
        1.0,
    )
}

/// `text-underline-offset:3px` of `.lnk`.
const LINK_UNDERLINE_OFFSET: f32 = 3.0;

/// `.lnk`: weight-500 text with a `border2` underline that turns `text` on hover.
///
/// `size` is the inherited font size; `color` is the text color (`.lnk` uses `text`,
/// `.lnk.faint` uses `text3`). `underline` false is `text-decoration:none`.
pub fn link(ui: &mut Ui, label: &str, size: f32, color: Color32, underline: bool) -> Response {
    let p = theme::palette(ui);
    let galley = typography::control(size, WEIGHT).galley(ui, label, color, None);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    response
        .widget_info(|| eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Link, true, label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if underline {
            let line = if response.hovered() {
                p.text
            } else {
                p.border2
            };
            let baseline = galley
                .rows
                .first()
                .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
                .unwrap_or(galley.size().y);
            let y = rect.top() + baseline + LINK_UNDERLINE_OFFSET;
            painter.hline(rect.x_range(), y, Stroke::new(1.0, line));
        }
        painter.galley(rect.min, galley, color);
        if response.has_focus() {
            focus_ring(painter, rect, 0);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, Id, ThemePreference};

    use super::*;
    use crate::ui::components::tests::{measure, rects, size};
    use crate::ui::theme::colors::{DARK, LIGHT};

    #[test]
    fn sizes_follow_the_btn_rules() {
        assert_eq!(size(&measure(|ui| Button::new("Add").show(ui)))[1], HEIGHT);
        assert_eq!(
            size(&measure(|ui| Button::new("Add").small().show(ui)))[1],
            HEIGHT_SMALL
        );
        assert_eq!(
            size(&measure(|ui| Button::icon_only(Icon::Plus, 14.0).show(ui))),
            [32.0, 32.0]
        );
        assert_eq!(
            size(&measure(|ui| Button::icon_only(Icon::Plus, 13.0)
                .small()
                .show(ui))),
            [28.0, 28.0]
        );
        assert_eq!(
            size(&measure(|ui| icon_button(ui, Icon::Bell, 18.0))),
            [32.0, 32.0]
        );

        // Width is border, padding, and content: 1 + 12 + icon 14 + gap 6 + label + 12 + 1.
        let text = measure(|ui| Button::new("Add").show(ui));
        let with_icon = measure(|ui| Button::new("Add").icon(Icon::Plus, 14.0).show(ui));
        assert_eq!(size(&with_icon)[0] - size(&text)[0], 14.0 + GAP);
        // Same 13px label, 10px padding instead of 12px.
        let small = measure(|ui| Button::new("Add").small().show(ui));
        assert_eq!(
            size(&text)[0] - size(&small)[0],
            2.0 * (PAD_X - PAD_X_SMALL)
        );
    }

    /// Widths from `getBoundingClientRect` in Edge, for the same markup on `shared.css`
    /// (`design/fidelity/components.md`).
    #[test]
    fn widths_match_the_rendered_mockup_css() {
        let close = |r: Response, css: f32| (size(&r)[0] - css).abs() < 0.1;
        let add = measure(|ui| Button::new("Add widget").icon(Icon::Plus, 14.0).show(ui));
        assert!(close(add, 116.88));
        let new = measure(|ui| {
            Button::new("New Migration")
                .icon(Icon::Plus, 14.0)
                .primary()
                .show(ui)
        });
        assert!(close(new, 136.42));
        let ghost = measure(|ui| Button::new("Ghost").kind(Kind::Ghost).show(ui));
        assert!(close(ghost, 62.83), "a transparent border still takes 1px");
        assert!(close(
            measure(|ui| Button::new("Small").small().show(ui)),
            55.89
        ));
        let lnk = measure(|ui| link(ui, "dev-workstation-2026-11", 13.0, LIGHT.text, true));
        assert_eq!(size(&lnk)[1], 16.0, "line-height:normal of 13px Inter");
        assert!(close(lnk, 156.59));
    }

    #[test]
    fn kinds_use_their_hover_colors() {
        assert_eq!(Kind::Default.colors(&LIGHT, false).fill, LIGHT.surface);
        assert_eq!(Kind::Default.colors(&LIGHT, true).fill, LIGHT.surface2);
        assert_eq!(Kind::Default.colors(&LIGHT, false).border, LIGHT.border2);
        assert_eq!(Kind::Primary.colors(&DARK, false).fill, DARK.primary);
        assert_eq!(Kind::Primary.colors(&DARK, true).border, DARK.primary_h);
        assert_eq!(Kind::Primary.colors(&DARK, true).content, DARK.text);
        assert_eq!(Kind::Danger.colors(&LIGHT, true).content, LIGHT.text);
        assert_eq!(Kind::Danger.colors(&LIGHT, false).fill, colors::ERROR);
        assert_eq!(Kind::Danger.colors(&LIGHT, true).fill, colors::DANGER_HOVER);
        assert_eq!(Kind::Ghost.colors(&LIGHT, false).fill, Color32::TRANSPARENT);
        assert_eq!(
            Kind::Ghost.colors(&LIGHT, false).border,
            Color32::TRANSPARENT
        );
        assert_eq!(Kind::Ghost.colors(&LIGHT, true).fill, LIGHT.surface2);
    }

    /// `color:inherit`: inside `.empty` a button label takes the parent's `text2`.
    #[test]
    fn an_inherited_color_replaces_the_label_color() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            Button::new("Add widget")
                .primary()
                .color(LIGHT.text2)
                .show(ui);
        });
        output.textures_delta.clear();
        let labels: Vec<Color32> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                eframe::egui::Shape::Text(t) => Some(t.fallback_color),
                _ => None,
            })
            .collect();
        assert_eq!(labels, [LIGHT.text2]);
    }

    #[test]
    fn a_disabled_button_cannot_be_clicked_and_fades() {
        let r = measure(|ui| Button::new("Next").primary().enabled(false).show(ui));
        assert!(!r.sense.senses_click());
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let painted = rects(&ctx, |ui| {
            Button::new("Next").primary().enabled(false).show(ui);
        });
        let faded = LIGHT.primary.gamma_multiply(DISABLED_OPACITY);
        assert!(painted.iter().any(|r| r.fill == faded), "{painted:?}");
        // Its border is the fill's color: drawn faded over the faded fill it would show
        // as a darker edge Edge does not have.
        assert!(painted.iter().all(|r| r.stroke.width == 0.0), "{painted:?}");
    }

    #[test]
    fn keyboard_focus_draws_the_info_outline() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut id = Id::NULL;
        let _ = rects(&ctx, |ui| id = Button::new("Add").show(ui).id);
        ctx.memory_mut(|m| m.request_focus(id));
        let painted = rects(&ctx, |ui| {
            Button::new("Add").show(ui);
        });
        assert!(
            painted
                .iter()
                .any(|r| r.stroke.color == colors::INFO && r.stroke.width == 2.0),
            "{painted:?}"
        );
    }

    #[test]
    fn a_link_is_underlined_in_border2() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            link(ui, "dev-workstation-2026-11", 13.0, LIGHT.text, true);
            link(ui, "Dashboard", 13.0, LIGHT.text3, false);
        });
        output.textures_delta.clear();
        let lines: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                eframe::egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines,
            [LIGHT.border2],
            "only the underlined link draws a line"
        );
    }
}
