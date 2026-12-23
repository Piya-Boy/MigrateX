//! Status and filter marks from `shared.css`: `.badge` (`b-ok`, `b-warn`, `b-err`,
//! `b-info`, `b-sim`), `.dot`, `.count`, `.chip`, and `.pill`.

use eframe::egui::{
    Color32, CornerRadius, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};

use super::{BINDING, Border, Colors, DOT, Inline, Lead, PILL};
use crate::ui::theme::colors::{self, Palette};
use crate::ui::theme::typography::{Face, TextSpec};
use crate::ui::theme::{self, typography};

/// Status tone shared by badges, dots, callouts, and icon tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// No modifier: neutral.
    #[default]
    Neutral,
    Ok,
    Warn,
    Err,
    Info,
}

impl Tone {
    /// Foreground and background (`--ok`/`--ok-bg` and so on).
    pub fn colors(self, p: &Palette) -> (Color32, Color32) {
        match self {
            Self::Neutral => (p.text2, p.mute_bg),
            Self::Ok => (p.ok, p.ok_bg),
            Self::Warn => (p.warn, p.warn_bg),
            Self::Err => (p.err, p.err_bg),
            Self::Info => (p.inf, p.inf_bg),
        }
    }

    /// Solid color of `.dot` and `.bar` fills (`--success` and so on).
    pub fn solid(self, p: &Palette) -> Color32 {
        match self {
            Self::Neutral => p.text3,
            Self::Ok => colors::SUCCESS,
            Self::Warn => colors::WARNING,
            Self::Err => colors::ERROR,
            Self::Info => colors::INFO,
        }
    }
}

/// Label size of every `<button>` in the mockups (`:is(.mx,.page) button`).
const BUTTON_FONT: f32 = 13.0;

/// `.badge`: 20px high, 8px padding, radius 6, 12px weight 500, 4px icon gap.
pub fn badge(ui: &mut Ui, tone: Tone, icon: Option<Lead>, label: &str) -> Response {
    let p = theme::palette(ui);
    let (content, fill) = tone.colors(p);
    badge_box(icon, label, Border::None).show(
        ui,
        |_| Colors {
            fill,
            border: Color32::TRANSPARENT,
            content,
        },
        1.0,
    )
}

/// A `.badge` whose text nodes are separate flex items (`{{a}} · {{b}}`): each part
/// sits the badge's 4px gap from the next, without the spaces between them.
pub fn badge_parts(ui: &mut Ui, tone: Tone, parts: &[&str]) -> Response {
    let p = theme::palette(ui);
    let (content, fill) = tone.colors(p);
    let spec = typography::control(12.0, 500.0);
    let galleys: Vec<_> = parts
        .iter()
        .map(|part| spec.galley(ui, part, content, None))
        .collect();
    let text: f32 = galleys.iter().map(|g| g.size().x).sum();
    let gaps = 4.0 * parts.len().saturating_sub(1) as f32;
    let (rect, response) =
        ui.allocate_exact_size(vec2(2.0 * 8.0 + text + gaps, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    let mut x = rect.left() + 8.0;
    for g in galleys {
        // Half a pixel goes up, as in [`badge`].
        let y = rect.top() + ((rect.height() - g.size().y) / 2.0).floor();
        let width = g.size().x;
        ui.painter().galley(pos2(x, y), g, content);
        x += width + 4.0;
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, parts.join(" ")));
    response
}

/// `.badge.b-sim`: the dashed "Simulated" mark on fixture data.
pub fn sim_badge(ui: &mut Ui, icon: Option<Lead>, label: &str) -> Response {
    let p = theme::palette(ui);
    badge_box(icon, label, Border::Dashed).show(
        ui,
        |_| Colors {
            fill: Color32::TRANSPARENT,
            border: p.border2,
            content: p.text3,
        },
        1.0,
    )
}

fn badge_box<'a>(icon: Option<Lead>, label: &'a str, border: Border) -> Inline<'a> {
    Inline {
        height: 20.0,
        pad_x: 8.0,
        min_width: 0.0,
        radius: 6,
        text: typography::control(12.0, 500.0),
        gap: 4.0,
        border,
        lead: icon,
        label,
        note: None,
        trail: None,
        sense: Sense::hover(),
        square: false,
        text_up: true,
        first: None,
        start: false,
    }
}

