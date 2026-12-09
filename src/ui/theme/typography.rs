//! Type scale (`DESIGN.md` §4.2). Sizes are in egui points, which egui scales by the display DPI.
//!
//! Font faces come from `fonts.rs`. Monospace keeps egui's default size: `DESIGN.md` §4.2
//! gives no size for it.

use std::sync::Arc;

use eframe::egui::epaint::text::{LayoutJob, TextFormat, VariationCoords};
use eframe::egui::{Align, Color32, FontFamily, FontId, Galley, Style, TextStyle, Ui};
use eframe::emath::GuiRounding;

/// The caret x before each character of an unwrapped galley, and after the last: one
/// per glyph (egui keeps one per character), then each line's end. egui snaps each
/// glyph to a whole pixel; a browser keeps the fraction, so the carets add up the
/// unrounded advances (and `letter_spacing` between glyphs) instead.
fn carets(galley: &Galley, letter_spacing: f32) -> Vec<f32> {
    let mut x = Vec::new();
    for row in &galley.rows {
        let mut caret = 0.0;
        for (i, glyph) in row.glyphs.iter().enumerate() {
            if i > 0 {
                caret += letter_spacing;
            }
            x.push(caret);
            caret += glyph.advance_width;
        }
        x.push(caret);
    }
    x
}

