//! Color tokens and Light/Dark theme mapping (`DESIGN.md` §4.1, §4.5).

use eframe::egui::{Color32, Theme};

/// Slate foundation scale.
pub mod slate {
    use eframe::egui::Color32;

    pub const S950: Color32 = Color32::from_rgb(0x02, 0x06, 0x17);
    pub const S900: Color32 = Color32::from_rgb(0x0F, 0x17, 0x2A);
    pub const S800: Color32 = Color32::from_rgb(0x1E, 0x29, 0x3B);
    pub const S700: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);
    pub const S600: Color32 = Color32::from_rgb(0x47, 0x55, 0x69);
    pub const S500: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);
    pub const S400: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
    pub const S300: Color32 = Color32::from_rgb(0xCB, 0xD5, 0xE1);
    pub const S200: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0);
    pub const S100: Color32 = Color32::from_rgb(0xF1, 0xF5, 0xF9);
    pub const S50: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
}

/// Semantic colors, shared by both themes.
pub const PRIMARY: Color32 = slate::S500;
pub const SUCCESS: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
pub const WARNING: Color32 = Color32::from_rgb(0xD9, 0x77, 0x06);
pub const ERROR: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
pub const INFO: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);

/// Theme-dependent surface and text colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub app_background: Color32,
    pub surface: Color32,
    pub elevated_surface: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub border: Color32,
}

pub const LIGHT: Palette = Palette {
    app_background: slate::S50,
    surface: Color32::WHITE,
    elevated_surface: Color32::WHITE,
    text_primary: slate::S900,
    text_secondary: slate::S600,
    border: slate::S200,
};

pub const DARK: Palette = Palette {
    app_background: slate::S950,
    surface: slate::S900,
    elevated_surface: slate::S800,
    text_primary: slate::S100,
    text_secondary: slate::S300,
    border: slate::S800,
};

pub const fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Light => &LIGHT,
        Theme::Dark => &DARK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_values_match_design_tokens() {
        assert_eq!(slate::S950.to_hex(), "#020617ff");
        assert_eq!(slate::S500.to_hex(), "#64748bff");
        assert_eq!(slate::S50.to_hex(), "#f8fafcff");
        assert_eq!(SUCCESS.to_hex(), "#16a34aff");
        assert_eq!(WARNING.to_hex(), "#d97706ff");
        assert_eq!(ERROR.to_hex(), "#dc2626ff");
        assert_eq!(INFO.to_hex(), "#2563ebff");
    }

    #[test]
    fn palette_selects_theme() {
        assert_eq!(palette(Theme::Light).app_background, slate::S50);
        assert_eq!(palette(Theme::Dark).app_background, slate::S950);
        assert_eq!(palette(Theme::Dark).elevated_surface, slate::S800);
        assert_eq!(palette(Theme::Dark).text_secondary, slate::S300);
    }
}
