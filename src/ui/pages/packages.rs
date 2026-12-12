//! Package Manager (`Packages.dc.html`): the encrypted packages on this PC, a drive or
//! a network share, in four tabs — Library (search, filter, sort, validate, export,
//! delete), Import (files found on connected storage), Export (pick a package, a
//! destination and a SHA-256 re-check), and Storage (the store's space and the backups
//! kept for restore). A drawer shows one package's details.

use eframe::egui::{Align, Id, Layout, Sense, Ui, Vec2, vec2};

use crate::application::services::workspace::{
    BackupSummary, ImportablePackage, PackageSummary, Storage, Validation, WorkspaceState,
    format_size,
};
use crate::ui::components::Lead;
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form::{self, Input, Tab};
use crate::ui::components::table::{Col, Table, td, td_badge, td_num, th, th_sort};
use crate::ui::components::{overlay, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::colors;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Package Manager";
const SUBTITLE: &str = "Encrypted migration packages on this PC, a drive or a network \
     share. Validate a package before using it on another destination.";
/// The tabs, in the mockup's order (`ui.pkgTab`).
const TABS: [&str; 4] = ["Library", "Import", "Export", "Storage"];
/// The library filters (`filters`): all, valid, unverified, failed.
const FILTERS: [&str; 4] = ["All", "Valid", "Unverified", "Failed"];
/// The search box: 260px wide (`style="width:260px"`).
const SEARCH_WIDTH: f32 = 260.0;
/// The chips sit 8 apart (`gap:8px` in the toolbar row).
const CHIP_GAP: f32 = 8.0;
/// A found or backup row's icon tile: the mockup's `.ico` at 28px with a 15px glyph.
const ROW_ICO: f32 = 28.0;
const ROW_ICON: f32 = 15.0;
/// The import rows' buttons, 12 from the text (`gap:12px`).
const ROW_GAP: f32 = 12.0;
/// The export form's fields sit 14 apart (`gap:14px`); the card is 560 wide.
const EXPORT_GAP: f32 = 14.0;
const EXPORT_MAX: f32 = 560.0;
/// The header buttons' icon: 14px.
const BUTTON_ICON: f32 = 14.0;
/// The table's export / delete icon buttons: 15px glyphs.
const ACTION_ICON: f32 = 15.0;
/// The drawer's header row and its 16px tile glyph (`drawer-h` `.ico`).
const DRAWER_HEAD: f32 = 36.0;
const DRAWER_ICO: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
/// The drawer's `.kv` label column (160 by default).
const KV_LABEL: f32 = 160.0;
/// The storage legend's `.dot` and its row.
const DOT: f32 = 8.0;
const LEGEND_ROW: f32 = 16.0;
/// A found or backup row's name: 13px, 600 (`b style="font-size:13px"`).
const ROW_NAME: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
/// `.t-mono` at the `.kv`'s 13px size.
const BODY_MONO: TextSpec = TextSpec {
    face: Face::Mono,
    ..typography::T_BODY13
};
/// The import tab's simulated file-picker card (`dz`).
const DROP_TITLE: &str = "Import a .mxpkg file";
const DROP_NOTE: &str = "File picking is simulated here. Packages found on connected \
     drives are listed below.";
/// The callout under the import tab (`callout info`).
const IMPORT_NOTE: &str = "Imported packages start as Unverified. Their hash and \
     encryption header are checked when you validate them, and again on every new \
     destination.";
/// Where Export offers to copy to (`ex-to`).
const EXPORT_TO: [&str; 3] = ["SAMSUNG-T7 (E:)", "NAS-DS920 share", "Choose a folder…"];
/// The caption beside Export package (`t-cap`).
const EXPORT_NOTE: &str = "The package stays encrypted. The passphrase is never \
     exported.";
/// The drawer's callouts, by validation (`dr.note`).
const VALID_NOTE: &str = "Integrity and encryption header verified. Re-checked \
     automatically for each new destination.";
const UNVERIFIED_NOTE: &str = "This package has never been validated. Validate before \
     restoring it.";
const FAILED_NOTE: &str = "The hash check failed at chunk 7. The package is blocked from \
     restore. Re-export it from the source.";
/// The storage card's title (`card-h`).
const STORE_PATH: &str = "Package store · E:\\MigrateX";

/// What Review says (the mockup's `toast('Review lists the files first…')`).
const REVIEW_NOTE: &str = "Review lists the files first. Nothing is deleted automatically.";

/// The page's view state: the active tab (`ui.pkgTab`), the search, the filter chip,
/// the sort (`key`, `dir`), the open drawer (`open`), and the export picks (`expkg`,
/// `exto`, `exver`). The mockup remounts the component on every visit, so it starts
/// over; `pages::show` resets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackagesView {
    pub tab: usize,
    pub query: String,
    /// 0 all, 1 valid, 2 unverified, 3 failed (`f`).
    pub filter: usize,
    /// `key`: 0 created (the default order), 1 name, 2 size; `dir` 1 or -1.
    pub key: usize,
    pub dir: i32,
    /// The package whose drawer is open (`open`), by id.
    pub open: Option<String>,
    /// The export tab's package index (`expkg`), destination (`exto`), and the SHA-256
    /// checkbox (`exver`), which starts on.
    pub export_pkg: usize,
    pub export_to: usize,
    pub verify: bool,
}

