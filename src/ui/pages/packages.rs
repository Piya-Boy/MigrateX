//! Package Manager (`Packages.dc.html`): the encrypted packages on this PC, a drive or
//! a network share, in four tabs — Library (search, filter, sort, validate, export,
//! delete), Import (files found on connected storage), Export (pick a package, a
//! destination and a SHA-256 re-check), and Storage (the store's space and the backups
//! kept for restore). A drawer shows one package's details.

use eframe::egui::{
    Align, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Rect, Role, Sense, Stroke, Ui,
    Vec2, WidgetInfo, vec2,
};

use crate::application::services::workspace::{
    BackupSummary, ImportablePackage, PackageSummary, Validation, WorkspaceState, format_size,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form::{self, Input, Tab};
use crate::ui::components::table::{
    Col, T_MONO, Table, row_button, td, td_badge, td_num, th, th_sort,
};
use crate::ui::components::{Lead, dashed_rect};
use crate::ui::components::{overlay, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::colors;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Run, TextSpec};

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
const CHIP_GAP: f32 = 6.0;
const TOOLBAR_GAP: f32 = 8.0;
/// A found or backup row's icon tile: the mockup's `.ico` at 28px with a 15px glyph.
const ROW_ICO: f32 = 32.0;
/// A list row's height (name over caption) and its padding.
const ROW_LINE: f32 = 36.0;
const ROW_PAD: f32 = 10.0;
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
/// `.card-b{padding:16px}`.
const CARD_PADDING: f32 = 16.0;
/// A `.btn-s` sits 5px under the top of the 32px icon buttons it shares a line with.
const BTN_DROP: f32 = 5.0;
const ACTIONS_LINE: f32 = 33.0;
/// `.dz`: radius 10, 24px padding and its 1px line, a 40px tile with a 20px icon.
const DROP_RADIUS: u8 = 10;
const DROP_PAD: i8 = 25;
const DROP_TILE: f32 = 40.0;
const DROP_ICON: f32 = 20.0;
/// The drawer's header row and its 16px tile glyph (`drawer-h` `.ico`).
const DRAWER_HEAD: f32 = 36.0;
const DRAWER_ICO: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
const DRAWER_CLOSE: f32 = 32.0;
/// The drawer's `.kv` label column (160 by default).
const KV_LABEL: f32 = 160.0;
/// The storage legend's `.dot` and its row.
const DOT: f32 = 8.0;
const LEGEND_ROW: f32 = 16.0;
const LEGEND_GAP: f32 = 14.0;
const STORE_GAP: f32 = 12.0;
/// A found or backup row's name: 13px, 600 (`b style="font-size:13px"`).
const ROW_NAME: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
/// The import tab's simulated file-picker card (`dz`).
const DROP_TITLE: &str = "Import a .mxpkg file";
const DROP_NOTE: &str = "File picking is simulated here. Packages found on connected \
     drives are listed below.";
/// A real package is a folder, picked with the system's dialog.
const REAL_DROP_TITLE: &str = "Import a .mxpkg folder";
const REAL_DROP_NOTE: &str = "Click to choose a package folder. It is copied into the store.";
/// The callout under the import tab (`callout info`).
const IMPORT_NOTE: &str = "Imported packages start as Unverified. Their hash and \
     encryption header are checked when you validate them, and again on every new \
     destination.";
const REAL_IMPORT_NOTE: &str = "Imported packages start as Unverified. Validate checks \
     their unencrypted files.";
/// The empty card must not read as a search that found nothing.
const NOT_SEARCHED: &str = "Connected drives are not searched yet. Choose the folder above.";
/// Where Export offers to copy to (`ex-to`).
const EXPORT_TO: [&str; 3] = ["SAMSUNG-T7 (E:)", "NAS-DS920 share", "Choose a folder…"];
/// The caption beside Export package (`t-cap`).
const EXPORT_NOTE: &str = "The package stays encrypted. The passphrase is never \
     exported.";
/// A real package encrypts only its secrets, so "stays encrypted" would be false.
const REAL_EXPORT_NOTE: &str = "The package is copied as it is stored: only its \
     secrets are encrypted. The passphrase is never exported.";
/// The drawer's callouts, by validation (`dr.note`).
const VALID_NOTE: &str = "Integrity and encryption header verified. Re-checked \
     automatically for each new destination.";
const UNVERIFIED_NOTE: &str = "This package has never been validated. Validate before \
     restoring it.";
const FAILED_NOTE: &str = "The hash check failed at chunk 7. The package is blocked from \
     restore. Re-export it from the source.";
const REAL_VALID_NOTE: &str = "Every file matched its hash at the last check. \
     Compatibility with a destination is not checked.";
const REAL_UNVERIFIED_NOTE: &str = "Not fully checked. Validate checks the unencrypted \
     files; encrypted files need the passphrase.";
const REAL_FAILED_NOTE: &str = "This package could not be verified. Package hash says why.";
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
fn callout_of(validation: Validation, simulated: bool) -> (Tone, Icon, &'static str) {
    // The approved notes describe the sample's packages; a real one is only checked
    // as far as `check_stored` goes.
    let pick = |sample, real| if simulated { sample } else { real };
    match validation {
        Validation::Valid => (Tone::Ok, Icon::Checkc, pick(VALID_NOTE, REAL_VALID_NOTE)),
        Validation::Unverified => {
            let note = pick(UNVERIFIED_NOTE, REAL_UNVERIFIED_NOTE);
            (Tone::Warn, Icon::Alert, note)
        }
        Validation::Failed => (Tone::Err, Icon::Alert, pick(FAILED_NOTE, REAL_FAILED_NOTE)),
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
    surface::wrap_row(ui, TOOLBAR_GAP, 2, |part, ui| {
        if part == 0 {
            Input::new(&mut view.query, "Search packages")
                .placeholder("Search packages")
                .width(SEARCH_WIDTH)
                .search()
                .show(ui);
            return;
        }
        ui.spacing_mut().item_spacing.x = CHIP_GAP;
        for (i, label) in FILTERS.iter().enumerate() {
            let n = if i == 0 {
                ws.packages.len()
            } else {
                let only = PackagesView {
                    filter: i,
                    ..PackagesView::default()
                };
                ws.packages.iter().filter(|p| matches(&only, p)).count()
            };
            if badge::chip_tally(ui, label, &n.to_string(), view.filter == i).clicked() {
                view.filter = i;
            }
        }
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
            // Columns: Package, Source, Size, Created, Encryption, Validation, actions.
            Table::new(
                &[
                    Col::AUTO,
                    Col::AUTO,
                    Col::NUM,
                    Col::AUTO,
                    Col::AUTO,
                    Col::AUTO,
                    Col::AUTO.right(),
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
                            if row_button(ui, &pkg.name, 13.0, 600.0).clicked() {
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
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), ACTIONS_LINE),
                                Layout::left_to_right(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                                        ui.add_space(BTN_DROP);
                                        if Button::new("Validate").small().show(ui).clicked() {
                                            *intent = Some(Intent::ValidatePackage(pkg.id.clone()));
                                        }
                                    });
                                    let export = button::named_icon_button(
                                        ui,
                                        Icon::Upload,
                                        ACTION_ICON,
                                        &format!("Export {}", pkg.name),
                                        "Export",
                                    );
                                    if export.clicked() {
                                        to_export = ws.packages.iter().position(|q| q.id == pkg.id);
                                    }
                                    if button::named_icon_button(
                                        ui,
                                        Icon::Trash,
                                        ACTION_ICON,
                                        &format!("Delete {}", pkg.name),
                                        "Delete",
                                    )
                                    .clicked()
                                    {
                                        *intent = Some(Intent::Confirm(
                                            Confirmation::DeletePackage(pkg.id.clone()),
                                        ));
                                    }
                                },
                            );
                        }
                    }
                },
            );
            if list.is_empty() {
                surface::empty(
                    ui,
                    Icon::Package,
                    Tone::Neutral,
                    "No packages",
                    "Create a package with New Migration or import one from a drive.",
                    |_| {},
                );
            }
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
    if drop_zone(ui, ws.simulated) {
        *intent = Some(Intent::ChooseImport);
    }
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Found on connected storage");
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if !ws.simulated {
                let p = theme::palette(ui);
                text::text(ui, typography::T_SUB, p.text2, NOT_SEARCHED);
            }
            for f in &ws.importable {
                list_row(ui, |ui| found_row(ui, f, intent));
            }
        });
    });
    surface::callout(ui, Tone::Info, Icon::Info, |ui| {
        let note = if ws.simulated {
            IMPORT_NOTE
        } else {
            REAL_IMPORT_NOTE
        };
        surface::callout_text(ui, &[Run::plain(note)]);
    });
}

