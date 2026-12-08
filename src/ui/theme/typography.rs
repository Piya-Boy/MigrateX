//! Type scale (`DESIGN.md` §4.2). Sizes are in egui points, which egui scales by the display DPI.
//!
//! Font faces come from `fonts.rs`. Monospace keeps egui's default size: `DESIGN.md` §4.2
//! gives no size for it.

use std::sync::Arc;

use eframe::egui::epaint::text::{LayoutJob, TextFormat, VariationCoords};
use eframe::egui::{Color32, FontFamily, FontId, Galley, Style, TextStyle, Ui};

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

/// One text style of `shared.css`: size, line height, and weight, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpec {
    pub size: f32,
    /// CSS `line-height`. `None` is `line-height:1`-like: the font's own height.
    pub line_height: Option<f32>,
    /// Variable-font `wght` axis value.
    pub weight: f32,
    pub mono: bool,
    /// CSS `letter-spacing`, in pixels.
    pub letter_spacing: f32,
}

impl TextSpec {
    const fn new(size: f32, line_height: f32, weight: f32) -> Self {
        Self {
            size,
            line_height: Some(line_height),
            weight,
            mono: false,
            letter_spacing: 0.0,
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
        let family = if self.mono {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        let format = TextFormat {
            font_id: FontId::new(self.size, family),
            line_height: self.line_height,
            color,
            extra_letter_spacing: self.letter_spacing,
            coords: VariationCoords::new([("wght", self.weight)]),
            ..TextFormat::default()
        };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = wrap_width.unwrap_or(f32::INFINITY);
        ui.painter().layout_job(job)
    }
}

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
}
