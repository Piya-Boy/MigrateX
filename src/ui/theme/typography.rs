//! Type scale (`DESIGN.md` §4.2). Sizes are in egui points, which egui scales by the display DPI.
//!
//! Inter and Noto Sans Thai are not vendored yet, so text renders with egui's default fonts.
//! Monospace keeps egui's default size: `DESIGN.md` §4.2 gives no size for it.

use eframe::egui::{FontFamily, FontId, Style, TextStyle};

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
