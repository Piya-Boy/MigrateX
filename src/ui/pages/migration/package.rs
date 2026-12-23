//! Package Configuration (`PackageCfg.dc.html` in the wizard): the package's name,
//! structure, and compression; the passphrase its encryption key comes from; whether
//! secrets go in; and a summary of what the package will hold.
//!
//! The passphrase stays in this page's state: a validation run borrows it for the call,
//! and it is never stored in the workspace's state, an intent, or a notice. It is cleared from memory when replaced or dropped (`SECURITY.md` §6).

use std::fmt;

use eframe::egui::{Align, Galley, Layout, Sense, Ui, pos2, vec2};
use zeroize::{Zeroize, Zeroizing};

use super::MigrationPage;
use crate::application::services::workspace::{
    ARGON2_LANES, ARGON2_MEMORY_KIB, ARGON2_PASSES, MIN_PASSPHRASE_CHARS, Method, WorkspaceState,
    total_size,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form::{self, Input};
use crate::ui::components::{measure_width, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_title};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Package Configuration";
const SUBTITLE: &str = "The package holds everything you selected. It is encrypted \
                        automatically and checked before any restore.";
/// `freshW().pkg.name`.
pub(super) const DEFAULT_NAME: &str = "dev-workstation-2026-12";
pub(super) const NAME_REQUIRED: &str = "A name is required.";
pub(super) const NAME_INVALID: &str =
    "Remove characters that Windows does not allow in file names.";
/// Characters Windows refuses in file names; control characters are refused too.
const FORBIDDEN: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
pub(super) const GATE: &str = "Enter a package name and a passphrase of at least 12 characters.";
pub(super) const SHOW: &str = "Show";
pub(super) const HIDE: &str = "Hide";
pub(super) const GENERATE: &str = "Generate";
pub(super) const SECRETS_TITLE: &str = "Include private keys and saved credentials";
const LOCAL_SECRETS_TITLE: &str = "Include detected secrets";
const SECRETS_NOTE: &str = "Off by default. When on, SSH private keys and browser-saved \
                            logins are added to the encrypted package. They are never \
                            exported silently and never logged.";
/// Real packages take only what was detected; nothing looks for keys or logins.
const LOCAL_SECRETS_NOTE: &str = "Off by default. When on, the values and files MigrateX \
                                  detects as secrets are added to the encrypted package. \
                                  They are never exported silently and never logged.";
/// The name a real package starts with.
pub(super) const LOCAL_DEFAULT_NAME: &str = "migratex-package";
const LOST: &str =
    "MigrateX cannot recover a lost passphrase, so the package cannot be restored without it.";
/// `.card-b.col{gap:14px}` and `.g2{gap:14px}`; the column's cards 16 apart.
const BODY_GAP: f32 = 14.0;
const CARD_GAP: f32 = SPACE_4;
/// `.g2{grid-template-columns:repeat(auto-fit,minmax(320px,1fr))}`.
const G2_MIN: f32 = 320.0;
/// The passphrase row's `.row{gap:8px}`.
const ROW_GAP: f32 = SPACE_2;
const BUTTON_ICON: f32 = 14.0;
/// The Encryption header's `.ico` is 24 square with a 14px lock.
const LOCK_TILE: f32 = 24.0;
/// How far the summary's Secrets badge sits below its row's top.
const BADGE_DROP: f32 = 1.0;
/// `.kv{grid-template-columns:110px minmax(0,1fr)}` in the summary.
pub(super) const KV_LABEL: f32 = 110.0;
/// Bytes reserved for the passphrase before the buffer grows: growing would leave a copy
/// that is not cleared. 1024 bytes hold 256 characters in any script (4 bytes at most).
const DRAFT_CAPACITY: usize = 1024;
const ONE_FOLDER: &str = "One package folder";
const NO_SPLITTING: &str = "Splitting is not available yet.";
/// `.split` of Structure parts: 4 GB.
const PART_MB: f64 = 4096.0;
/// `parts` for one part per category: the mockup's fixed count.
const CATEGORY_PARTS: &str = "5 (by category)";

/// `pkg.structure`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Structure {
    #[default]
    Single,
    Category,
    Split,
}