impl Default for PackagesView {
    fn default() -> Self {
        Self {
            tab: 0,
            query: String::new(),
            filter: 0,
            key: 0,
            dir: -1,
            open: None,
            export_pkg: 0,
            export_to: 0,
            // `exver` starts checked (`state.exver: true`).
            verify: true,
        }
    }
}

/// A row's validation as the mockup's `VM` shows it: label, tone, icon.
fn vm(validation: Validation) -> (&'static str, Tone, Icon) {
    match validation {
        Validation::Valid => ("Valid", Tone::Ok, Icon::Shieldcheck),
        Validation::Unverified => ("Unverified", Tone::Warn, Icon::Alert),
        Validation::Failed => ("Failed check", Tone::Err, Icon::Xc),
    }
}

/// The drawer's callout for `validation` (`dr.callout`, `dr.cicon`, `dr.note`).
fn callout_of(validation: Validation) -> (Tone, Icon, &'static str) {
    match validation {
        Validation::Valid => (Tone::Ok, Icon::Checkc, VALID_NOTE),
        Validation::Unverified => (Tone::Warn, Icon::Alert, UNVERIFIED_NOTE),
        Validation::Failed => (Tone::Err, Icon::Alert, FAILED_NOTE),
    }
}

/// `{n} items` or `1 item`, as the captions word it.
fn items_caption(p: &PackageSummary) -> String {
    format!("{} item{}", p.items, if p.items == 1 { "" } else { "s" })
}

/// Whether `p` matches the view's search text and filter chip (`list`).
fn matches(view: &PackagesView, p: &PackageSummary) -> bool {
    let ok_filter = match view.filter {
        1 => p.validation == Validation::Valid,
        2 => p.validation == Validation::Unverified,
        3 => p.validation == Validation::Failed,
        _ => true,
    };
    let q = view.query.trim().to_lowercase();
    ok_filter && (q.is_empty() || p.name.to_lowercase().contains(&q))
}

/// The library rows, filtered and sorted as the mockup's `list` is: by name or size
/// with the view's direction, the fixture's created order otherwise.
fn rows<'a>(ws: &'a WorkspaceState, view: &PackagesView) -> Vec<&'a PackageSummary> {
    let mut list: Vec<&'a PackageSummary> =
        ws.packages.iter().filter(|p| matches(view, p)).collect();
    match (view.key, view.dir) {
        (1, 1) => list.sort_by(|a, b| a.name.cmp(&b.name)),
        (1, _) => list.sort_by(|a, b| b.name.cmp(&a.name)),
        (2, -1) => list.sort_by_key(|p| std::cmp::Reverse(p.size_mb)),
        (2, _) => list.sort_by_key(|p| p.size_mb),
        _ => {}
    }
    list
}

pub fn show(ui: &mut Ui, view: &mut PackagesView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        if Button::new("Import")
            .icon(Icon::Download, BUTTON_ICON)
            .show(ui)
            .clicked()
        {
            view.tab = 1;
        }
        let new = Button::new("New package")
            .icon(Icon::Plus, BUTTON_ICON)
            .primary();
        if new.show(ui).clicked() {
            intent = Some(Intent::NewMigration);
        }
    });
    let tabs: Vec<Tab> = TABS.iter().map(|label| Tab::new(label)).collect();
    form::tabs(ui, &mut view.tab, &tabs);
    match view.tab {
        0 => library(ui, view, ws, &mut intent),
        1 => import_tab(ui, ws, &mut intent),
        2 => export_tab(ui, view, ws, &mut intent),
        _ => storage_tab(ui, ws).map_or((), |next| intent = Some(next)),
    }
    if let Some(next) = drawer(ui, view, ws) {
        intent = Some(next);
    }
    intent
}

