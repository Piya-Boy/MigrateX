//! Color tokens and Light/Dark theme mapping (`DESIGN.md` §4.1, §4.5).
//!
//! Field names follow the CSS variables in `design/mockups/shared.css`, so a mockup's
//! `var(--text2)` is `palette.text2`.

use eframe::egui::{Color32, Shadow, Theme};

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

/// Fixed colors in `shared.css` class rules (`DESIGN.md` §4.5).
pub const WHITE: Color32 = Color32::WHITE;
/// `.btn-d:hover` background and border.
pub const DANGER_HOVER: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);

/// CSS `rgba(r,g,b,a)` with `a` in 0..=1, as a const color.
const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, (a * 255.0 + 0.5) as u8)
}

/// Theme-dependent tokens: the `:root` and `.mx.dark` variables of `shared.css`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub elev: Color32,
    pub border: Color32,
    pub border2: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub primary: Color32,
    pub primary_h: Color32,
    pub on_primary: Color32,
    pub ok: Color32,
    pub ok_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub err: Color32,
    pub err_bg: Color32,
    pub inf: Color32,
    pub inf_bg: Color32,
    pub mute_bg: Color32,
    /// Card shadow (`--shadow`).
    pub shadow: Shadow,
    /// Popover shadow for menus, dialogs, drawers, and toasts (`--pop`).
    pub pop: Shadow,
    pub scrim: Color32,
}

pub const LIGHT: Palette = Palette {
    bg: slate::S50,
    surface: WHITE,
    surface2: slate::S100,
    elev: WHITE,
    border: slate::S200,
    border2: slate::S300,
    text: slate::S900,
    text2: slate::S600,
    text3: slate::S500,
    primary: PRIMARY,
    primary_h: slate::S600,
    on_primary: WHITE,
    ok: Color32::from_rgb(0x15, 0x80, 0x3D),
    ok_bg: Color32::from_rgb(0xDC, 0xFC, 0xE7),
    warn: Color32::from_rgb(0xB4, 0x53, 0x09),
    warn_bg: Color32::from_rgb(0xFE, 0xF3, 0xC7),
    err: Color32::from_rgb(0xB9, 0x1C, 0x1C),
    err_bg: Color32::from_rgb(0xFE, 0xE2, 0xE2),
    inf: Color32::from_rgb(0x1D, 0x4E, 0xD8),
    inf_bg: Color32::from_rgb(0xDB, 0xEA, 0xFE),
    mute_bg: slate::S100,
    shadow: Shadow {
        offset: [0, 1],
        blur: 2,
        spread: 0,
        color: rgba(15, 23, 42, 0.06),
    },
    pop: Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: rgba(15, 23, 42, 0.18),
    },
    scrim: rgba(2, 6, 23, 0.45),
};

pub const DARK: Palette = Palette {
    bg: slate::S950,
    surface: slate::S900,
    surface2: slate::S800,
    elev: slate::S800,
    border: slate::S800,
    border2: slate::S700,
    text: slate::S100,
    text2: slate::S300,
    text3: slate::S400,
    primary: PRIMARY,
    primary_h: Color32::from_rgb(0x7C, 0x8C, 0xA5),
    on_primary: WHITE,
    ok: Color32::from_rgb(0x4A, 0xDE, 0x80),
    ok_bg: rgba(22, 163, 74, 0.18),
    warn: Color32::from_rgb(0xFB, 0xBF, 0x24),
    warn_bg: rgba(217, 119, 6, 0.2),
    err: Color32::from_rgb(0xF8, 0x71, 0x71),
    err_bg: rgba(220, 38, 38, 0.2),
    inf: Color32::from_rgb(0x60, 0xA5, 0xFA),
    inf_bg: rgba(37, 99, 235, 0.22),
    mute_bg: slate::S800,
    shadow: Shadow::NONE,
    pop: Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: rgba(0, 0, 0, 0.55),
    },
    scrim: rgba(0, 0, 0, 0.6),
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
        assert_eq!(palette(Theme::Light).bg, slate::S50);
        assert_eq!(palette(Theme::Dark).bg, slate::S950);
        assert_eq!(palette(Theme::Dark).elev, slate::S800);
        assert_eq!(palette(Theme::Dark).text2, slate::S300);
        assert_eq!(palette(Theme::Dark).text3, slate::S400);
    }

    #[test]
    fn css_alpha_rounds_like_the_stylesheet() {
        // rgba(22,163,74,.18): 0.18 * 255 = 45.9.
        assert_eq!(DARK.ok_bg, Color32::from_rgba_unmultiplied(22, 163, 74, 46));
        assert_eq!(DARK.inf_bg.a(), 56);
        assert_eq!(LIGHT.scrim, Color32::from_rgba_unmultiplied(2, 6, 23, 115));
    }
}