const STRUCTURES: [(Structure, &str, &str); 3] = [
    (
        Structure::Single,
        "Single package file",
        "Easiest to move and validate.",
    ),
    (
        Structure::Category,
        "One part per category",
        "Lets you restore one category at a time.",
    ),
    (
        Structure::Split,
        "Split into 4 GB parts",
        "Fits FAT32 drives and resumes quickly.",
    ),
];

/// `pkg.compress`, with the mockup's estimate factor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compression {
    None,
    Fast,
    #[default]
    Balanced,
}

const COMPRESSIONS: [(Compression, &str, f64); 3] = [
    (Compression::None, "None (fastest)", 1.0),
    (Compression::Fast, "Fast", 0.82),
    (Compression::Balanced, "Balanced", 0.68),
];

/// The passphrase being typed. Cleared from memory when replaced or dropped; `Debug`
/// hides it.
pub struct Draft(Zeroizing<String>);

impl Default for Draft {
    fn default() -> Self {
        Self(Zeroizing::new(String::with_capacity(DRAFT_CAPACITY)))
    }
}

impl fmt::Debug for Draft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Draft(..)")
    }
}

impl Draft {
    /// Its length in characters, as `Passphrase::new` counts them.
    pub fn chars(&self) -> usize {
        self.0.chars().count()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text to edit in place, in the buffer that is cleared on drop.
    pub fn text_mut(&mut self) -> &mut String {
        &mut self.0
    }

    /// Clears the old text from memory, then holds `text`.
    pub fn replace(&mut self, text: &str) {
        self.0.zeroize();
        self.0.push_str(text);
    }
}

/// `w.pkg` and the step's Show state.
#[derive(Debug)]
pub struct PackageForm {
    pub name: String,
    pub structure: Structure,
    pub compression: Compression,
    pub passphrase: Draft,
    /// The passphrase is shown as text (the component's `show`, reset when the step is
    /// left).
    pub show: bool,
    pub secrets: bool,
}

impl Default for PackageForm {
    fn default() -> Self {
        Self {
            name: DEFAULT_NAME.to_owned(),
            structure: Structure::default(),
            compression: Compression::default(),
            passphrase: Draft::default(),
            show: false,
            secrets: false,
        }
    }
}

impl PackageForm {
    /// Why the name cannot be used, if it cannot.
    pub fn name_problem(&self) -> Option<&'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            Some(NAME_REQUIRED)
        } else if name
            .chars()
            .any(|c| FORBIDDEN.contains(&c) || c.is_control())
        {
            Some(NAME_INVALID)
        } else {
            None
        }
    }

    /// `stepGate`: a usable name and a passphrase long enough to seal with.
    pub fn blocker(&self) -> Option<&'static str> {
        let short = self.passphrase.chars() < MIN_PASSPHRASE_CHARS;
        (self.name_problem().is_some() || short).then_some(GATE)
    }
}

/// `score`: 0 when empty, 1 when too short, 2 below 16, then 4 with an ASCII digit and
/// another symbol or at 20 and over, else 3. Lengths count characters.
pub(super) fn strength(pass: &str) -> usize {
    let len = pass.chars().count();
    let digit = pass.chars().any(|c| c.is_ascii_digit());
    let symbol = pass.chars().any(|c| !c.is_ascii_alphanumeric());
    match len {
        0 => 0,
        n if n < MIN_PASSPHRASE_CHARS => 1,
        n if n < 16 => 2,
        n if (digit && symbol) || n >= 20 => 4,
        _ => 3,
    }
}

/// `meter.text`.
pub(super) fn strength_text(pass: &str) -> String {
    let len = pass.chars().count();
    match strength(pass) {
        0 => "No passphrase yet.".to_owned(),
        1 => format!("Too short: {len} of {MIN_PASSPHRASE_CHARS} characters."),
        2 => "Acceptable. Longer is stronger.".to_owned(),
        _ => "Strong.".to_owned(),
    }
}

/// The Encryption card's text, from the parameters the package is sealed with.
pub(super) fn encryption_text() -> String {
    format!(
        "Sensitive package data is encrypted automatically with AES-256-GCM. The key \
         comes from your passphrase through Argon2id ({} MiB memory, {} passes, {} lanes). \
         Encryption cannot be turned off.",
        ARGON2_MEMORY_KIB / 1024,
        ARGON2_PASSES,
        ARGON2_LANES
    )
}