/// The drop zone (`.dz`): a dashed `surface2` box around a centered 40px tile, the
/// title and the note, 8 apart.
fn drop_zone(ui: &mut Ui, simulated: bool) -> bool {
    let p = theme::palette(ui);
    let response = Frame::new()
        .fill(p.surface2)
        .corner_radius(CornerRadius::same(DROP_RADIUS))
        // 24px of padding inside the 1px the dashed line takes.
        .inner_margin(Margin::same(DROP_PAD))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(DROP_TILE), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(DROP_RADIUS), p.surface);
                let icon = Rect::from_center_size(rect.center(), Vec2::splat(DROP_ICON));
                icons::paint(ui.painter(), icon, Icon::Download, p.text);
                let bold = typography::T_BODY.with_weight(typography::BOLD);
                let (title, note) = if simulated {
                    (DROP_TITLE, DROP_NOTE)
                } else {
                    (REAL_DROP_TITLE, REAL_DROP_NOTE)
                };
                text::text(ui, bold, p.text, title);
                text::text(ui, typography::T_SUB, p.text2, note);
            });
        });
    let rect = response.response.rect.shrink(0.5);
    let line = Stroke::new(1.0, p.border2);
    dashed_rect(ui.painter(), rect, f32::from(DROP_RADIUS), line);
    if simulated {
        return false;
    }
    let zone = response.response.interact(Sense::click());
    zone.widget_info(|| WidgetInfo::labeled(Role::Button, true, REAL_DROP_TITLE));
    zone.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A list row in a card: 10px above and below, and a line under it.
