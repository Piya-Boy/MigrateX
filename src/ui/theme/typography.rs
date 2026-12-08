//! Type scale (`DESIGN.md` §4.2). Sizes are in egui points, which egui scales by the display DPI.
//!
//! Font faces come from `fonts.rs`. Monospace keeps egui's default size: `DESIGN.md` §4.2
//! gives no size for it.

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::epaint::text::{LayoutJob, TextFormat, VariationCoords};
use eframe::egui::{Color32, FontFamily, FontId, Galley, Style, TextStyle, Ui};

thread_local! {
    /// Set while [`min_content`] runs.
    static MIN_CONTENT: Cell<bool> = const { Cell::new(false) };
}

/// Runs `add` with text laid out as CSS min-content does: wrapped at every break the
/// text allows, but no narrower than its widest word. egui alone breaks a word that
/// does not fit; a browser lets it overflow, so a table column never gets narrower.
pub fn min_content<R>(add: impl FnOnce() -> R) -> R {
    let before = MIN_CONTENT.replace(true);
    let result = add();
    MIN_CONTENT.set(before);
    result
}

/// The pieces of `text` a line break may not split: words, with a break after a hyphen
/// as browsers make it. Thai has no spaces and stays whole (browsers break it by
/// dictionary).
fn unbreakable(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .flat_map(|word| word.split_inclusive('-'))
}

pub const PAGE_TITLE: f32 = 24.0;
pub const SECTION_TITLE: f32 = 18.0;
pub const CARD_TITLE: f32 = 14.0;
pub const BODY: f32 = 14.0;
pub const SECONDARY: f32 = 13.0;
pub const CAPTION: f32 = 12.0;
pub const BUTTON: f32 = 13.0;

/// Named text style for section titles.
pub const SECTION: &str = "section";
/// Named text style for card titles.
pub const CARD: &str = "card";
/// Named text style for secondary text.
pub const SECONDARY_TEXT: &str = "secondary";

pub fn section() -> TextStyle {
    TextStyle::Name(SECTION.into())
}

pub fn card() -> TextStyle {
    TextStyle::Name(CARD.into())
}

pub fn secondary() -> TextStyle {
    TextStyle::Name(SECONDARY_TEXT.into())
}

/// Font family of a [`TextSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Inter.
    Sans,
    /// JetBrains Mono.
    Mono,
    /// Inter with `font-variant-numeric:tabular-nums`.
    Tabular,
}

/// One text style of `shared.css`: size, line height, and weight, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpec {
    pub size: f32,
    /// CSS `line-height`. `None` is `line-height:1`-like: the font's own height.
    pub line_height: Option<f32>,
    /// Variable-font `wght` axis value.
    pub weight: f32,
    pub face: Face,
    /// CSS `letter-spacing`, in pixels.
    pub letter_spacing: f32,
}

impl TextSpec {
    pub const fn new(size: f32, line_height: f32, weight: f32) -> Self {
        Self {
            size,
            line_height: Some(line_height),
            weight,
            face: Face::Sans,
            letter_spacing: 0.0,
        }
    }

    pub const fn with_weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    fn format(self, color: Color32, weight: f32) -> TextFormat {
        let family = match self.face {
            Face::Sans => FontFamily::Proportional,
            Face::Mono => FontFamily::Monospace,
            Face::Tabular => FontFamily::Name(super::fonts::TABULAR.into()),
        };
        TextFormat {
            font_id: FontId::new(self.size, family),
            line_height: self.line_height,
            color,
            extra_letter_spacing: self.letter_spacing,
            coords: VariationCoords::new([("wght", weight)]),
            ..TextFormat::default()
        }
    }

    /// Lays the text out on one line, or wrapped at `wrap_width`.
    pub fn galley(
        self,
        ui: &Ui,
        text: &str,
        color: Color32,
        wrap_width: Option<f32>,
    ) -> Arc<Galley> {
        self.rich(ui, &[Run::plain(text)], color, wrap_width)
    }

