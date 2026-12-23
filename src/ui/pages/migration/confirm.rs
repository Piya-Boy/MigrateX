//! Final Confirmation (`Confirm.dc.html`): what the migration will do, three statements
//! to tick, and the destination's name to type before Start. Start asks once more
//! (`Confirmation::StartMigration`); the workspace checks `start_blocker` again before
//! the job starts.

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use super::NOT_CHECKED;
use super::{MigrationPage, destination_device};
use crate::application::services::workspace::{
    ConflictResolution, Decision, Method, WorkspaceState, conflicts_for, data_size,
    needed_dependencies, start_blocker,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form::{self, Input};
use crate::ui::components::{surface, text};
use crate::ui::pages::{Confirmation, Intent, page_title};
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_4};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Final Confirmation";
const START: &str = "Start migration";
pub(super) const REASON_TICK: &str =
    "Tick all three statements and type the destination name to enable Start.";
pub(super) const REASON_READY: &str = "Ready. You will confirm once more before the job starts.";
pub(super) const NAME_MATCHES: &str = "Name matches.";
pub(super) const NAME_EXACT: &str = "Type the destination name exactly.";
const ACK_PREVIEW: &str = "I reviewed the migration preview and the method chosen for each item.";
const ACK_OVERWRITE: &str = "I understand that items resolved with \u{201c}Overwrite with source\u{201d} replace destination files";
const ACK_APPS: &str = "I understand that applications are reinstalled or configured, not simply \
                        copied, and some items may finish with warnings.";

/// `.card-b > .row` of devices: 32px tiles with 16px icons, 12 apart, 14 above the list.
const ROUTE_HEIGHT: f32 = 32.0;
const ROUTE_GAP: f32 = 12.0;
const ROUTE_ICON: f32 = 16.0;
/// The row's `margin-bottom:14px` collapses with the list's 13px top margin.
const ROUTE_MARGIN: f32 = 14.0;
/// `<b>` in the card body: 14px on the 20px line, at the 600 face the mockups load.
const NAME: TextSpec = TextSpec::new(14.0, 20.0, typography::BOLD);
const KV_LABEL: f32 = 160.0;
/// The approval card's `.col` gap, and the field's `max-width`.
const ACK_GAP: f32 = 12.0;
const FIELD_MAX: f32 = 380.0;
/// Start: `height:40px;font-size:14px`, a 16px play icon.
const START_HEIGHT: f32 = 40.0;
const START_FONT: f32 = 14.0;

/// The approval (`w.ack`, `w.typed`), kept while the user moves between steps.
#[derive(Debug, Default)]
pub struct ConfirmForm {
    pub ack: [bool; 3],
    pub typed: String,
}

/// What will happen: the card's list, word for word.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Facts {
    pub source: String,
    pub destination: String,
    pub items: String,
    pub size: String,
    pub methods: String,
    pub package: String,
    pub transfer: String,
    pub backups: String,
    pub conflicts: String,
    pub dependencies: String,
}