fn list_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(ROW_PAD);
    let inner = surface::row(ui, ROW_LINE, ROW_GAP, add);
    ui.add_space(ROW_PAD);
    surface::hr(ui);
    inner
}

/// One found file's row: an icon tile, name and `where · size`, then Import.
fn found_row(ui: &mut Ui, f: &ImportablePackage, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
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
            let width = ui.available_width().min(EXPORT_MAX - 2.0 * CARD_PADDING);
            let column = Layout::top_down(Align::Min);
            ui.allocate_ui_with_layout(vec2(width, 0.0), column, |ui| {
                ui.set_width(width);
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
                    if form::select(ui, "ex-pkg", "Package", &mut picked, &options, None, !none)
                        .changed()
                    {
                        view.export_pkg = picked;
                    }
                });
                // The drive and the share are the sample's.
                let targets: &[&str] = if ws.simulated {
                    &EXPORT_TO
                } else {
                    &EXPORT_TO[2..]
                };
                form::field(ui, &[Run::plain("Export to")], |ui| {
                    let mut to = view.export_to;
                    if form::select(ui, "ex-to", "Export to", &mut to, targets, None, true)
                        .changed()
                    {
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
                            to: targets[view.export_to.min(targets.len() - 1)].to_owned(),
                            verify: view.verify,
                        });
                    }
                    let note = if ws.simulated {
                        EXPORT_NOTE
                    } else {
                        REAL_EXPORT_NOTE
                    };
                    text::text(ui, typography::T_CAP, p.text3, note);
                });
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
            if ws.simulated {
                surface::card_title(ui, STORE_PATH);
            } else {
                let path = ws.settings.store_path.trim();
                let title = if path.is_empty() {
                    "Package store · not chosen".to_owned()
                } else {
                    format!("Package store · {path}")
                };
                surface::card_title(ui, &title);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cap = format!("Capacity {}", storage.room(storage.capacity_mb));
                text::text(ui, typography::T_CAP, p.text3, &cap);
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, STORE_GAP);
            let segments = [
                (storage.percent(storage.packages_mb), colors::INFO),
                (storage.percent(storage.backups_mb), colors::SUCCESS),
                (storage.percent(storage.other_mb), colors::WARNING),
                (storage.percent(storage.free_mb), theme::palette(ui).border2),
            ];
            surface::stack(ui, &segments);
            surface::wrap_row(ui, LEGEND_GAP, segments.len(), |i, ui| {
                let (color, label, size) = match i {
                    0 => (colors::INFO, "Packages", storage.packages_mb),
                    1 => (colors::SUCCESS, "Backups", storage.backups_mb),
                    2 => (colors::WARNING, "Other files", storage.other_mb),
                    _ => (p.border2, "Available", storage.free_mb),
                };
                surface::row(ui, LEGEND_ROW, 4.0, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::hover());
                    ui.painter().circle_filled(rect.center(), DOT / 2.0, color);
                    text::text(ui, typography::T_CAP, p.text3, label);
                    let size = if i == 3 {
                        storage.room(size)
                    } else {
                        format_size(size)
                    };
                    text::text(ui, typography::T_CAP, p.text3, &size);
                });
            });
        });
    });
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Backups kept for restore");
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for b in &ws.backups {
                if let Some(next) = list_row(ui, |ui| backup_row(ui, b)) {
                    intent = Some(next);
                }
            }
        });
    });
    intent
}

