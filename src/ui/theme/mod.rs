//! Design tokens, fonts, icons, and Light/Dark/System themes (`DESIGN.md` §4).

#[expect(dead_code, reason = "tokens are consumed as components are ported")]
pub mod colors;
pub mod fonts;
#[expect(dead_code, reason = "icons are drawn once the shell is ported")]
pub mod icons;
#[expect(dead_code, reason = "tokens are consumed as components are ported")]
pub mod spacing;
pub mod typography;

use eframe::egui::{Context, CornerRadius, Style, Theme, ThemePreference, Visuals};

/// Theme used when no preference is stored: the mockup's initial theme (`Main.dc.html`).
pub const DEFAULT_PREFERENCE: ThemePreference = ThemePreference::Light;

/// Installs the MigrateX styles for both themes and selects `preference`.
pub fn install(ctx: &Context, preference: ThemePreference) {
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_style_of(theme, style(theme));
    }
    ctx.set_fonts(fonts::definitions());
    ctx.options_mut(|opt| opt.fallback_theme = Theme::Light);
    ctx.set_theme(preference);
}

/// The full egui style for one theme.
pub fn style(theme: Theme) -> Style {
    let mut style = Style {
        visuals: visuals(theme),
        ..Style::default()
    };
    typography::apply(&mut style);
    style
}

/// egui visuals built from the theme palette (`DESIGN.md` §4.1).
pub fn visuals(theme: Theme) -> Visuals {
    let p = colors::palette(theme);
    let mut v = match theme {
        Theme::Light => Visuals::light(),
        Theme::Dark => Visuals::dark(),
    };
    v.panel_fill = p.app_background;
    v.window_fill = p.elevated_surface;
    v.window_stroke.color = p.border;
    v.extreme_bg_color = p.surface;
    v.weak_text_color = Some(p.text_secondary);
    v.hyperlink_color = colors::INFO;
    v.warn_fg_color = colors::WARNING;
    v.error_fg_color = colors::ERROR;

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke.color = p.border;
    w.noninteractive.fg_stroke.color = p.text_primary;
    w.inactive.fg_stroke.color = p.text_primary;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = CornerRadius::same(spacing::BUTTON_RADIUS);
    }
    v
}

/// Storage value for a theme preference.
pub const fn preference_key(preference: ThemePreference) -> &'static str {
    match preference {
        ThemePreference::Light => "light",
        ThemePreference::Dark => "dark",
        ThemePreference::System => "system",
    }
}

/// Parses a stored preference. Unknown values return `None`.
pub fn parse_preference(value: &str) -> Option<ThemePreference> {
    [
        ThemePreference::Light,
        ThemePreference::Dark,
        ThemePreference::System,
    ]
    .into_iter()
    .find(|p| preference_key(*p) == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visuals_use_palette() {
        let light = visuals(Theme::Light);
        assert!(!light.dark_mode);
        assert_eq!(light.panel_fill, colors::LIGHT.app_background);
        assert_eq!(light.weak_text_color, Some(colors::LIGHT.text_secondary));

        let dark = visuals(Theme::Dark);
        assert!(dark.dark_mode);
        assert_eq!(dark.panel_fill, colors::DARK.app_background);
        assert_eq!(dark.window_fill, colors::DARK.elevated_surface);
        assert_eq!(
            dark.widgets.noninteractive.fg_stroke.color,
            colors::DARK.text_primary
        );
        assert_eq!(dark.widgets.inactive.corner_radius, CornerRadius::same(7));
    }

    #[test]
    fn install_selects_preference_and_styles() {
        let ctx = Context::default();
        install(&ctx, ThemePreference::Dark);
        assert_eq!(ctx.theme(), Theme::Dark);
        assert_eq!(
            ctx.style_of(Theme::Light).visuals.panel_fill,
            colors::LIGHT.app_background
        );
        assert_eq!(
            ctx.style_of(Theme::Dark).visuals.panel_fill,
            colors::DARK.app_background
        );

        // Fonts apply at the start of the next pass.
        let mut output = ctx.run_ui(Default::default(), |_| {});
        output.textures_delta.clear();
        let families = ctx.fonts(|f| f.definitions().families.clone());
        assert_eq!(families, fonts::definitions().families);
    }

    #[test]
    fn preference_round_trips() {
        for p in [
            ThemePreference::Light,
            ThemePreference::Dark,
            ThemePreference::System,
        ] {
            assert_eq!(parse_preference(preference_key(p)), Some(p));
        }
        assert_eq!(parse_preference("sepia"), None);
    }
}