/// `f`: the mockup's size format for an estimate in MB.
/// `parts`: how many files the package is written as, for an estimate in MB.
pub(super) fn parts(structure: Structure, estimate: f64) -> String {
    match structure {
        Structure::Single => "1".to_owned(),
        Structure::Category => CATEGORY_PARTS.to_owned(),
        Structure::Split => {
            let n = (estimate / PART_MB).ceil().max(1.0);
            format!("{n} of up to 4 GB")
        }
    }
}

pub(super) fn format_estimate(mb: f64) -> String {
    if mb >= 1024.0 * 1024.0 {
        format!("{:.1} TB", mb / (1024.0 * 1024.0))
    } else if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{} MB", mb.round())
    }
}

/// What the summary shows, read before the form is borrowed for editing.
struct Summary {
    items: String,
    size: String,
    estimate: String,
    parts: String,
    secrets: bool,
}

fn summary(form: &PackageForm, ws: &WorkspaceState) -> Summary {
    let selected: Vec<_> = ws.items.iter().filter(|i| i.selected).collect();
    let skipped = selected
        .iter()
        .filter(|i| i.method == Some(Method::Skip))
        .count();
    let active: Vec<_> = selected
        .iter()
        .copied()
        .filter(|i| i.method != Some(Method::Skip))
        .collect();
    let active_mb: u64 = active.iter().filter_map(|i| i.size_mb).sum();
    // With sizes missing, what follows from the total is only a lower bound.
    let bound = |text: String| match active.iter().filter(|i| i.size_mb.is_none()).count() {
        0 => text,
        missing if missing == active.len() => "\u{2014}".to_owned(),
        _ => format!("at least {text}"),
    };
    let factor = COMPRESSIONS
        .iter()
        .find(|c| c.0 == form.compression)
        .map_or(1.0, |c| c.2);
    let estimate = active_mb as f64 * factor;
    Summary {
        items: format!("{} ({skipped} skipped)", selected.len()),
        size: total_size(active.iter().copied()),
        estimate: bound(format_estimate(estimate)),
        // Only a split package's number of files follows from its size.
        parts: match form.structure {
            Structure::Split => bound(parts(form.structure, estimate)),
            _ => parts(form.structure, estimate),
        },
        secrets: form.secrets,
    }
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let form = &mut page.package;
    // The real writer makes one uncompressed folder.
    if !ws.simulated {
        form.structure = Structure::Single;
        form.compression = Compression::None;
    }
    let summary = summary(form, ws);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_title(ui, TITLE, &[Run::plain(SUBTITLE)]);
    super::split(
        ui,
        "package",
        CARD_GAP,
        |ui| {
            // What the package is made from changed: an earlier run's package is stale.
            if package_card(ui, form, ws.simulated) {
                intent = Some(Intent::ResetValidation);
            }
            if let Some(asked) = encryption_card(ui, form) {
                intent = Some(asked);
            }
            if let Some(asked) = secrets_card(ui, form, ws.simulated) {
                intent = Some(asked);
            }
        },
        |ui| summary_card(ui, &summary),
    );
    intent
}

/// `.help`: 12/16 `text3`, `err` when it reports a problem.
pub(super) fn help(ui: &mut Ui, s: &str, error: bool) {
    let p = theme::palette(ui);
    let color = if error { p.err } else { p.text3 };
    text::text(ui, typography::T_CAP, color, s);
}

/// A titled card: `.card-h` with `title`, then `.card-b` with `body`.
pub(super) fn titled<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, title));
        surface::card_body(ui, false, body)
    })
    .inner
}