/// The Library tab: the search, the filter chips, and the packages table.
fn library(ui: &mut Ui, view: &mut PackagesView, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, CHIP_GAP);
        Input::new(&mut view.query)
            .placeholder("Search packages")
            .width(SEARCH_WIDTH)
            .show(ui);
        surface::wrap_row(ui, CHIP_GAP, FILTERS.len(), |i, ui| {
            let n = if i == 0 {
                ws.packages.len()
            } else {
                ws.packages
                    .iter()
                    .filter(|p| {
                        matches(
                            &PackagesView {
                                filter: i,
                                ..PackagesView::default()
                            },
                            p,
                        )
                    })
                    .count()
            };
            if badge::chip_count(ui, FILTERS[i], &n.to_string(), view.filter == i).clicked() {
                view.filter = i;
            }
        });
    });
    let list = rows(ws, view);
    let mut opened: Option<String> = None;
    // The header and body closures both run inside `.show`, so neither may hold `view`
    // mutably: the sort state is copied for the header, a click is recorded, and the
    // sort and the open drawer are applied once the table is drawn.
    let (sort_key, sort_dir) = (view.key, view.dir);
    let mut sorted: Option<usize> = None;
    let mut to_export: Option<usize> = None;
    surface::card(ui, |ui| {
        surface::card_body(ui, true, |ui| {
            if list.is_empty() {
                surface::empty(
                    ui,
                    Icon::Package,
                    Tone::Neutral,
                    "No packages",
                    "Create a package with New Migration or import one from a drive.",
                    |_| {},
                );
                return;
            }
            // Columns: Package, Source, Size, Created, Encryption, Validation, actions.
            Table::new(
                &[
                    Col::AUTO,
                    Col::AUTO,
                    Col::NUM,
                    Col::AUTO,
                    Col::AUTO,
                    Col::AUTO,
                    Col::AUTO,
                ],
                list.len(),
            )
            .show(
                ui,
                |ui, c| match c {
                    0 => {
                        let arrow = if sort_key == 1 {
                            Some(if sort_dir == 1 {
                                Icon::ArrowU
                            } else {
                                Icon::ArrowD
                            })
                        } else {
                            Some(Icon::Minus)
                        };
                        if th_sort(ui, "Package", arrow).clicked() {
                            sorted = Some(1);
                        }
                    }
                    2 => {
                        let arrow = if sort_key == 2 {
                            Some(if sort_dir == 1 {
                                Icon::ArrowU
                            } else {
                                Icon::ArrowD
                            })
                        } else {
                            Some(Icon::Minus)
                        };
                        if th_sort(ui, "Size", arrow).clicked() {
                            sorted = Some(2);
                        }
                    }
                    _ => {
                        th(
                            ui,
                            ["", "Source", "", "Created", "Encryption", "Validation", ""][c],
                        );
                    }
                },
                |ui, r, c| {
                    let pkg = list[r];
                    match c {
                        0 => {
                            if button::link(ui, &pkg.name, 13.0, p.text, false).clicked() {
                                opened = Some(pkg.id.clone());
                            }
                            text::text(ui, typography::T_CAP, p.text3, &items_caption(pkg));
                        }
                        1 => {
                            td(ui, p.text2, &pkg.source);
                        }
                        2 => {
                            td_num(ui, &format_size(pkg.size_mb));
                        }
                        3 => {
                            td(ui, p.text2, &pkg.created);
                        }
                        4 => {
                            td_badge(ui, Tone::Ok, Some(Icon::Lock), "AES-256-GCM");
                        }
                        5 => {
                            let (label, tone, icon) = vm(pkg.validation);
                            td_badge(ui, tone, Some(icon), label);
                        }
                        _ => {
                            // `right_to_left` draws the last child leftmost: the mockup
                            // reads Validate, Export, Delete left to right.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                if button::icon_button(ui, Icon::Trash, ACTION_ICON).clicked() {
                                    *intent = Some(Intent::Confirm(Confirmation::DeletePackage(
                                        pkg.id.clone(),
                                    )));
                                }
                                let export = button::icon_button(ui, Icon::Upload, ACTION_ICON);
                                export.widget_info(|| {
                                    eframe::egui::WidgetInfo::labeled(
                                        eframe::egui::Role::Button,
                                        true,
                                        format!("Export {}", pkg.name),
                                    )
                                });
                                if export.clicked() {
                                    view.export_pkg = ws
                                        .packages
                                        .iter()
                                        .position(|q| q.id == pkg.id)
                                        .unwrap_or(0);
                                    to_export = Some(r);
                                }
                                if Button::new("Validate").small().show(ui).clicked() {
                                    *intent = Some(Intent::ValidatePackage(pkg.id.clone()));
                                }
                            });
                        }
                    }
                },
            );
        });
    });
    if let Some(key) = sorted {
        toggle_sort(view, key);
    }
    if let Some(at) = to_export {
        view.export_pkg = at;
        view.tab = 2;
    }
    if let Some(id) = opened {
        view.open = Some(id);
    }
}