pub(super) fn facts(page: &MigrationPage, ws: &WorkspaceState) -> Facts {
    let name = |id: Option<&str>| {
        id.and_then(|id| ws.devices.iter().find(|d| d.id == id))
            .map_or_else(|| "—".to_owned(), |d| d.name.clone())
    };
    let selected: Vec<_> = ws.items.iter().filter(|i| i.selected).collect();
    let active: Vec<_> = selected
        .iter()
        .filter(|i| i.method != Some(Method::Skip))
        .collect();
    // In the order each method first appears (`Object.keys` of the counts).
    let mut counts: Vec<(Method, usize)> = Vec::new();
    for m in active.iter().filter_map(|i| i.method) {
        match counts.iter_mut().find(|(x, _)| *x == m) {
            Some((_, n)) => *n += 1,
            None => counts.push((m, 1)),
        }
    }
    let methods = counts
        .iter()
        .map(|(m, n)| format!("{n} {}", m.label().to_lowercase()))
        .collect::<Vec<_>>()
        .join(", ");
    let transfer = &page.transfer;
    let backup = &page.backup;
    let conflicts = conflicts_for(ws, page.choice.destination.as_deref());
    let resolved = conflicts.iter().filter(|c| c.choice.is_some()).count();
    let overwrite = conflicts
        .iter()
        .filter(|c| c.choice == Some(ConflictResolution::Overwrite))
        .count();
    let deps = needed_dependencies(ws);
    let decided = |d: Decision| deps.iter().filter(|(x, _)| x.decision == Some(d)).count();
    Facts {
        source: name(page.choice.source.as_deref()),
        destination: name(page.choice.destination.as_deref()),
        items: format!(
            "{} to migrate, {} skipped",
            active.len(),
            selected.len() - active.len()
        ),
        size: data_size(active.iter().map(|i| &***i)),
        methods: if methods.is_empty() {
            "—".to_owned()
        } else {
            methods
        },
        package: format!(
            "{}, encrypted",
            if page.package.name.is_empty() {
                "—"
            } else {
                page.package.name.as_str()
            }
        ),
        transfer: format!(
            "{}{}",
            transfer.method.map_or("—", |m| m.label()),
            if transfer.verify {
                ", SHA-256 verified"
            } else {
                ""
            }
        ),
        backups: format!(
            "{}{}",
            if backup.overwrite {
                "Before overwrite"
            } else {
                "Off"
            },
            // Nothing creates a restore point for real data.
            if !ws.simulated {
                ", no restore point"
            } else if backup.restore && backup.overwrite {
                " + restore point"
            } else {
                ""
            }
        ),
        conflicts: if ws.conflicts_checked {
            format!("{resolved} resolved ({overwrite} overwrite)")
        } else {
            NOT_CHECKED.to_owned()
        },
        dependencies: if ws.dependencies_checked {
            format!(
                "{} approved to install, {} skipped",
                decided(Decision::Install),
                decided(Decision::Skip)
            )
        } else {
            NOT_CHECKED.to_owned()
        },
    }
}

/// The typed name matches the destination's, case ignored (`ok`).
pub(super) fn name_matches(page: &MigrationPage, ws: &WorkspaceState) -> bool {
    destination_device(page, ws).is_some_and(|d| {
        !d.name.is_empty() && page.confirm.typed.trim().to_lowercase() == d.name.to_lowercase()
    })
}

/// All three statements ticked and the name typed (`all`).
pub(crate) fn approved(page: &MigrationPage, ws: &WorkspaceState) -> bool {
    page.confirm.ack.iter().all(|a| *a) && name_matches(page, ws)
}

/// Why Start is disabled, or that it is ready. Something the user cannot fix here
/// (`start_blocker`) comes first: the mockup's gates keep it from this step.
pub(super) fn reason(page: &MigrationPage, ws: &WorkspaceState) -> (&'static str, bool) {
    if let Some(b) = start_blocker(ws, page.choice.destination.as_deref()) {
        (b.reason(), false)
    } else if approved(page, ws) {
        (REASON_READY, true)
    } else {
        (REASON_TICK, false)
    }
}

