//! Reusable widgets built on theme tokens: one per class of `design/mockups/shared.css`
//! (`design/UI_PORT_PROMPT.md`, Mapping Rules). Sizes are the class rules' CSS pixels.

pub mod badge;
pub mod button;
pub mod form;
pub mod overlay;
pub mod surface;
pub mod table;
pub mod text;

use std::f32::consts::{FRAC_PI_2, PI};

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};

use crate::ui::theme::colors;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::TextSpec;

/// `[disabled]` opacity of `.btn` (0.45).
pub const DISABLED_OPACITY: f32 = 0.45;
/// `:focus-visible` outline: 2px `--info`, offset 2px.
const FOCUS_WIDTH: f32 = 2.0;
const FOCUS_OFFSET: f32 = 2.0;
/// Border width of every bordered control.
const BORDER: f32 = 1.0;
/// Dash and gap length of a `dashed` line, per pixel of its width.
const DASH: f32 = 3.0;
/// Splits an [`Inline`] label where the mockup has a `{{binding}}`: the runtime puts
/// each binding in an element of its own, so `Show {{h.title}}` is two flex items `gap`
/// apart, and the space between them collapses.
pub const BINDING: char = '\u{1F}';

/// The size `add` takes when drawn left to right with no width limit, measured in a
/// hidden child that takes no input.
pub fn measure_size(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui),
) -> Vec2 {
    // A right-to-left cursor has no finite left edge, so the child starts at the left.
    let rect = Rect::from_min_size(ui.max_rect().min, vec2(f32::INFINITY, 0.0));
    let mut m = ui.new_child(
        eframe::egui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(eframe::egui::Layout::left_to_right(
                eframe::egui::Align::Center,
            ))
            .invisible(),
    );
    add(&mut m);
    m.min_rect().size()
}

/// The width `add` takes (`measure_size`).
pub fn measure_width(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui),
) -> f32 {
    measure_size(ui, salt, add).x
}

/// A click target's screen-reader name, as a `<button>`'s text or `aria-label` gives it.
pub fn button_name(response: &eframe::egui::Response, label: &str) {
    use eframe::egui::{Role, WidgetInfo};
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
}

/// Draws the `:focus-visible` outline around `rect`.
pub fn focus_ring(painter: &eframe::egui::Painter, rect: Rect, radius: u8) {
    let grow = FOCUS_OFFSET + FOCUS_WIDTH;
    painter.rect_stroke(
        rect.expand(grow),
        CornerRadius::same(radius.saturating_add(grow as u8)),
        Stroke::new(FOCUS_WIDTH, colors::INFO),
        StrokeKind::Inside,
    );
}

/// Fill, border, and content color of one widget state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub fill: Color32,
    pub border: Color32,
    pub content: Color32,
}

/// Border style of an [`Inline`] box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    None,
    Solid,
    /// `border:1px dashed`.
    Dashed,
}

/// An inline-flex box with an optional leading icon and a one-line label, centered:
/// the shape shared by `.btn`, `.badge`, `.chip`, `.pill`, and `.count`.
#[derive(Clone, Copy, Debug)]
pub struct Inline<'a> {
    pub height: f32,
    pub pad_x: f32,
    pub min_width: f32,
    pub radius: u8,
    pub text: TextSpec,
    pub gap: f32,
    pub border: Border,
    pub lead: Option<Lead>,
    pub label: &'a str,
    /// After the label, in its own color and its own `margin-left` further: a chip's
    /// count.
    pub note: Option<(&'a str, Color32, f32)>,
    /// After the label: Continue's arrow.
    pub trail: Option<Lead>,
    /// `None` makes a static element that only reports hover.
    pub sense: Sense,
    /// Square box with no padding: `.btn-i`.
    pub square: bool,
    /// A label half a pixel off the grid goes to the pixel above, not below:
    /// `.badge`, whose 12px text sits on the page's 20px line in Edge. `<button>`
    /// labels (`line-height:normal`) and `.count` land on the pixel below there,
    /// as egui rounds.
    pub text_up: bool,
    /// The label's first part in its own face: a chip's `.t-mono` job id.
    pub first: Option<TextSpec>,
    /// Content against the left padding (`justify-content:flex-start`), not centered.
    pub start: bool,
}

/// What an [`Inline`] box shows before its label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lead {
    /// `<dc-import name="Icon" size=…>`, drawn in the content color.
    Icon(Icon, f32),
    /// `<span class="dot …">`: an 8px circle in its own color.
    Dot(Color32),
}

impl Lead {
    fn width(self) -> f32 {
        match self {
            Self::Icon(_, size) => size,
            Self::Dot(_) => DOT,
        }
    }
}

/// `.dot` diameter.
pub const DOT: f32 = 8.0;

/// Rounded-pill radius (`border-radius:999px`).
pub const PILL: u8 = u8::MAX;

