//! Migration Methods (`Methods.dc.html` in the wizard): how each selected item is
//! migrated. Every row offers only the methods that work for its item, and nothing is
//! chosen until the user picks it or applies the recommendations.

use eframe::egui::{Align, Layout, Ui, Vec2, vec2};

use crate::application::services::workspace::{
    CatalogItem, Method, WorkspaceState, format_size, unset_methods,
};
use crate::ui::components::badge::Tone;
use crate::ui::components::button::Button;
use crate::ui::components::form;
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::PAGE_GAP;
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Migration Methods";
const SUBTITLE: &str = "Pick how each item is migrated. Copying files is only safe for some items, so every row offers only the methods that work for it.";
pub(super) const APPLY: &str = "Apply recommended to unset rows";
const WHY_TITLE: &str = "Why not just copy everything?";
const WHY: &str = " Installed programs depend on registry entries, services, licences, drivers and shared runtimes that a file copy does not carry. MigrateX recommends reinstall, export or dump methods where copying would break the app. Nothing is chosen for you until you pick it.";
pub(super) const NO_ITEMS: &str = "No items selected";
const NO_ITEMS_TEXT: &str = "Go back and select the items to migrate.";
pub(super) const BACK_TO_ITEMS: &str = "Back to Item Selection";
const CHOOSE: &str = "Choose a method…";
const NO_METHOD: &str = "Choose a method to see what will happen.";
const SKIP_NOTE: &str = "Items set to “Skip this item” are kept in the report as Skipped.";
const BUTTON_ICON: f32 = 14.0;
/// `<b style="font-weight:600;font-size:13px">` on the cell's 20px line.
const NAME_TEXT: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
/// `.card-f`'s `.t-sub` line.
const FOOTER_LINE: f32 = 18.0;
/// `<th style="min-width:230px">` over the method; `max-width:420px` on the note cells.
const METHOD_MIN: f32 = 230.0;
const NOTE_MAX: f32 = 420.0;
const COLUMNS: [Col; 4] = [
    Col::AUTO,
    Col::AUTO,
    Col::AUTO.min(METHOD_MIN),
    Col::AUTO.max(NOTE_MAX),
];

/// `notes`: what a method does, for the last column.
pub(super) fn method_note(method: Method) -> &'static str {
    match method {
        Method::Reinstall => {
            "Installs the current version from the local cache or winget, then restores settings."
        }
        Method::Export => {
            "Exports configuration to the package and imports it on the destination. The program itself is not copied."
        }
        Method::Copy => {
            "Copies files with a SHA-256 check. Registry entries and services are not carried."
        }
        Method::Dump => {
            "Creates a consistent dump and restores it with the vendor tool. Safe for live databases."
        }
        Method::Guided => {
            "MigrateX gives a step-by-step checklist. You finish the installation or sign-in yourself."
        }
        Method::Skip => "Nothing is done for this item. Nothing is changed on the destination.",
    }
}

/// The row's `<option>` labels: the prompt, then each method, the recommended one marked.
pub(super) fn options(item: &CatalogItem) -> Vec<String> {
    std::iter::once(CHOOSE.to_owned())
        .chain(item.methods.iter().map(|&m| {
            if Some(m) == item.recommended {
                format!("{} (recommended)", m.label())
            } else {
                m.label().to_owned()
            }
        }))
        .collect()
}

pub(super) fn show(ui: &mut Ui, ws: &WorkspaceState) -> Option<Intent> {
    let rows: Vec<&CatalogItem> = ws.items.iter().filter(|i| i.selected).collect();
    let unset = unset_methods(&ws.items);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        let apply = Button::new(APPLY)
            .icon(Icon::Checkc, BUTTON_ICON)
            .enabled(unset > 0);
        if apply.show(ui).clicked() {
            intent = Some(Intent::ApplyRecommendedMethods);
        }
    });
    surface::callout(ui, Tone::Info, Icon::Info, |ui| {
        surface::callout_text(ui, &[Run::bold(WHY_TITLE), Run::plain(WHY)]);
    });
    if rows.is_empty() {
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::List,
                Tone::Neutral,
                NO_ITEMS,
                NO_ITEMS_TEXT,
                |ui| {
                    if Button::new(BACK_TO_ITEMS).primary().show(ui).clicked() {
                        intent = Some(Intent::Go(Route::new(Page::Migration, "items")));
                    }
                },
            );
        });
        return intent;
    }
    if let Some(asked) = table_card(ui, &rows) {
        intent = Some(asked);
    }
    intent
}

/// The table of selected items and the count of methods chosen.
fn table_card(ui: &mut Ui, rows: &[&CatalogItem]) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        Table::new(&COLUMNS, rows.len()).show(
            ui,
            |ui, c| {
                let label = ["Item", "Recommended", "Method", "What will happen"][c];
                table::th(ui, label);
            },
            |ui, r, c| {
                let item = rows[r];
                match c {
                    0 => {
                        ui.vertical(|ui| {
                            text::text(ui, NAME_TEXT, p.text, &item.name);
                            let caption =
                                format!("{} · {}", item.category, format_size(item.size_mb));
                            text::text(ui, typography::T_CAP, p.text3, &caption);
                        });
                    }
                    1 => {
                        let (tone, label) = item
                            .recommended
                            .map_or((Tone::Neutral, "None"), |m| (Tone::Info, m.label()));
                        table::td_badge(ui, tone, None, label);
                    }
                    2 => {
                        let labels = options(item);
                        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                        let width = table::fill_width(ui, form::select_width(ui, &labels));
                        let mut picked = item
                            .method
                            .and_then(|m| item.methods.iter().position(|&x| x == m))
                            .map_or(0, |i| i + 1);
                        let salt = ("method", item.id.as_str());
                        if form::select(
                            ui,
                            salt,
                            &format!("Method for {}", item.name),
                            &mut picked,
                            &labels,
                            Some(width),
                            true,
                        )
                        .changed()
                        {
                            let method = picked.checked_sub(1).map(|i| item.methods[i]);
                            intent = Some(Intent::SetMethod(item.id.clone(), method));
                        }
                    }
                    _ => {
                        let note = item.method.map_or(NO_METHOD, method_note);
                        table::td(ui, p.text2, note);
                    }
                }
            },
        );
        surface::card_footer(ui, FOOTER_LINE, |ui| {
            let set = (rows.iter().filter(|i| i.method.is_some()).count()).to_string();
            let total = rows.len().to_string();
            text::rich(
                ui,
                typography::T_SUB,
                p.text2,
                &[
                    Run::bold(&set),
                    Run::plain(" of "),
                    Run::bold(&total),
                    Run::plain(" methods chosen"),
                ],
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                text::text(ui, typography::T_CAP, p.text3, SKIP_NOTE);
            });
        });
    });
    intent
}