/// The question Start asks (`start`'s body, without the prototype's last line).
pub(crate) fn start_question(page: &MigrationPage, ws: &WorkspaceState) -> String {
    let f = facts(page, ws);
    let active = ws
        .items
        .iter()
        .filter(|i| i.selected && i.method != Some(Method::Skip))
        .count();
    format!(
        "MigrateX will begin restoring {active} items to {} ({}).\nYou can pause, cancel or \
         recover the job at any time. The source stays unchanged.",
        f.destination, f.size
    )
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let f = facts(page, ws);
    let (reason, ready) = reason(page, ws);
    let matches = name_matches(page, ws);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_title(
        ui,
        TITLE,
        &[
            Run::plain("Last review before MigrateX changes "),
            Run::bold(&f.destination),
            Run::plain(
                ". After you start, earlier steps are locked and the job can only be paused, \
                 cancelled or recovered.",
            ),
        ],
    );
    let backup_note = if page.backup.overwrite {
        " after a backup."
    } else {
        " with no backup."
    };
    let form = &mut page.confirm;
    super::split(
        ui,
        "confirm",
        SPACE_4,
        |ui| {
            happen_card(ui, &f);
            surface::card(ui, |ui| {
                surface::card_header(ui, 20.0, |ui| surface::card_title(ui, "Your approval"));
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, ACK_GAP);
                    let labels: [&[Run<'_>]; 3] = [
                        &[Run::plain(ACK_PREVIEW)],
                        &[Run::plain(ACK_OVERWRITE), Run::plain(backup_note)],
                        &[Run::plain(ACK_APPS)],
                    ];
                    for (ack, label) in form.ack.iter_mut().zip(labels) {
                        form::check(ui, ack, label, true);
                    }
                    let width = ui.available_width().min(FIELD_MAX);
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            let label = [
                                Run::plain("Type the destination name "),
                                Run::bold(&f.destination),
                                Run::plain(" to confirm"),
                            ];
                            // The box is named with what to type: the placeholder is silent.
                            let name =
                                format!("Type the destination name {} to confirm", f.destination);
                            form::field(ui, &label, |ui| {
                                Input::new(&mut form.typed, &name)
                                    .placeholder(&f.destination)
                                    .show(ui);
                                let (help, error) = if matches {
                                    (NAME_MATCHES, false)
                                } else {
                                    (NAME_EXACT, !form.typed.is_empty())
                                };
                                super::package::help(ui, help, error);
                            });
                        },
                    );
                });
            });
        },
        |ui| {
            surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
                surface::callout_text(
                    ui,
                    &[
                        Run::bold("This changes the destination PC."),
                        Run::plain(&if ws.simulated {
                            format!(
                                " In the real app, applications are installed and files are \
                                 written on {}. In this prototype every step is simulated and \
                                 nothing on this computer is touched.",
                                f.destination
                            )
                        } else {
                            format!(
                                " Settings and files are written on {}. Applications are not \
                                 installed for you.",
                                f.destination
                            )
                        }),
                    ],
                );
            });
            let start = Button::new(START)
                .primary()
                .icon(Icon::Play, ROUTE_ICON)
                .size(START_HEIGHT, START_FONT)
                .full_width()
                .enabled(ready);
            if start.show(ui).clicked() {
                intent = Some(Intent::Confirm(Confirmation::StartMigration));
            }
            let p = theme::palette(ui);
            text::text(ui, typography::T_CAP, p.text3, reason);
        },
    );
    intent
}

/// What will happen: source to destination, then the list.
fn happen_card(ui: &mut Ui, f: &Facts) {
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, "What will happen"));
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            surface::row(ui, ROUTE_HEIGHT, ROUTE_GAP, |ui| {
                let p = theme::palette(ui);
                surface::ico(ui, Tone::Neutral, Icon::Devices, ROUTE_HEIGHT, ROUTE_ICON);
                text::text(ui, NAME, p.text, &f.source);
                let (arrow, _) =
                    ui.allocate_exact_size(vec2(ROUTE_ICON, ROUTE_ICON), Sense::hover());
                icons::paint(ui.painter(), arrow, Icon::ArrowR, p.text);
                surface::ico(ui, Tone::Warn, Icon::Devices, ROUTE_HEIGHT, ROUTE_ICON);
                text::text(ui, NAME, p.text, &f.destination);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge::badge(ui, Tone::Ok, None, "Source is read-only");
                });
            });
            ui.add_space(ROUTE_MARGIN - surface::KV_MARGIN);
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Items", &f.items);
                kv.text("Data", &f.size);
                kv.text("Methods", &f.methods);
                kv.text("Package", &f.package);
                kv.text("Transfer", &f.transfer);
                kv.text("Backups", &f.backups);
                kv.text("Conflicts", &f.conflicts);
                kv.text("Dependencies", &f.dependencies);
            });
        });
    });
}