/// A segment's percent of the store's capacity (`pc`).
/// One backup's row: an icon tile, name and caption, its badge, and Review.
fn backup_row(ui: &mut Ui, b: &BackupSummary) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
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
    let (ctone, cicon, note) = callout_of(pkg.validation, ws.simulated);
    let mut close = false;
    let mut validate = false;
    let response = overlay::drawer(ui.ctx(), Id::unique("package-details"), |ui| {
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            surface::ico(ui, Tone::Neutral, Icon::Package, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - DRAWER_CLOSE;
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
            let x = button::icon_button(ui, Icon::X, DRAWER_ICON);
            x.widget_info(|| {
                eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, "Close")
            });
            if x.clicked() {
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
                    text::text(ui, T_MONO, p.text, &pkg.location);
                });
                kv.text("Encryption", "AES-256-GCM, Argon2id");
                kv.text("Compatibility", &pkg.compatibility);
                kv.row("Package hash", |ui| {
                    text::text(ui, T_MONO, p.text, &pkg.hash);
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
        run_at(ctx, view, ws, PAGE, events)
    }

    fn run_at(
        ctx: &Context,
        view: &mut PackagesView,
        ws: &WorkspaceState,
        width: f32,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(width);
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
            "Packages",
            "98.0 GB",
            "Backups",
            "76.6 GB",
            "Other files",
            "209.0 GB",
            "Available",
            "640.4 GB",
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

    /// A real package's export says what stays encrypted, and its drawer describes
    /// only what was checked.
    #[test]
    fn real_packages_are_described_as_they_are() {
        let ws = ws();
        let mut state = ws.state().clone();
        state.simulated = false;
        let view = &mut PackagesView {
            tab: 2,
            ..PackagesView::default()
        };
        let texts = texts_of(view, &state);
        assert!(texts.iter().any(|t| t == REAL_EXPORT_NOTE));
        assert!(!texts.iter().any(|t| t == EXPORT_NOTE));
        let failed = state
            .packages
            .iter()
            .find(|p| p.validation == Validation::Failed)
            .expect("a failed one");
        let view = &mut PackagesView {
            open: Some(failed.id.clone()),
            ..PackagesView::default()
        };
        let texts = texts_of(view, &state);
        assert!(texts.iter().any(|t| t == REAL_FAILED_NOTE));
        assert!(!texts.iter().any(|t| t == FAILED_NOTE));
    }

    /// A real workspace's drop zone asks for a folder; the sample's does nothing.
    #[test]
    fn the_real_drop_zone_asks_for_a_folder() {
        let ws = ws();
        let mut state = ws.state().clone();
        state.simulated = false;
        state.importable.clear();
        let view = &mut PackagesView {
            tab: 1,
            ..PackagesView::default()
        };
        let at = |view: &mut PackagesView, state: &WorkspaceState, title: &str| {
            let found = texts(&shapes(view, state));
            let zone = found.into_iter().find(|(t, _)| t == title);
            zone.expect("drawn").1
        };
        let zone = at(view, &state, REAL_DROP_TITLE);
        assert_eq!(
            click(view, &state, zone.center()),
            Some(Intent::ChooseImport)
        );
        assert!(texts_of(view, &state).iter().any(|t| t == NOT_SEARCHED));
        let zone = at(view, ws.state(), DROP_TITLE);
        assert_eq!(click(view, ws.state(), zone.center()), None);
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

    // ---- edge boxes --------------------------------------------------------

    fn painted(view: &mut PackagesView, ws: &WorkspaceState) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn assert_boxes(what: &str, shapes: &[Shape], boxes: &[[f32; 4]]) {
        let painted = rects(shapes);
        for &want in boxes {
            let found = painted.iter().any(|r| {
                let r = r.rect;
                [r.min.x, r.min.y, r.width(), r.height()]
                    .iter()
                    .zip(want)
                    .all(|(a, e)| (a - e).abs() <= 0.1)
            });
            assert!(found, "{what}: no rect {want:?}");
        }
    }

    /// Edge at the narrow page (`board_probe.py Packages.dc.html 696`): the table
    /// scrolls inside its card, which stays as wide as the page.
    #[test]
    fn narrow_library_matches_edge() {
        let ws = ws();
        let (ctx, view) = (ctx(), &mut PackagesView::default());
        run_at(&ctx, view, ws.state(), 672.0, vec![]);
        let (out, _) = run_at(&ctx, view, ws.state(), 672.0, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let boxes: Vec<Rect> = rects(&s).into_iter().map(|r| r.rect).collect();
        for [x, y, w, h] in [
            [0.0, 88.0, 86.66, 32.0],
            [94.66, 88.0, 130.89, 32.0],
            [0.0, 196.0, 260.0, 32.0],
            [268.0, 199.0, 49.63, 26.0],
            [496.13, 199.0, 68.39, 26.0],
            [0.0, 248.0, 672.0, 492.0],
        ] {
            let want = Rect::from_min_size(pos2(x, y), vec2(w, h));
            assert!(
                boxes
                    .iter()
                    .any(|b| (b.min - want.min).abs().max_elem() <= 0.1
                        && (b.max - want.max).abs().max_elem() <= 0.1),
                "no rect {want:?}"
            );
        }
    }

    /// Edge (`board_probe.py Packages.dc.html 1176`, one `ui.pkgTab` per tab): boxes to
    /// 0.1.
    #[test]
    fn package_tabs_match_edge() {
        let ws = ws();
        let cases: [(usize, &[[f32; 4]]); 4] = [
            (
                0,
                &[
                    // The toolbar on one line: the search, then the four chips.
                    [0.0, 130.0, 260.0, 32.0],
                    [268.0, 133.0, 49.63, 26.0],
                    [496.13, 133.0, 68.39, 26.0],
                    // The table card, a row's badges and its three actions.
                    [0.0, 182.0, 1152.0, 324.0],
                    [667.5, 238.5, 117.16, 20.0],
                    [830.47, 238.5, 60.16, 20.0],
                    [1003.19, 237.5, 71.81, 28.0],
                    [1075.0, 232.5, 32.0, 32.0],
                    [1107.0, 232.5, 32.0, 32.0],
                ],
            ),
            (
                1,
                &[
                    [0.0, 130.0, 1152.0, 144.0],
                    [556.0, 155.0, 40.0, 40.0],
                    [0.0, 294.0, 1152.0, 182.0],
                    [17.0, 357.0, 32.0, 32.0],
                    [1072.34, 359.0, 62.66, 28.0],
                    [1072.34, 416.0, 62.66, 28.0],
                    [0.0, 496.0, 1152.0, 44.0],
                ],
            ),
            (
                2,
                &[
                    [0.0, 130.0, 1152.0, 242.0],
                    [17.0, 173.0, 528.0, 32.0],
                    [17.0, 245.0, 528.0, 32.0],
                    [17.0, 292.0, 16.0, 16.0],
                    [17.0, 323.0, 143.5, 32.0],
                ],
            ),
            (
                3,
                &[
                    [0.0, 130.0, 1152.0, 106.0],
                    [17.0, 181.0, 1118.0, 10.0],
                    [0.0, 256.0, 1152.0, 239.0],
                    [17.0, 319.0, 32.0, 32.0],
                    [1014.08, 325.0, 42.33, 20.0],
                    [1068.41, 321.0, 66.59, 28.0],
                    [1068.41, 435.0, 66.59, 28.0],
                ],
            ),
        ];
        for (tab, boxes) in cases {
            let view = &mut PackagesView {
                tab,
                ..PackagesView::default()
            };
            let shapes = painted(view, ws.state());
            assert_boxes(TABS[tab], &shapes, boxes);
            if tab == 0 {
                // Rects miss the text: the Source column's left edge and the
                // right-aligned Size column's right one.
                let find = |label: &str| crate::ui::pages::test_support::text(&shapes, label);
                let source = find("WORKSTATION-OLD").min.x;
                assert!((source - 243.89).abs() <= 0.1, "{source}");
                let size = find("40.2 GB").max.x;
                assert!((size - 480.70).abs() <= 0.1, "{size}");
            }
        }
    }

    /// Edge with a drawer open (`--replace "open: ''" "open: 'p1'"`): 460 wide against
    /// the window's right edge, nothing past it, and the location in 12px mono.
    #[test]
    fn package_drawer_matches_edge() {
        let ws = ws();
        let view = &mut PackagesView {
            open: Some(ws.state().packages[0].id.clone()),
            ..PackagesView::default()
        };
        let s = painted(view, ws.state());
        // The test window is 312 wider than the page.
        let left = PAGE + 312.0 - 460.0;
        assert_boxes(
            "drawer",
            &s,
            &[
                [left + 17.0, 81.0, 60.16, 20.0],
                [left + 17.0, 117.0, 427.0, 62.0],
                // The footer, 44px up from the window's foot.
                [left + 298.88, 2956.0, 75.81, 32.0],
                [left + 382.69, 2956.0, 61.31, 32.0],
            ],
        );
        let find = |label: &str| crate::ui::pages::test_support::text(&s, label);
        let location = find("E:\\MigrateX\\packages").width();
        assert!((location - 144.0).abs() <= 0.1, "{location}");
    }

    /// Edge with a search nothing matches (`--replace "q: ''" "q: 'zzz'"`): the header
    /// stays and the empty state sits under it, the card 214 high.
    #[test]
    fn empty_library_matches_edge() {
        let ws = ws();
        let view = &mut PackagesView {
            query: "zzz".into(),
            ..PackagesView::default()
        };
        let s = painted(view, ws.state());
        assert_boxes("empty", &s, &[[0.0, 182.0, 1152.0, 214.0]]);
        crate::ui::pages::test_support::text(&s, "Encryption");
    }

    /// A row's Export picks that row's package, however the table is filtered and
    /// sorted, and opens the Export tab.
    #[test]
    fn a_rows_export_picks_that_package() {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let ws = ws();
        let state = ws.state();
        // Only the failed package is listed, so its row is the first.
        let view = &mut PackagesView {
            filter: 3,
            ..PackagesView::default()
        };
        let failed = state
            .packages
            .iter()
            .position(|p| p.validation == Validation::Failed)
            .expect("fixture has a failed package");
        assert_ne!(failed, 0, "the row number must differ from the position");
        let at = pos2(1091.0, 248.5);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let ctx = ctx();
        run(&ctx, view, state, vec![]);
        run(&ctx, view, state, vec![]);
        for event in [Event::PointerMoved(at), button(true), button(false)] {
            run(&ctx, view, state, vec![event]);
        }
        assert_eq!((view.tab, view.export_pkg), (2, failed));
    }
}