    /// Lays out runs of plain and `<b>` text as one paragraph.
    pub fn rich(
        self,
        ui: &Ui,
        runs: &[Run<'_>],
        color: Color32,
        wrap_width: Option<f32>,
    ) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        // Text laid out without a wrap width never wraps (`white-space:nowrap`).
        let min_content = wrap_width.is_some() && MIN_CONTENT.get();
        for run in runs {
            let weight = if run.bold { BOLD } else { self.weight };
            if min_content {
                // Every piece on its own line: as wide as the widest, none split.
                for piece in unbreakable(run.text) {
                    job.append(piece, 0.0, self.format(color, weight));
                    job.append("\n", 0.0, self.format(color, weight));
                }
            } else {
                job.append(run.text, 0.0, self.format(color, weight));
            }
        }
        job.wrap.max_width = if min_content {
            f32::INFINITY
        } else {
            wrap_width.unwrap_or(f32::INFINITY)
        };
        ui.painter().layout_job(job)
    }
}

impl TextSpec {
    /// One line cut to `max_width` with a trailing `…` (`text-overflow:ellipsis`).
    pub fn truncated(self, ui: &Ui, text: &str, color: Color32, max_width: f32) -> Arc<Galley> {
        let mut job = LayoutJob::single_section(text.to_owned(), self.format(color, self.weight));
        job.wrap.max_width = max_width.max(0.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        ui.painter().layout_job(job)
    }

    /// A paragraph wrapped at `wrap_width` with every line centered (`text-align:center`).
    /// The galley's rect is centered on x = 0: paint it at `rect.min - galley.rect.min`.
    pub fn centered(self, ui: &Ui, text: &str, color: Color32, wrap_width: f32) -> Arc<Galley> {
        let mut job = LayoutJob::single_section(text.to_owned(), self.format(color, self.weight));
        job.wrap.max_width = wrap_width;
        job.halign = eframe::egui::Align::Center;
        ui.painter().layout_job(job)
    }
}

/// Weight `<b>` renders at. It asks for 700, but the mockups load Inter only up to 600,
/// and the browser uses the 600 face (same advance widths as `font-weight:600`).
pub const BOLD: f32 = 600.0;

/// A run of text in a paragraph: plain, or bold as `<b>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run<'a> {
    pub text: &'a str,
    pub bold: bool,
}

impl<'a> Run<'a> {
    pub const fn plain(text: &'a str) -> Self {
        Self { text, bold: false }
    }

    pub const fn bold(text: &'a str) -> Self {
        Self { text, bold: true }
    }
}

/// `.t-card`
pub const T_CARD: TextSpec = TextSpec::new(14.0, 20.0, 600.0);
/// Body text of `.mx`: 14/20.
pub const T_BODY: TextSpec = TextSpec::new(14.0, 20.0, 400.0);
/// 13px text on the 20px body line (`.kv`, table cells, `font-size:13px` spans).
pub const T_BODY13: TextSpec = TextSpec::new(13.0, 20.0, 400.0);
/// `.t-sub`, and 13/18 blocks (`.callout`, `.chk`).
pub const T_SUB: TextSpec = TextSpec::new(13.0, 18.0, 400.0);
/// `.t-sec`: section and dialog titles, 18/26 600.
pub const T_SEC: TextSpec = TextSpec::new(18.0, 26.0, 600.0);
/// `.modal-b`: 13px on a 19px line.
pub const T_MODAL: TextSpec = TextSpec::new(13.0, 19.0, 400.0);
/// `.field>label`: 12px 500 on the inherited 20px line.
pub const T_LABEL: TextSpec = TextSpec::new(12.0, 20.0, 500.0);
/// `.t-cap`
pub const T_CAP: TextSpec = TextSpec::new(12.0, 16.0, 400.0);
/// `.log`: JetBrains Mono 12/18.
pub const T_LOG: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(12.0, 18.0, 400.0)
};
/// `.stat b`: 24/30, 600, letter-spacing -0.01em, tabular figures.
pub const T_STAT: TextSpec = TextSpec {
    letter_spacing: -0.24,
    face: Face::Tabular,
    ..TextSpec::new(24.0, 30.0, 600.0)
};

/// `h1.t-page`: 24/32, 600, letter-spacing -0.01em.
pub const T_PAGE: TextSpec = TextSpec {
    letter_spacing: -0.24,
    ..TextSpec::new(PAGE_TITLE, 32.0, 600.0)
};
/// `.t-sec.t-num`: 18/26, 600, tabular figures.
pub const T_SEC_NUM: TextSpec = TextSpec {
    face: Face::Tabular,
    ..T_SEC
};
/// `b.t-num` at 16/20, 600 (System Status values).
pub const T_METRIC: TextSpec = TextSpec {
    face: Face::Tabular,
    ..TextSpec::new(16.0, 20.0, 600.0)
};