/// Where CSS (`white-space:normal`) breaks the lines of `chars`, whose caret x positions
/// on one unwrapped line are `x` (one more than `chars`; each line starts at 0 after a
/// `\n`): the indexes of the characters that start a new line. A line is broken at its
/// last break opportunity, after a space or a hyphen, once its last word overflows
/// `width`. Unlike egui's own wrapping, the space at a line's end does not count (it
/// hangs, as in CSS), and a word wider than `width` overflows instead of splitting.
/// Thai has no spaces and stays whole (browsers break it by dictionary).
///
/// A line's width is the one egui gives its galley once laid out on its own, rounded
/// by `snap` (to `GUI_ROUNDING`): measured any other way, text laid out at its own
/// width could break.
fn css_breaks(chars: &[char], x: &[f32], width: f32, snap: impl Fn(f32) -> f32) -> Vec<usize> {
    let mut breaks = Vec::new();
    let mut start = 0;
    let mut opportunity = None;
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            start = i + 1;
            opportunity = None;
            continue;
        }
        if i > start && c != ' ' && matches!(chars[i - 1], ' ' | '-') {
            opportunity = Some(i);
        }
        if c != ' '
            && snap(x[i + 1] - x[start]) > width
            && let Some(b) = opportunity.take()
        {
            breaks.push(b);
            start = b;
        }
    }
    breaks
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

    /// Lays out runs of plain and `<b>` text as one paragraph, wrapped at `wrap_width`
    /// as CSS wraps it ([`css_breaks`]), or on one line without one
    /// (`white-space:nowrap`).
    pub fn rich(
        self,
        ui: &Ui,
        runs: &[Run<'_>],
        color: Color32,
        wrap_width: Option<f32>,
    ) -> Arc<Galley> {
        self.paragraph(ui, runs, color, wrap_width, Align::LEFT)
    }

    fn paragraph(
        self,
        ui: &Ui,
        runs: &[Run<'_>],
        color: Color32,
        wrap_width: Option<f32>,
        halign: Align,
    ) -> Arc<Galley> {
        let line = ui.painter().layout_job(self.job(runs, color, &[]));
        let Some(width) = wrap_width else {
            return line;
        };
        let chars: Vec<char> = runs.iter().flat_map(|r| r.text.chars()).collect();
        let x = carets(&line, self.letter_spacing);
        if x.len() != chars.len() + 1 {
            // Not one glyph per character: let egui wrap.
            let mut job = self.job(runs, color, &[]);
            job.wrap.max_width = width;
            job.halign = halign;
            return ui.painter().layout_job(job);
        }
        let breaks = css_breaks(&chars, &x, width, GuiRounding::round_ui);
        let mut job = self.job(runs, color, &breaks);
        job.halign = halign;
        ui.painter().layout_job(job)
    }

    /// The runs as one unwrapped job with a line break before each character index in
    /// `breaks`: the break replaces the space before it, or follows the hyphen.
    fn job(self, runs: &[Run<'_>], color: Color32, breaks: &[usize]) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY;
        let mut index = 0;
        let mut next = breaks.iter().copied().peekable();
        for run in runs {
            let weight = if run.bold { BOLD } else { self.weight };
            let spec = if run.mono {
                TextSpec {
                    size: MONO_SIZE,
                    face: Face::Mono,
                    letter_spacing: 0.0,
                    ..self
                }
            } else {
                self
            };
            let mut text = String::with_capacity(run.text.len() + breaks.len());
            for c in run.text.chars() {
                if next.peek() == Some(&index) {
                    next.next();
                    text.push('\n');
                }
                if c == ' ' && next.peek() == Some(&(index + 1)) {
                    next.next();
                    text.push('\n');
                } else {
                    text.push(c);
                }
                index += 1;
            }
            let mut format = spec.format(run.color.unwrap_or(color), weight);
            if runs.iter().any(|r| r.mono) {
                format.valign = Align::TOP;
                if run.mono {
                    format.line_height = self.line_height.map(|h| h + MONO_LINE_EXTRA);
                }
            }
            job.append(&text, 0.0, format);
        }
        job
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
        self.paragraph(
            ui,
            &[Run::plain(text)],
            color,
            Some(wrap_width),
            Align::Center,
        )
    }
}

/// Weight `<b>` renders at. It asks for 700, but the mockups load Inter only up to 600,
/// and the browser uses the 600 face (same advance widths as `font-weight:600`).
pub const BOLD: f32 = 600.0;
/// `.t-mono`'s `font-size:12px`.
const MONO_SIZE: f32 = 12.0;
/// A `.t-mono` run deepens its 13px paragraph's line by a pixel. Chrome rounds each
/// font's ascent and descent to whole pixels: on a 13px Inter line JetBrains Mono 12
/// reaches 1 lower (descent 4 against 3) and no higher, so `.t-sub` (13/18) with an ID
/// is 19 tall (Migration Progress's subtitle). The Inter runs keep the top of the line.
const MONO_LINE_EXTRA: f32 = 1.0;

/// A run of text in a paragraph: plain, or bold as `<b>`, in the paragraph's color or
/// its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run<'a> {
    pub text: &'a str,
    pub bold: bool,
    pub color: Option<Color32>,
    /// `<span class="t-mono">`: JetBrains Mono 12px on the paragraph's line.
    pub mono: bool,
}

impl<'a> Run<'a> {
    pub const fn plain(text: &'a str) -> Self {
        Self {
            text,
            bold: false,
            color: None,
            mono: false,
        }
    }

    pub const fn bold(text: &'a str) -> Self {
        Self {
            text,
            bold: true,
            color: None,
            mono: false,
        }
    }

    /// Plain text in its own color: a `<span class="muted">` in the paragraph.
    pub const fn colored(text: &'a str, color: Color32) -> Self {
        Self {
            text,
            bold: false,
            color: Some(color),
            mono: false,
        }
    }

    /// An ID in `.t-mono` inside a paragraph.
    pub const fn mono(text: &'a str) -> Self {
        Self {
            text,
            bold: false,
            color: None,
            mono: true,
        }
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

    /// CSS breaks: after a space or a hyphen, once the line's last word overflows. The
    /// space at a line's end hangs; a word wider than the line overflows whole.
    #[test]
    fn css_breaks_follow_the_browser() {
        // Every character 1 wide, so x is the caret index.
        let breaks = |text: &str, width: f32| {
            let chars: Vec<char> = text.chars().collect();
            let mut x = Vec::new();
            let mut line = 0.0;
            for &c in std::iter::once(&'\0').chain(&chars) {
                line = if c == '\n' { 1.0 } else { line + 1.0 };
                x.push(line - 1.0);
            }
            x[0] = 0.0;
            css_breaks(&chars, &x, width, |v| v)
        };
        // "ab cd" at 2: "ab" fits; the space hangs; "cd" starts line 2.
        assert_eq!(breaks("ab cd", 2.0), [3]);
        // At 5 it all fits; at 4.9 "cd" does not.
        assert_eq!(breaks("ab cd", 5.0), Vec::<usize>::new());
        assert_eq!(breaks("ab cd", 4.9), [3]);
        // A trailing space alone never breaks the line: "ab " at 2.
        assert_eq!(breaks("ab cd", 2.0), breaks("ab cd", 2.5));
        // After a hyphen, not inside a word; an overlong word overflows whole.
        assert_eq!(breaks("ab-cd", 3.0), [3]);
        assert_eq!(breaks("abcdef gh", 2.0), [7]);
        // At 0 (min-content): every opportunity, once each.
        assert_eq!(breaks("a b-c d", 0.0), [2, 4, 6]);
        // A newline starts a new line: "abc" fits again after it.
        assert_eq!(breaks("abc\nabc", 3.0), Vec::<usize>::new());
        // "a  b": the break replaces the last space.
        assert_eq!(breaks("a  b", 1.0), [3]);
        // After a newline a line starts over, even past a break on the line before.
        assert_eq!(
            breaks(
                "aa bb
cc dd",
                3.5
            ),
            [3, 9]
        );
    }

    /// A `.t-mono` run deepens the line by a pixel at the bottom: the Inter text keeps
    /// the place it has without it.
    #[test]
    fn a_mono_run_deepens_the_line_below() {
        let ctx = eframe::egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let plain = T_SUB.rich(ui, &[Run::plain("a")], Color32::BLACK, None);
            let runs = [Run::mono("MX-1"), Run::plain("a")];
            let mixed = T_SUB.rich(ui, &runs, Color32::BLACK, None);
            assert_eq!(plain.size().y, 18.0);
            assert_eq!(mixed.size().y, 19.0);
            let y = |g: &Galley| g.rows[0].glyphs.last().expect("a").pos.y;
            assert_eq!(y(&mixed), y(&plain));
            let mono = mixed.job.sections[0].format.font_id.clone();
            assert_eq!((mono.size, mono.family), (12.0, FontFamily::Monospace));
        });
        out.textures_delta.clear();
    }

    /// Laid out at 0, a paragraph is as wide as its widest piece (min-content); the
    /// break replaces the space, and `<b>` runs keep their weight.
    #[test]
    fn wrapped_text_keeps_words_whole() {
        let ctx = eframe::egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let width = |text: &str, wrap| T_BODY13.galley(ui, text, Color32::BLACK, wrap).size().x;
            let word = width("windows)", None);
            assert!(width("(nvm-", None) < word);
            assert_eq!(width("Node.js (nvm-windows)", Some(0.0)), word);
            let runs = [Run::bold("selected"), Run::plain(" a")];
            let bold = T_BODY13.rich(ui, &runs[..1], Color32::BLACK, None).size().x;
            let g = T_BODY13.rich(ui, &runs, Color32::BLACK, Some(0.0));
            assert_eq!(g.size().x, bold);
            assert_eq!(g.text(), "selected\na");
            let one = T_BODY13.galley(ui, "a b", Color32::BLACK, None).size().x;
            let fits = T_BODY13.galley(ui, "a b", Color32::BLACK, Some(one));
            assert_eq!(fits.rows.len(), 1);
            assert_eq!(fits.text(), "a b");
            // Letter spacing counts: shy of its spaced width, the text breaks.
            let spaced = TextSpec {
                letter_spacing: 2.0,
                ..T_BODY13
            };
            let natural = spaced.galley(ui, "ab cd", Color32::BLACK, None).size().x;
            let g = spaced.galley(ui, "ab cd", Color32::BLACK, Some(natural - 1.0));
            assert_eq!(g.rows.len(), 2);
            // Centered lines sit on x = 0 (`text-align:center`).
            let c = T_BODY13.centered(ui, "aaaa b", Color32::BLACK, 0.0);
            assert_eq!(c.rows.len(), 2);
            assert!(c.rect.center().x.abs() < 0.5, "{:?}", c.rect);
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