/// `.dot`: an 8px status circle.
pub fn dot(ui: &mut Ui, tone: Tone) -> Response {
    let color = tone.solid(theme::palette(ui));
    let (rect, response) = ui.allocate_exact_size(vec2(DOT, DOT), Sense::hover());
    ui.painter().circle_filled(rect.center(), DOT / 2.0, color);
    response
}

/// A `.count` pinned to the top right of `anchor` (the bell's: `min-width:16px;
/// height:16px;font-size:10px`), painted over it without taking space.
pub fn corner_count(ui: &Ui, anchor: Rect, label: &str) {
    const HEIGHT: f32 = 16.0;
    const PAD_X: f32 = 5.0;
    let g = typography::control(10.0, 600.0).galley(ui, label, colors::WHITE, None);
    let width = (g.size().x + 2.0 * PAD_X).max(HEIGHT);
    let rect = Rect::from_min_size(
        pos2(anchor.right() - width, anchor.top()),
        vec2(width, HEIGHT),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(PILL), colors::ERROR);
    painter.galley(rect.center() - g.size() / 2.0, g, colors::WHITE);
}

/// `.count`: a red pill with a white number, at least 18px wide.
pub fn count(ui: &mut Ui, label: &str) -> Response {
    Inline {
        height: 18.0,
        pad_x: 5.0,
        min_width: 18.0,
        radius: PILL,
        text: typography::control(11.0, 600.0),
        gap: 0.0,
        border: Border::None,
        lead: None,
        label,
        note: None,
        trail: None,
        sense: Sense::hover(),
        square: false,
        text_up: false,
        first: None,
        start: false,
    }
    .show(
        ui,
        |_| Colors {
            fill: colors::ERROR,
            border: Color32::TRANSPARENT,
            content: colors::WHITE,
        },
        1.0,
    )
}

/// `.chip`: a 26px filter pill; `on` inverts it to `surface` on `text`.
///
/// Like every button, its label is 13px in `text` (`:is(.mx,.page) button` outranks
/// `.chip`'s 12px `text2`); `.chip.on` is more specific and keeps `surface`.
pub fn chip(ui: &mut Ui, label: &str, icon: Option<Lead>, on: bool) -> Response {
    let response = chip_with(ui, label, icon, None, None, on);
    toggled(&response, label, on);
    response
}

/// A `.chip` that does something when clicked and is never on, as the hidden widgets'
/// chips: a plain button, which the caller names.
pub fn chip_action(ui: &mut Ui, label: &str, icon: Option<Lead>) -> Response {
    chip_with(ui, label, icon, None, None, false)
}

/// Names a filter chip and says whether it is the one picked.
fn toggled(response: &Response, name: &str, on: bool) {
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
}

/// A `.chip` led by a job id in `.t-mono` (12px 500), 4px before its label, as
/// Recovery's job chips have.
pub fn chip_id(ui: &mut Ui, id: &str, label: &str, on: bool) -> Response {
    let label = format!("{id}{BINDING}{label}");
    let response = chip_with(ui, &label, None, None, Some(CHIP_ID), on);
    toggled(&response, &label, on);
    response
}

const CHIP_ID: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(12.0, 16.0, 500.0)
};

/// A `.chip` with a count after its label in `.faint` (`text3`) with
/// `margin-left:2px`, as the category chips of Item Selection have.
pub fn chip_count(ui: &mut Ui, label: &str, count: &str, on: bool) -> Response {
    let faint = theme::palette(ui).text3;
    let response = chip_with(ui, label, None, Some((count, faint, 2.0)), None, on);
    toggled(&response, &format!("{label} {count}"), on);
    response
}

/// A `.chip` whose count follows its label after a space (`{{label}} <span
/// class="faint">`): the space collapses at the flex item's end, so only the chip's 4px
/// gap separates them, as Migration Preview's risk chips have.
pub fn chip_tally(ui: &mut Ui, label: &str, count: &str, on: bool) -> Response {
    let faint = theme::palette(ui).text3;
    let response = chip_with(ui, label, None, Some((count, faint, 0.0)), None, on);
    toggled(&response, &format!("{label} {count}"), on);
    response
}