/// Clicking a sorted header flips its direction; clicking an idle one sorts by it,
/// ascending first (`sortName`, `sortSize`).
fn toggle_sort(view: &mut PackagesView, key: usize) {
    if view.key == key {
        view.dir = -view.dir;
    } else {
        view.key = key;
        view.dir = 1;
    }
}

/// The Import tab: the simulated drop zone, the files found on connected storage, and
/// the Unverified note.
fn import_tab(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            surface::empty(
                ui,
                Icon::Download,
                Tone::Neutral,
                DROP_TITLE,
                DROP_NOTE,
                |_| {},
            );
        });
    });
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Found on connected storage");
        });
        surface::card_body(ui, true, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for (n, f) in ws.importable.iter().enumerate() {
                if n > 0 {
                    surface::hr(ui);
                }
                found_row(ui, f, intent);
            }
        });
    });
    surface::callout(ui, Tone::Info, Icon::Info, |ui| {
        surface::callout_text(ui, &[Run::plain(IMPORT_NOTE)]);
    });
}

/// One found file's row: an icon tile, name and `where · size`, then Import.
fn found_row(ui: &mut Ui, f: &ImportablePackage, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    surface::row(ui, ROW_ICO, ROW_GAP, |ui| {
        surface::ico(ui, Tone::Neutral, Icon::Package, ROW_ICO, ROW_ICON);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            text::text(ui, ROW_NAME, p.text, &f.name);
            let caption = format!("{} · {}", f.location, format_size(f.size_mb));
            text::text(ui, typography::T_CAP, p.text3, &caption);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Button::new(if f.imported { "Imported" } else { "Import" })
                .small()
                .enabled(!f.imported)
                .show(ui)
                .clicked()
            {
                *intent = Some(Intent::ImportPackage(f.id.clone()));
            }
        });
    });
}

/// The Export tab: the package select, the destination select, the SHA-256 checkbox,
/// and the run button with its caption.
fn export_tab(
    ui: &mut Ui,
    view: &mut PackagesView,
    ws: &WorkspaceState,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            ui.set_max_width(EXPORT_MAX);
            ui.spacing_mut().item_spacing = vec2(0.0, EXPORT_GAP);
            let labels: Vec<String> = ws
                .packages
                .iter()
                .map(|p| format!("{} ({})", p.name, format_size(p.size_mb)))
                .collect();
            let options: Vec<&str> = labels.iter().map(String::as_str).collect();
            let none = options.is_empty();
            form::field(ui, &[Run::plain("Package")], |ui| {
                let mut picked = view.export_pkg.min(options.len().saturating_sub(1));
                if form::select(ui, "ex-pkg", &mut picked, &options, None, !none).changed() {
                    view.export_pkg = picked;
                }
            });
            form::field(ui, &[Run::plain("Export to")], |ui| {
                let mut to = view.export_to;
                if form::select(ui, "ex-to", &mut to, &EXPORT_TO, None, true).changed() {
                    view.export_to = to;
                }
            });
            form::check(
                ui,
                &mut view.verify,
                &[Run::plain("Verify the exported copy with SHA-256")],
                true,
            );
            surface::row(ui, 32.0, SPACE_2, |ui| {
                if Button::new("Export package")
                    .icon(Icon::Upload, BUTTON_ICON)
                    .primary()
                    .enabled(!none)
                    .show(ui)
                    .clicked()
                    && let Some(pkg) = ws.packages.get(view.export_pkg)
                {
                    *intent = Some(Intent::ExportPackage {
                        id: pkg.id.clone(),
                        to: EXPORT_TO[view.export_to].to_owned(),
                        verify: view.verify,
                    });
                }
                text::text(ui, typography::T_CAP, p.text3, EXPORT_NOTE);
            });
        });
    });
}