impl Inline<'_> {
    /// Allocates and paints the box. `colors` gets the hover state and returns the colors.
    pub fn show(self, ui: &mut Ui, colors: impl Fn(bool) -> Colors, opacity: f32) -> Response {
        let galleys: Vec<_> = self
            .label
            .split(BINDING)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .enumerate()
            .map(|(i, part)| {
                let spec = self.first.filter(|_| i == 0).unwrap_or(self.text);
                spec.galley(ui, part, Color32::PLACEHOLDER, None)
            })
            .collect();
        let note = self.note.map(|(text, color, margin)| {
            (
                self.text.galley(ui, text, Color32::PLACEHOLDER, None),
                color,
                margin,
            )
        });
        let lead_w = self.lead.map_or(0.0, Lead::width);
        // Flex items `gap` apart: the lead, each part of the label, the trail.
        let widths = self
            .lead
            .map(|_| lead_w)
            .into_iter()
            .chain(galleys.iter().map(|g| g.size().x))
            .chain(note.as_ref().map(|(g, _, margin)| margin + g.size().x))
            .chain(self.trail.map(Lead::width));
        let (count, sum) = widths.fold((0, 0.0), |(n, w), x| (n + 1, w + x));
        let content_w = sum + self.gap * (count.max(1) - 1) as f32;
        // `box-sizing:border-box` with an auto width: the 1px border adds to the
        // padding on both sides, even when it is transparent.
        let border_w = if self.border == Border::None {
            0.0
        } else {
            2.0 * BORDER
        };
        let width = if self.square {
            self.height
        } else {
            (content_w + 2.0 * self.pad_x + border_w).max(self.min_width)
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), self.sense);
        if ui.is_rect_visible(rect) {
            let fade = |c: Color32| {
                if opacity < 1.0 {
                    c.gamma_multiply(opacity)
                } else {
                    c
                }
            };
            let c = colors(response.hovered());
            let painter = ui.painter();
            let radius = CornerRadius::same(self.radius.min((self.height / 2.0) as u8));
            painter.rect_filled(rect, radius, fade(c.fill));
            match self.border {
                // A border the fill's color adds nothing; faded, it would darken the
                // edge where it overlaps the faded fill (Edge fades the whole button).
                Border::None => {}
                Border::Solid if c.border == c.fill => {}
                Border::Solid => {
                    painter.rect_stroke(
                        rect,
                        radius,
                        Stroke::new(BORDER, fade(c.border)),
                        StrokeKind::Inside,
                    );
                }
                Border::Dashed => {
                    dashed_rect(
                        painter,
                        rect.shrink(0.5),
                        f32::from(radius.nw),
                        Stroke::new(BORDER, fade(c.border)),
                    );
                }
            }
            let mut x = if self.start {
                rect.left() + self.pad_x + border_w / 2.0
            } else {
                rect.center().x - content_w / 2.0
            };
            let mark = |x: f32, mark: Lead| {
                let size = mark.width();
                let r =
                    Rect::from_min_size(pos2(x, rect.center().y - size / 2.0), Vec2::splat(size));
                match mark {
                    Lead::Icon(icon, _) => icons::paint(painter, r, icon, fade(c.content)),
                    Lead::Dot(color) => {
                        painter.circle_filled(r.center(), size / 2.0, fade(color));
                    }
                }
                size + self.gap
            };
            if let Some(lead) = self.lead {
                x += mark(x, lead);
            }
            let ppp = ui.pixels_per_point();
            let text_y = |h: f32| {
                let y = rect.center().y - h / 2.0;
                if self.text_up {
                    (y * ppp).floor() / ppp
                } else {
                    y
                }
            };
            for g in galleys {
                let pos = pos2(x, text_y(g.size().y));
                x += g.size().x + self.gap;
                painter.galley(pos, g, fade(c.content));
            }
            if let Some((g, color, margin)) = note {
                let pos = pos2(x + margin, text_y(g.size().y));
                x += margin + g.size().x + self.gap;
                painter.galley(pos, g, fade(color));
            }
            if let Some(trail) = self.trail {
                mark(x, trail);
            }
            if response.has_focus() {
                focus_ring(painter, rect, self.radius.min((self.height / 2.0) as u8));
            }
        }
        if self.sense.senses_click() {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

/// A dashed line along `rect` with rounded corners of `radius`, centered on it.
pub fn dashed_rect(painter: &eframe::egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    const ARC_STEPS: usize = 6;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -FRAC_PI_2),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), FRAC_PI_2),
        (pos2(rect.left() + r, rect.top() + r), PI),
    ];
    let mut points = vec![pos2(rect.left() + r, rect.top())];
    for (center, start) in corners {
        for step in 0..=ARC_STEPS {
            let angle = start + FRAC_PI_2 * step as f32 / ARC_STEPS as f32;
            points.push(center + r * vec2(angle.cos(), angle.sin()));
        }
    }
    points.push(pos2(rect.left() + r, rect.top()));
    let dash = DASH * stroke.width;
    painter.extend(Shape::dashed_line(&points, stroke, dash, dash));
}

#[cfg(test)]
pub(crate) mod tests {
    use eframe::egui::epaint::{RectShape, Shape};
    use eframe::egui::{Context, Rect, Response, Ui};

    /// Runs one frame with the MigrateX theme and returns what `add` reported.
    pub(crate) fn measure(add: impl FnMut(&mut Ui) -> Response) -> Response {
        let mut add = add;
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, eframe::egui::ThemePreference::Light);
        let mut out = None;
        let mut output = ctx.run_ui(Default::default(), |ui| out = Some(add(ui)));
        output.textures_delta.clear();
        out.expect("frame ran")
    }

    /// Every filled or stroked rectangle painted in one frame.
    pub(crate) fn rects(ctx: &Context, add: impl FnMut(&mut Ui)) -> Vec<RectShape> {
        let mut add = add;
        let mut output = ctx.run_ui(Default::default(), |ui| add(ui));
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|c| match c.shape {
                Shape::Rect(r) => Some(r),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn size(r: &Response) -> [f32; 2] {
        let Rect { min, max } = r.rect;
        [max.x - min.x, max.y - min.y]
    }
}