fn chip_with(
    ui: &mut Ui,
    label: &str,
    icon: Option<Lead>,
    note: Option<(&str, Color32, f32)>,
    first: Option<TextSpec>,
    on: bool,
) -> Response {
    let p = theme::palette(ui);
    Inline {
        height: 26.0,
        pad_x: 10.0,
        min_width: 0.0,
        radius: PILL,
        text: typography::control(BUTTON_FONT, 500.0),
        gap: 4.0,
        border: Border::Solid,
        lead: icon,
        label,
        note,
        trail: None,
        sense: Sense::click(),
        square: false,
        text_up: false,
        first,
        start: false,
    }
    .show(
        ui,
        |_| {
            if on {
                Colors {
                    fill: p.text,
                    border: p.text,
                    content: p.surface,
                }
            } else {
                Colors {
                    fill: p.surface,
                    border: p.border2,
                    content: p.text,
                }
            }
        },
        1.0,
    )
}

/// `.pill`: the 28px top-bar status button, `surface2` on hover. `icon` is a
/// leading icon or `.dot`. Label 13px `text`, as on every button.
pub fn pill(ui: &mut Ui, label: &str, icon: Option<Lead>) -> Response {
    let p = theme::palette(ui);
    let response = Inline {
        height: 28.0,
        pad_x: 10.0,
        min_width: 0.0,
        radius: PILL,
        text: typography::control(BUTTON_FONT, 500.0),
        gap: 6.0,
        border: Border::Solid,
        lead: icon,
        label,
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
        |hovered| Colors {
            fill: if hovered { p.surface2 } else { p.surface },
            border: p.border,
            content: p.text,
        },
        1.0,
    );
    super::button_name(&response, label);
    response
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, ThemePreference};

    use super::*;
    use crate::ui::components::tests::{measure, rects, size};
    use crate::ui::theme::colors::{DARK, LIGHT};
    use crate::ui::theme::icons::Icon;

    #[test]
    fn heights_follow_the_class_rules() {
        assert_eq!(
            size(&measure(|ui| badge(ui, Tone::Ok, None, "Valid")))[1],
            20.0
        );
        assert_eq!(
            size(&measure(|ui| sim_badge(ui, None, "Simulated")))[1],
            20.0
        );
        assert_eq!(size(&measure(|ui| chip(ui, "All", None, true)))[1], 26.0);
        assert_eq!(
            size(&measure(|ui| pill(
                ui,
                "LAN",
                Some(Lead::Dot(colors::SUCCESS))
            )))[1],
            28.0
        );
        assert_eq!(size(&measure(|ui| dot(ui, Tone::Ok))), [DOT, DOT]);
        // One digit is narrower than the 18px minimum.
        assert_eq!(size(&measure(|ui| count(ui, "4"))), [18.0, 18.0]);
        assert!(size(&measure(|ui| count(ui, "1234")))[0] > 18.0);
        let plain = measure(|ui| badge(ui, Tone::Ok, None, "Valid"));
        let iconed =
            measure(|ui| badge(ui, Tone::Ok, Some(Lead::Icon(Icon::Check, 12.0)), "Valid"));
        assert_eq!(size(&iconed)[0] - size(&plain)[0], 12.0 + 4.0);
    }

    /// Label tops inside the box, against Edge's glyph rows (`design/fidelity/
    /// components.md`): a badge's 12px label goes to the pixel above its half-pixel
    /// center, a count's 11px label stays on it for egui to round down.
    #[test]
    fn labels_sit_where_edge_draws_them() {
        let label_top = |add: &dyn Fn(&mut Ui) -> Response| {
            let ctx = Context::default();
            crate::ui::theme::install(&ctx, ThemePreference::Light);
            let mut boxed = None;
            let mut output = ctx.run_ui(Default::default(), |ui| boxed = Some(add(ui).rect));
            output.textures_delta.clear();
            let text = output
                .shapes
                .into_iter()
                .find_map(|c| match c.shape {
                    eframe::egui::Shape::Text(t) => Some(t.pos.y),
                    _ => None,
                })
                .expect("label");
            text - boxed.expect("frame ran").top()
        };
        assert_eq!(label_top(&|ui| badge(ui, Tone::Ok, None, "Detected")), 2.0);
        assert_eq!(label_top(&|ui| sim_badge(ui, None, "Simulated")), 2.0);
        assert_eq!(label_top(&|ui| count(ui, "4")), 2.5);
    }

    /// Widths from `getBoundingClientRect` in Edge, for the same markup on `shared.css`
    /// (`design/fidelity/components.md`).
    #[test]
    fn widths_match_the_rendered_mockup_css() {
        let close = |r: Response, css: f32| (size(&r)[0] - css).abs() < 0.1;
        let shield = Some(Lead::Icon(Icon::Shield, 12.0));
        assert!(close(
            measure(|ui| sim_badge(ui, shield, "Simulated")),
            90.94
        ));
        let dot = Some(Lead::Dot(colors::SUCCESS));
        assert!(close(
            measure(|ui| pill(ui, "LAN · WORKSTATION-NEW", dot)),
            205.75
        ));
        let check = Some(Lead::Icon(Icon::Shieldcheck, 12.0));
        assert!(close(
            measure(|ui| badge(ui, Tone::Ok, check, "Valid")),
            60.16
        ));
        assert!(close(
            measure(|ui| badge(ui, Tone::Neutral, None, "LAN")),
            40.38
        ));
        assert!(close(measure(|ui| chip(ui, "All", None, true)), 37.78));
    }

    #[test]
    fn tones_map_to_status_pairs() {
        assert_eq!(Tone::Neutral.colors(&LIGHT), (LIGHT.text2, LIGHT.mute_bg));
        assert_eq!(Tone::Ok.colors(&DARK), (DARK.ok, DARK.ok_bg));
        assert_eq!(Tone::Warn.colors(&LIGHT), (LIGHT.warn, LIGHT.warn_bg));
        assert_eq!(Tone::Err.colors(&DARK), (DARK.err, DARK.err_bg));
        assert_eq!(Tone::Info.colors(&LIGHT), (LIGHT.inf, LIGHT.inf_bg));
        assert_eq!(Tone::Neutral.solid(&LIGHT), LIGHT.text3);
        assert_eq!(Tone::Ok.solid(&DARK), colors::SUCCESS);
        assert_eq!(Tone::Warn.solid(&DARK), colors::WARNING);
        assert_eq!(Tone::Err.solid(&DARK), colors::ERROR);
        assert_eq!(Tone::Info.solid(&DARK), colors::INFO);
    }

    #[test]
    fn an_on_chip_inverts_and_a_badge_fills_with_its_tone() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Dark);
        let painted = rects(&ctx, |ui| {
            chip(ui, "All", None, true);
            chip(ui, "Apps", None, false);
            badge(ui, Tone::Warn, None, "Unverified");
            count(ui, "4");
        });
        let fills: Vec<_> = painted.iter().map(|r| r.fill).collect();
        assert!(fills.contains(&DARK.text), "on chip: {fills:?}");
        assert!(fills.contains(&DARK.surface), "off chip: {fills:?}");
        assert!(fills.contains(&DARK.warn_bg), "badge: {fills:?}");
        assert!(fills.contains(&colors::ERROR), "count: {fills:?}");
    }

    /// A filter chip says whether it is picked and how many it holds; a chip that only
    /// acts is not announced as a toggle.
    #[test]
    fn a_chip_says_what_it_is() {
        let ctx = eframe::egui::Context::default();
        crate::ui::theme::install(&ctx, eframe::egui::ThemePreference::Light);
        ctx.enable_accesskit();
        let draw = || {
            ctx.run_ui(Default::default(), |ui| {
                chip_count(ui, "Apps", "5", true);
                chip_action(ui, "Show jobs", None);
            })
        };
        draw().textures_delta.clear();
        let mut out = draw();
        out.textures_delta.clear();
        let nodes = out
            .platform_output
            .accesskit_update
            .expect("accesskit")
            .nodes;
        let toggled = |name: &str| {
            let found = nodes.iter().find(|(_, n)| n.label() == Some(name));
            found.map(|(_, n)| n.toggled().is_some())
        };
        assert_eq!(toggled("Apps 5"), Some(true));
        // `chip_action` leaves the naming to its caller.
        assert_eq!(toggled("Show jobs"), None);
        assert!(
            nodes
                .iter()
                .all(|(_, n)| { n.toggled().is_none() || n.label() == Some("Apps 5") })
        );
    }
}