/// The Storage tab: the store's segmented capacity and the backups kept for restore.
fn storage_tab(ui: &mut Ui, ws: &WorkspaceState) -> Option<Intent> {
    let p = theme::palette(ui);
    let storage = ws.storage();
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, STORE_PATH);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cap = format!("Capacity {}", format_size(storage.capacity_mb));
                text::text(ui, typography::T_CAP, p.text3, &cap);
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, LEGEND_ROW);
            let segments = [
                (segment(&storage, storage.packages_mb), colors::INFO),
                (segment(&storage, storage.backups_mb), colors::SUCCESS),
                (segment(&storage, storage.other_mb), colors::WARNING),
                (
                    segment(&storage, storage.free_mb),
                    theme::palette(ui).border2,
                ),
            ];
            surface::stack(ui, &segments);
            surface::wrap_row(ui, LEGEND_ROW, segments.len(), |i, ui| {
                let (color, label, size) = match i {
                    0 => (colors::INFO, "Packages", storage.packages_mb),
                    1 => (colors::SUCCESS, "Backups", storage.backups_mb),
                    2 => (colors::WARNING, "Other files", storage.other_mb),
                    _ => (p.border2, "Available", storage.free_mb),
                };
                surface::row(ui, LEGEND_ROW, 4.0, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::hover());
                    ui.painter().circle_filled(rect.center(), DOT / 2.0, color);
                    let caption = format!("{} {}", label, format_size(size));
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                });
            });
        });
    });
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Backups kept for restore");
        });
        surface::card_body(ui, true, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for (n, b) in ws.backups.iter().enumerate() {
                if n > 0 {
                    surface::hr(ui);
                }
                if let Some(next) = backup_row(ui, b) {
                    intent = Some(next);
                }
            }
        });
    });
    intent
}

/// A segment's percent of the store's capacity (`pc`).
fn segment(storage: &Storage, mb: u64) -> f32 {
    mb as f32 / storage.capacity_mb.max(1) as f32 * 100.0
}

/// One backup's row: an icon tile, name and caption, its badge, and Review.
fn backup_row(ui: &mut Ui, b: &BackupSummary) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    surface::row(ui, ROW_ICO, ROW_GAP, |ui| {
        surface::ico(ui, Tone::Neutral, Icon::Archive, ROW_ICO, ROW_ICON);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            text::text(ui, ROW_NAME, p.text, &b.name);
            text::text(ui, typography::T_CAP, p.text3, &b.text);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Review only lists the files first; nothing is deleted automatically
            // (the mockup's info toast).
            if Button::new("Review").small().show(ui).clicked() {
                intent = Some(Intent::Inform(REVIEW_NOTE));
            }
            let tone = match b.label {
                "Kept" => Tone::Ok,
                _ => Tone::Warn,
            };
            badge::badge(ui, tone, None, b.label);
        });
    });
    intent
}

