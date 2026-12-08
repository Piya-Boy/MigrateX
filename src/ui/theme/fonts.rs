//! Vendored fonts (`DESIGN.md` §4.2, `design/mockups/README.md`): Inter for UI text,
//! Noto Sans Thai for Thai, JetBrains Mono for code and paths.
//!
//! Sources, versions, hashes, and licenses: `assets/fonts/README.md`.
//! All three are variable fonts with a `wght` axis (default 400). Set another weight per
//! text with `RichText::variation("wght", 600.0)`.

use eframe::egui::{FontData, FontDefinitions, FontFamily};

const INTER: &str = "Inter";
const NOTO_SANS_THAI: &str = "Noto Sans Thai";
const JETBRAINS_MONO: &str = "JetBrains Mono";
const INTER_TABULAR: &str = "Inter Tabular Figures";
/// Family for `font-variant-numeric:tabular-nums` text: Inter with tabular figures.
pub const TABULAR: &str = "tabular";

/// egui's default fonts plus the vendored fonts, placed first in each family.
///
/// Thai text falls back from Inter or JetBrains Mono to Noto Sans Thai. egui's default
/// fonts stay last as fallbacks for symbols and emoji.
pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fonts: [(&str, &'static [u8]); 4] = [
        (
            INTER,
            include_bytes!("../../../assets/fonts/InterVariable.ttf"),
        ),
        (
            NOTO_SANS_THAI,
            include_bytes!("../../../assets/fonts/NotoSansThai-Variable.ttf"),
        ),
        (
            JETBRAINS_MONO,
            include_bytes!("../../../assets/fonts/JetBrainsMono-Variable.ttf"),
        ),
        (
            INTER_TABULAR,
            include_bytes!("../../../assets/fonts/InterTabularFigures.ttf"),
        ),
    ];
    for (name, bytes) in fonts {
        defs.font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
    }
    prepend(
        &mut defs,
        FontFamily::Proportional,
        &[INTER, NOTO_SANS_THAI],
    );
    prepend(
        &mut defs,
        FontFamily::Monospace,
        &[JETBRAINS_MONO, NOTO_SANS_THAI],
    );
    // Tabular figures first, then everything the proportional family has.
    let mut tabular = defs.families[&FontFamily::Proportional].clone();
    tabular.insert(0, INTER_TABULAR.to_owned());
    defs.families
        .insert(FontFamily::Name(TABULAR.into()), tabular);
    defs
}

fn prepend(defs: &mut FontDefinitions, family: FontFamily, names: &[&str]) {
    let list = defs.families.entry(family).or_default();
    for (i, name) in names.iter().enumerate() {
        list.insert(i, (*name).to_owned());
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::text::{Fonts, TextOptions};
    use eframe::egui::{Color32, FontId};

    use super::*;

    fn fonts() -> Fonts {
        Fonts::new(TextOptions::default(), definitions())
    }

    #[test]
    fn vendored_fonts_lead_each_family() {
        let defs = definitions();
        assert_eq!(
            defs.families[&FontFamily::Proportional][..2],
            [INTER, NOTO_SANS_THAI]
        );
        assert_eq!(
            defs.families[&FontFamily::Monospace][..2],
            [JETBRAINS_MONO, NOTO_SANS_THAI]
        );
        assert_eq!(
            defs.families[&FontFamily::Name(TABULAR.into())][..3],
            [INTER_TABULAR, INTER, NOTO_SANS_THAI]
        );
    }

    /// `assets/fonts/InterTabularFigures.ttf` holds Inter's `tnum` glyphs: every digit has
    /// the 1328/2048 em tabular advance the browser uses, the hyphen too, the space
    /// 550/2048; the face covers no letters, so they still come from Inter.
    #[test]
    fn tabular_family_has_inter_tabular_figures() {
        let mut fonts = fonts();
        let mut view = fonts.with_pixels_per_point(1.0);
        let id = FontId::new(100.0, FontFamily::Name(TABULAR.into()));
        let width = |view: &mut eframe::egui::epaint::text::FontsView<'_>, s: &str| {
            view.layout_no_wrap(s.to_owned(), id.clone(), Color32::BLACK)
                .size()
                .x
        };
        let tf = 100.0 * 1328.0 / 2048.0;
        for digit in ('0'..='9').chain(['-']) {
            let w = width(&mut view, &digit.to_string());
            assert!((w - tf).abs() < 0.01, "{digit}: {w}");
        }
        let space = width(&mut view, "0 0") - 2.0 * tf;
        // 26.86 in the font; egui keeps advances in 1/64 px steps. Inter's own is 28.13.
        assert!(
            (space - 100.0 * 550.0 / 2048.0).abs() < 0.02,
            "space: {space}"
        );
        let proportional = FontId::new(100.0, FontFamily::Proportional);
        let letters = view
            .layout_no_wrap("Ab".to_owned(), proportional, Color32::BLACK)
            .size()
            .x;
        assert_eq!(width(&mut view, "Ab"), letters);
    }

    /// The mockups use CSS font weights 400, 500, and 600.
    #[test]
    fn vendored_fonts_cover_mockup_weights() {
        let defs = definitions();
        for name in [INTER, NOTO_SANS_THAI, JETBRAINS_MONO] {
            let axes = defs.font_data[name].variation_axes();
            let wght = axes
                .iter()
                .find(|a| a.tag == "wght")
                .unwrap_or_else(|| panic!("{name} has no wght axis"));
            assert!(
                wght.range.contains(400.0) && wght.range.contains(600.0),
                "{name} wght range {:?}",
                wght.range
            );
            assert_eq!(wght.default, 400.0, "{name} default weight");
        }
    }

    /// Thai marks must be positioned by the shaper, not drawn on top of each other.
    /// "ที่" shapes into one cluster: the consonant, the vowel (U+0E35) above it,
    /// and the tone mark (U+0E48) stacked above the vowel.
    #[test]
    fn thai_marks_are_shaped() {
        let mut fonts = fonts();
        let mut view = fonts.with_pixels_per_point(1.0);
        let galley = view.layout_no_wrap(
            "\u{0E17}\u{0E35}\u{0E48}".to_owned(),
            FontId::proportional(14.0),
            Color32::BLACK,
        );
        let glyphs = &galley.rows[0].glyphs;
        assert_eq!(glyphs.len(), 3, "{glyphs:?}");
        // Drawn rectangle of a glyph: (min x, min y, max x, max y).
        let rect = |i: usize| {
            let g = &glyphs[i];
            let min = g.pos + g.uv_rect.offset;
            let max = min + g.uv_rect.size;
            (min.x, min.y, max.x, max.y)
        };
        let (base, vowel, tone) = (rect(0), rect(1), rect(2));
        let base_right = glyphs[0].pos.x + glyphs[0].advance_width;
        for mark in [vowel, tone] {
            assert!(
                mark.0 >= glyphs[0].pos.x && mark.2 <= base_right + 1.0,
                "mark not over its consonant: {glyphs:?}"
            );
        }
        assert!(vowel.3 <= base.1, "vowel overlaps consonant: {glyphs:?}");
        assert!(tone.1 < vowel.1, "tone mark not stacked: {glyphs:?}");
    }
}