/// Control text with CSS `line-height:1` (buttons, badges, chips): one font height.
pub const fn control(size: f32, weight: f32) -> TextSpec {
    TextSpec {
        line_height: None,
        ..TextSpec::new(size, size, weight)
    }
}

/// Maps the type scale onto egui's text styles.
pub fn apply(style: &mut Style) {
    let proportional = |size| FontId::new(size, FontFamily::Proportional);
    let styles = &mut style.text_styles;
    styles.insert(TextStyle::Heading, proportional(PAGE_TITLE));
    styles.insert(TextStyle::Body, proportional(BODY));
    styles.insert(TextStyle::Button, proportional(BUTTON));
    styles.insert(TextStyle::Small, proportional(CAPTION));
    styles.insert(section(), proportional(SECTION_TITLE));
    styles.insert(card(), proportional(CARD_TITLE));
    styles.insert(secondary(), proportional(SECONDARY));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At min-content a paragraph wraps at its spaces and after hyphens, never inside a
    /// word: it is as wide as its widest piece. Outside it, egui splits the word.
    #[test]
    fn min_content_keeps_words_whole() {
        let ctx = eframe::egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let width = |text: &str, wrap| T_BODY13.galley(ui, text, Color32::BLACK, wrap).size().x;
            let word = width("windows)", None);
            assert!(width("(nvm-", None) < word);
            let min = min_content(|| width("Node.js (nvm-windows)", Some(0.0)));
            assert_eq!(min, word);
            assert!(
                width("Node.js (nvm-windows)", Some(0.0)) < word,
                "only inside min_content"
            );
            let runs = [Run::bold("selected"), Run::plain(" a")];
            let bold = T_BODY13.rich(ui, &runs[..1], Color32::BLACK, None).size().x;
            let min = min_content(|| T_BODY13.rich(ui, &runs, Color32::BLACK, Some(0.0)).size().x);
            assert_eq!(min, bold);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn apply_sets_design_sizes() {
        let mut style = Style::default();
        apply(&mut style);
        let size = |s: TextStyle| style.text_styles[&s].size;
        assert_eq!(size(TextStyle::Heading), 24.0);
        assert_eq!(size(TextStyle::Body), 14.0);
        assert_eq!(size(TextStyle::Button), 13.0);
        assert_eq!(size(TextStyle::Small), 12.0);
        assert_eq!(size(section()), 18.0);
        assert_eq!(size(card()), 14.0);
        assert_eq!(size(secondary()), 13.0);
    }

    /// Runs `f` in one frame with the MigrateX fonts.
    fn in_frame(f: impl FnOnce(&Ui) -> f32) -> f32 {
        let ctx = eframe::egui::Context::default();
        crate::ui::theme::install(&ctx, eframe::egui::ThemePreference::Light);
        let mut f = Some(f);
        let mut out = 0.0;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            out = (f.take().expect("one frame"))(ui);
        });
        output.textures_delta.clear();
        out
    }

    #[test]
    fn bold_runs_use_the_600_face() {
        let black = Color32::BLACK;
        let bold = in_frame(|ui| {
            T_SUB
                .rich(ui, &[Run::bold("Migration")], black, None)
                .size()
                .x
        });
        let semibold = in_frame(|ui| {
            T_SUB
                .with_weight(600.0)
                .galley(ui, "Migration", black, None)
                .size()
                .x
        });
        let regular = in_frame(|ui| T_SUB.galley(ui, "Migration", black, None).size().x);
        assert_eq!(bold, semibold);
        assert!(bold > regular, "{bold} vs {regular}");
    }

    /// `.stat b` uses tabular figures. Edge measures `<b>11</b>` and `<b>12</b>` at
    /// 30.58px: two tabular cells plus a -0.24px letter-spacing after each glyph. egui adds
    /// letter-spacing only between glyphs, so it ends 0.24px further right.
    #[test]
    fn stat_figures_are_tabular() {
        let w = in_frame(|ui| T_STAT.galley(ui, "11", Color32::BLACK, None).size().x);
        let cells = 30.58 + 0.24;
        assert!((w - cells).abs() < 0.05, "{w} vs {cells}");
        let twelve = in_frame(|ui| T_STAT.galley(ui, "12", Color32::BLACK, None).size().x);
        assert_eq!(w, twelve);
    }
}