/// Package: the name with its help, then Structure and Compression side by side (`.g2`),
/// or stacked when two 320px columns do not fit.
fn package_card(ui: &mut Ui, form: &mut PackageForm, simulated: bool) -> bool {
    let before = (form.name.clone(), form.structure, form.compression);
    titled(ui, "Package", |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
        let problem = form.name_problem();
        form::field(ui, &[Run::plain("Package name")], |ui| {
            Input::new(&mut form.name, "Package name")
                .placeholder("e.g. dev-workstation-2026-12")
                .error(problem.is_some())
                .show(ui);
            let saved = format!("Saved as {}.mxpkg in the package store.", form.name.trim());
            help(ui, problem.unwrap_or(&saved), problem.is_some());
        });
        let mut structure = STRUCTURES
            .iter()
            .position(|s| s.0 == form.structure)
            .unwrap_or(0);
        let mut compression = COMPRESSIONS
            .iter()
            .position(|c| c.0 == form.compression)
            .unwrap_or(0);
        let mut field = |i: usize, ui: &mut Ui| {
            if i == 0 {
                form::field(ui, &[Run::plain("Structure")], |ui| {
                    let mut labels = STRUCTURES.map(|s| s.1);
                    if !simulated {
                        labels[0] = ONE_FOLDER;
                    }
                    form::select(
                        ui,
                        "pk-struct",
                        "Structure",
                        &mut structure,
                        &labels,
                        None,
                        simulated,
                    );
                    let note = if simulated {
                        STRUCTURES[structure].2
                    } else {
                        NO_SPLITTING
                    };
                    help(ui, note, false);
                });
            } else {
                form::field(ui, &[Run::plain("Compression")], |ui| {
                    let labels = COMPRESSIONS.map(|c| c.1);
                    form::select(
                        ui,
                        "pk-comp",
                        "Compression",
                        &mut compression,
                        &labels,
                        None,
                        simulated,
                    );
                    help(
                        ui,
                        if simulated {
                            "Files that are already compressed are stored as they are."
                        } else {
                            "Compression is not available yet."
                        },
                        false,
                    );
                });
            }
        };
        if ui.available_width() >= 2.0 * G2_MIN + BODY_GAP {
            surface::columns(ui, 2, BODY_GAP, &mut field);
        } else {
            field(0, ui);
            field(1, ui);
        }
        form.structure = STRUCTURES[structure].0;
        form.compression = COMPRESSIONS[compression].0;
    });
    before != (form.name.clone(), form.structure, form.compression)
}

/// Encryption: always on; the passphrase with Show and Generate, its strength meter,
/// and the warning that a lost passphrase cannot be recovered.
fn encryption_card(ui: &mut Ui, form: &mut PackageForm) -> Option<Intent> {
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, LOCK_TILE, |ui| {
            surface::ico(ui, Tone::Ok, Icon::Lock, LOCK_TILE, BUTTON_ICON);
            surface::card_title(ui, "Encryption");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge::badge(ui, Tone::Ok, None, "Always on");
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
            let p = theme::palette(ui);
            text::text(ui, typography::T_SUB, p.text2, &encryption_text());
            form::field(
                ui,
                &[Run::plain("Passphrase (at least 12 characters)")],
                |ui| {
                    let toggle = Button::new(if form.show { HIDE } else { SHOW });
                    let generate = Button::new(GENERATE).icon(Icon::Key, BUTTON_ICON);
                    let buttons = measure_width(ui, "pk-show", |ui| {
                        toggle.show(ui);
                    }) + measure_width(ui, "pk-gen", |ui| {
                        generate.show(ui);
                    });
                    let input = ui.available_width() - buttons - 2.0 * ROW_GAP;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = ROW_GAP;
                        let typed = Input::new(
                            form.passphrase.text_mut(),
                            "Passphrase (at least 12 characters)",
                        )
                        .placeholder("Choose a passphrase you can recover")
                        .password(!form.show)
                        .width(input)
                        .show(ui);
                        if typed.changed() {
                            intent = Some(Intent::ResetValidation);
                        }
                        if toggle.show(ui).clicked() {
                            form.show = !form.show;
                        }
                        if generate.show(ui).clicked() {
                            intent = Some(Intent::GeneratePassphrase);
                        }
                    });
                    let pass = form.passphrase.as_str();
                    let score = strength(pass);
                    let tone = match score {
                        0 | 1 => Tone::Err,
                        2 => Tone::Warn,
                        _ => Tone::Ok,
                    };
                    surface::meter(ui, score, 4, tone);
                    help(ui, &format!("{} {LOST}", strength_text(pass)), false);
                },
            );
        });
    });
    intent
}