/// The details drawer of `view.open` (`dr`): its badge, callout, facts, and Validate.
fn drawer(ui: &mut Ui, view: &mut PackagesView, ws: &WorkspaceState) -> Option<Intent> {
    let id = view.open.clone()?;
    let Some(pkg) = ws.packages.iter().find(|p| p.id == id) else {
        view.open = None;
        return None;
    };
    let p = theme::palette(ui);
    let (label, tone, icon) = vm(pkg.validation);
    let (ctone, cicon, note) = callout_of(pkg.validation);
    let mut close = false;
    let mut validate = false;
    let response = overlay::drawer(ui.ctx(), Id::unique("package-details"), |ui| {
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            surface::ico(ui, Tone::Neutral, Icon::Package, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - DRAWER_ICON;
            ui.allocate_ui_with_layout(
                vec2(width, DRAWER_HEAD),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::rich(ui, typography::T_BODY, p.text, &[Run::bold(&pkg.name)]);
                    let caption = format!("{} · {}", format_size(pkg.size_mb), items_caption(pkg));
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                },
            );
            if button::icon_button(ui, Icon::X, DRAWER_ICON).clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            badge::badge(ui, tone, Some(Lead::Icon(icon, 12.0)), label);
            surface::callout(ui, ctone, cicon, |ui| {
                surface::callout_text(ui, &[Run::plain(note)]);
            });
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Source", &pkg.source);
                kv.text("Created", &pkg.created);
                kv.row("Location", |ui| {
                    text::text(ui, BODY_MONO, p.text, &pkg.location);
                });
                kv.text("Encryption", "AES-256-GCM, Argon2id");
                kv.text("Compatibility", &pkg.compatibility);
                kv.row("Package hash", |ui| {
                    text::text(ui, BODY_MONO, p.text, &pkg.hash);
                });
            });
        });
        overlay::drawer_footer(ui, |ui| {
            if Button::new("Validate").show(ui).clicked() {
                validate = true;
            }
            if Button::new("Close").primary().show(ui).clicked() {
                close = true;
            }
        });
    });
    if close || response.should_close() {
        view.open = None;
    }
    if validate {
        view.open = None;
        return Some(Intent::ValidatePackage(pkg.id.clone()));
    }
    None
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2, vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (`Packages.dc.html`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut PackagesView,
        ws: &WorkspaceState,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 3000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(PAGE);
            intent = show(&mut col, view, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn texts_of(view: &mut PackagesView, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut PackagesView, ws: &WorkspaceState) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    /// Clicks `at` on a settled page, and returns what the click asked for.
    fn click(
        view: &mut PackagesView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        run(&ctx, view, ws, vec![]);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ] {
            let (_, intent) = run(&ctx, view, ws, events);
            if intent.is_some() {
                return intent;
            }
        }
        None
    }

    /// The 28px small buttons wider than a tile, of the page body, top to bottom then
    /// left to right.
    fn body_buttons(view: &mut PackagesView, ws: &WorkspaceState) -> Vec<Rect> {
        let mut rs: Vec<Rect> = rects(&shapes(view, ws))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 28.0).abs() <= 0.5 && r.width() > 40.0)
            .collect();
        rs.sort_by(|a, b| {
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        rs.dedup();
        rs
    }

    // ---- filtering and sorting ---------------------------------------------

    /// `list`: the filter chips and the search narrow the rows; sorting by name and
    /// size follows the mockup's comparator.
    #[test]
    fn the_library_filters_and_sorts() {
        let ws = ws();
        let state = ws.state();
        let mut view = PackagesView::default();
        assert_eq!(rows(state, &view).len(), 5);
        view.filter = 1;
        assert_eq!(rows(state, &view).len(), 3, "three Valid");
        view.filter = 2;
        assert_eq!(rows(state, &view).len(), 1, "one Unverified");
        view.filter = 3;
        assert_eq!(rows(state, &view).len(), 1, "one Failed");
        view.filter = 0;
        view.query = "laptop".into();
        assert_eq!(rows(state, &view).len(), 1);
        assert_eq!(rows(state, &view)[0].name, "laptop-baseline-2026-10");
        view.query = "  LAPTOP ".into();
        assert_eq!(
            rows(state, &view).len(),
            1,
            "the search is case-insensitive"
        );
        view.query = "nope".into();
        assert!(rows(state, &view).is_empty());
        view.query.clear();
        view.key = 2;
        view.dir = -1;
        let by_size = rows(state, &view);
        assert_eq!(by_size[0].name, "dev-workstation-2026-11", "biggest first");
        view.key = 1;
        view.dir = 1;
        let by_name = rows(state, &view);
        assert_eq!(by_name[0].name, "dev-workstation-2026-11", "name ascending");
    }

    // ---- rendering ---------------------------------------------------------

    /// The default page: the header, the four tabs, the search and filter chips, and
    /// the five packages with their facts and actions.
    #[test]
    fn the_library_tab_draws_the_packages() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView::default();
        let t = texts_of(view, state);
        for label in [
            "Package Manager",
            "Encrypted migration packages on this PC, a drive or a network share. \
             Validate a package before using it on another destination.",
            "Import",
            "New package",
            "Library",
            "Export",
            "Storage",
            "Search packages",
            "All",
            "5",
            "Valid",
            "3",
            "Unverified",
            "1",
            "Failed",
            "dev-workstation-2026-11",
            "14 items",
            "WORKSTATION-OLD",
            "40.2 GB",
            "29 Nov 2026 22:14",
            "AES-256-GCM",
            "Valid",
            "Unverified",
            "Failed check",
            "Validate",
            "studio-pc-config",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
    }

    /// The Import tab lists the drive files; the Export tab offers the packages; the
    /// Storage tab shows the store and the backups.
    #[test]
    fn the_other_tabs_draw_their_content() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            tab: 1,
            ..PackagesView::default()
        };
        let t = texts_of(view, state);
        for label in [
            DROP_TITLE,
            DROP_NOTE,
            "Found on connected storage",
            "client-handover-2026-11",
            "SAMSUNG-T7 (E:)\\MigrateX\\incoming · 3.1 GB",
            "ci-runner-baseline",
            "Import",
            IMPORT_NOTE,
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        let view = &mut PackagesView {
            tab: 2,
            ..PackagesView::default()
        };
        let t = texts_of(view, state);
        for label in [
            "Package",
            "Export to",
            // The closed selects show only their picked option (`ex.pkg`, `ex.to`).
            "SAMSUNG-T7 (E:)",
            "Verify the exported copy with SHA-256",
            "Export package",
            EXPORT_NOTE,
            "dev-workstation-2026-11 (40.2 GB)",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        let view = &mut PackagesView {
            tab: 3,
            ..PackagesView::default()
        };
        let t = texts_of(view, state);
        for label in [
            STORE_PATH,
            "Capacity 1.0 TB",
            "Packages 98.0 GB",
            "Backups 76.6 GB",
            "Other files 209.0 GB",
            "Available 640.4 GB",
            "Backups kept for restore",
            "MX-2039 destination backup",
            "WORKSTATION-NEW \u{b7} 14.2 GB \u{b7} expires in 24 days",
            "Kept",
            "Expiring soon",
            "Orphaned",
            "Review",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
    }

    /// An empty library (all packages deleted) draws the mockup's empty state.
    #[test]
    fn an_empty_library_draws_the_empty_state() {
        let mut ws = ws();
        for id in ["p1", "p2", "p3", "p4", "p5"] {
            ws.delete_package(id);
        }
        let state = ws.state();
        let view = &mut PackagesView::default();
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "No packages"));
        assert!(
            t.iter()
                .any(|s| s == "Create a package with New Migration or import one from a drive.")
        );
    }

    /// The details drawer shows the facts and the validation callout; the Failed one
    /// says to re-export.
    #[test]
    fn the_drawer_shows_the_package_details() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            open: Some("p1".into()),
            ..PackagesView::default()
        };
        let t = texts_of(view, state);
        for label in [
            "dev-workstation-2026-11",
            "40.2 GB · 14 items",
            "Valid",
            VALID_NOTE,
            "Source",
            "Created",
            "Location",
            "E:\\MigrateX\\packages",
            "Encryption",
            "AES-256-GCM, Argon2id",
            "Compatibility",
            "Package hash",
            "9f3a\u{2026}c71e",
            "Validate",
            "Close",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        let view = &mut PackagesView {
            open: Some("p4".into()),
            ..PackagesView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Failed check"));
        assert!(t.iter().any(|s| s == FAILED_NOTE));
    }

    /// A package that left the library closes the drawer.
    #[test]
    fn the_drawer_closes_when_the_package_is_gone() {
        let mut ws = ws();
        ws.delete_package("p3");
        let state = ws.state();
        let view = &mut PackagesView {
            open: Some("p3".into()),
            ..PackagesView::default()
        };
        let (out, _) = run(&ctx(), view, state, vec![]);
        let _ = out;
        assert!(view.open.is_none());
    }

    // ---- actions -----------------------------------------------------------

    /// The header's Import moves to the Import tab; New package starts the wizard.
    #[test]
    fn the_header_actions_reach_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView::default();
        // The 32px header buttons, left to right: Import, New package.
        let mut buttons: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() < 40.0)
            .collect();
        buttons.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        buttons.dedup();
        assert_eq!(buttons.len(), 2, "Import and New package");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, None);
        assert_eq!(view.tab, 1, "Import moved to the Import tab");
        let intent = click(view, state, buttons[1].center());
        assert_eq!(intent, Some(Intent::NewMigration));
    }

    /// A row's Validate asks the shell; Delete opens the confirmation; the name opens
    /// the drawer; Export jumps to the Export tab with the row's package picked.
    #[test]
    fn the_library_actions_reach_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView::default();
        // Five rows, each with a 28px Validate (`.btn-s`); the icon buttons are the
        // mockup's 32px `.icon-btn`. The five 28px buttons, top to bottom, are the
        // rows' Validates.
        let buttons = body_buttons(view, state);
        assert_eq!(buttons.len(), 5, "five Validate buttons");
        // Validate on the first row (p1): the toast intent goes to the shell.
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, Some(Intent::ValidatePackage("p1".to_owned())));
        // Delete on the first row: the confirmation, not the deletion itself. The
        // 32px buttons of the first row sit after the header, in row order
        // Export then Delete.
        let mut squares: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() > 120.0 && r.width() <= 40.0)
            .collect();
        squares.sort_by(|a, b| {
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        squares.dedup();
        assert_eq!(squares.len(), 10, "five rows of Export and Delete");
        // Row 1: Export leftmost of the two squares, then Delete.
        let intent = click(view, state, squares[1].center());
        assert_eq!(
            intent,
            Some(Intent::Confirm(Confirmation::DeletePackage(
                "p1".to_owned()
            )))
        );
        // Export jumps to the Export tab with that row's package picked.
        let intent = click(view, state, squares[0].center());
        assert_eq!(intent, None);
        assert_eq!((view.tab, view.export_pkg), (2, 0), "row p1 picked");
        // The drawer's footer Validate asks the shell too.
        let view = &mut PackagesView {
            open: Some("p2".into()),
            ..PackagesView::default()
        };
        let mut wide: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() > 1000.0)
            .collect();
        wide.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        wide.dedup();
        assert_eq!(wide.len(), 2, "the drawer's Validate and Close");
        let intent = click(view, state, wide[0].center());
        assert_eq!(intent, Some(Intent::ValidatePackage("p2".to_owned())));
        assert!(view.open.is_none(), "validating closed the drawer");
    }

    /// Import on a found row asks the shell; an imported row's button is disabled.
    #[test]
    fn the_import_actions_reach_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            tab: 1,
            ..PackagesView::default()
        };
        let buttons = body_buttons(view, state);
        assert_eq!(buttons.len(), 2, "two found files");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, Some(Intent::ImportPackage("x1".to_owned())));
        // After the import the button reads Imported and does nothing.
        let mut imported = SimulatedWorkspace::new(1);
        imported.import_package("x1");
        let state = imported.state();
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Imported"));
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, None, "already imported");
    }

    /// Export package asks the shell with the picked package, destination and verify.
    #[test]
    fn the_export_action_reaches_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            tab: 2,
            export_to: 1,
            ..PackagesView::default()
        };
        // The 32px run button sits below the fields.
        let mut buttons: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5)
            .collect();
        buttons.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        let run = buttons.last().expect("the Export package button").center();
        let intent = click(view, state, run);
        assert_eq!(
            intent,
            Some(Intent::ExportPackage {
                id: "p1".to_owned(),
                to: "NAS-DS920 share".to_owned(),
                verify: true,
            })
        );
    }

    /// Review asks the shell for its info toast; a backup's badge follows its label.
    #[test]
    fn the_storage_actions_reach_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            tab: 3,
            ..PackagesView::default()
        };
        let buttons = body_buttons(view, state);
        assert_eq!(buttons.len(), 3, "three Review buttons");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, Some(Intent::Inform(REVIEW_NOTE)));
    }

    /// The storage card paints the mockup's boxes: a 10px stack and four 8px legend
    /// dots (circles).
    #[test]
    fn the_storage_tab_paints_the_mockup_boxes() {
        let ws = ws();
        let state = ws.state();
        let view = &mut PackagesView {
            tab: 3,
            ..PackagesView::default()
        };
        let s = shapes(view, state);
        let circles = s
            .iter()
            .filter_map(|s| match s {
                Shape::Vec(v) => Some(v.clone()),
                Shape::Circle(_) => None,
                _ => None,
            })
            .flatten()
            .chain(s.iter().cloned())
            .filter_map(|s| match s {
                Shape::Circle(c) => Some(c),
                _ => None,
            })
            .filter(|c| (c.radius - DOT / 2.0).abs() < 0.5)
            .count();
        assert_eq!(circles, 4, "four legend dots");
        let rs = rects(&s);
        let stack = rs
            .iter()
            .find(|r| (r.rect.height() - 10.0).abs() < 0.5 && r.rect.width() > PAGE / 2.0);
        assert!(stack.is_some(), "no storage stack");
    }
}