/// Secrets: off by default; turning it on asks first (`toggleSecrets`).
fn secrets_card(ui: &mut Ui, form: &mut PackageForm, simulated: bool) -> Option<Intent> {
    titled(ui, "Secrets", |ui| {
        let mut on = form.secrets;
        let note = if simulated {
            SECRETS_NOTE
        } else {
            LOCAL_SECRETS_NOTE
        };
        let title = if simulated {
            SECRETS_TITLE
        } else {
            LOCAL_SECRETS_TITLE
        };
        if form::check_note(ui, &mut on, title, note).changed() {
            if on {
                return Some(Intent::Confirm(Confirmation::IncludeSecrets));
            }
            form.secrets = false;
            return Some(Intent::ResetValidation);
        }
        None
    })
}

/// Package summary: items, sizes, parts, encryption, and whether secrets go in.
fn summary_card(ui: &mut Ui, s: &Summary) {
    titled(ui, "Package summary", |ui| {
        surface::kv(ui, KV_LABEL, |kv| {
            kv.text("Items", &s.items);
            kv.text("Data size", &s.size);
            kv.row("Estimated", |ui| estimate(ui, &s.estimate));
            kv.text("Parts", &s.parts);
            kv.text("Encryption", "AES-256-GCM + Argon2id");
            kv.row("Secrets", |ui| {
                // The inline badge sits on the 20px line's baseline: 1px down, the row 21.
                ui.add_space(BADGE_DROP);
                if s.secrets {
                    badge::badge(ui, Tone::Warn, None, "Included, encrypted");
                } else {
                    badge::badge(ui, Tone::Ok, None, "Excluded");
                }
            });
        });
    });
}

/// `{{estimate}} <span class="t-cap">est.</span>`: the caption after a 13px space, on
/// the value's baseline.
pub(super) fn estimate(ui: &mut Ui, value: &str) {
    let p = theme::palette(ui);
    let v = typography::T_BODY13.galley(ui, value, p.text, None);
    let cap = typography::T_CAP.galley(ui, "est.", p.text3, None);
    let space = typography::T_BODY13
        .galley(ui, "0 0", p.text, None)
        .size()
        .x
        - typography::T_BODY13.galley(ui, "00", p.text, None).size().x;
    let width = v.size().x + space + cap.size().x;
    let (rect, _) = ui.allocate_exact_size(vec2(width, v.size().y), Sense::hover());
    let cap_y = rect.top() + baseline(&v) - baseline(&cap);
    let cap_x = rect.left() + v.size().x + space;
    ui.painter().galley(rect.min, v, p.text);
    ui.painter().galley(pos2(cap_x, cap_y), cap, p.text3);
}

/// The first row's baseline, from the galley's top.
fn baseline(g: &Galley) -> f32 {
    g.rows
        .first()
        .and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::{Workspace, format_size};

    /// The summary of two selected items with these sizes.
    fn summarized(sizes: [Option<u64>; 2], structure: Structure) -> (String, String, String) {
        let mut ws = SimulatedWorkspace::new(1).state().clone();
        ws.items.truncate(2);
        for (item, size) in ws.items.iter_mut().zip(sizes) {
            item.selected = true;
            item.size_mb = size;
        }
        let form = PackageForm {
            structure,
            ..PackageForm::default()
        };
        let s = summary(&form, &ws);
        (s.size, s.estimate, s.parts)
    }

    #[test]
    fn a_missing_size_makes_the_totals_a_lower_bound_or_unknown() {
        let known = summarized([Some(8192), Some(8192)], Structure::Split);
        assert!(!format!("{known:?}").contains("at least"), "{known:?}");
        let (size, estimate, parts) = summarized([Some(8192), None], Structure::Split);
        assert_eq!(size, "at least 8.0 GB");
        assert!(estimate.starts_with("at least "), "{estimate}");
        assert!(parts.starts_with("at least "), "{parts}");
        let dash = "\u{2014}".to_owned();
        assert_eq!(
            summarized([None, None], Structure::Split),
            (dash.clone(), dash.clone(), dash)
        );
        // One file is one file, whatever the size.
        assert_eq!(summarized([None, None], Structure::Single).2, "1");
    }

    #[test]
    fn nothing_selected_is_zero_not_unknown() {
        assert_eq!(total_size([].into_iter()), format_size(0));
    }
}
