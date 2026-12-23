//! Conflict Resolution (`Conflicts.dc.html` in the wizard): what the items to migrate
//! would clash with on the destination, the difference, and the user's resolution for
//! each. Nothing is replaced here; the choices apply when the migration runs.

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use super::{MigrationPage, destination_device};
use crate::application::services::workspace::{
    Conflict, ConflictResolution, WorkspaceState, conflicts_for, pending_conflicts,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{form, surface};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Conflict Resolution";
pub(super) const SAFEST: &str = "Choose the safest option for unresolved";
pub(super) const NONE_TITLE: &str = "No conflicts for your selection";
const NONE_TEXT: &str = "Nothing on the destination clashes with the items you chose.";
pub(super) const RESOLVED: &str = "Resolved";
/// What stands where conflicts would be while the destination was not looked at.
pub(super) const NOT_CHECKED: &str = "Not checked";
const NOT_CHECKED_SUBTITLE: &str = "What the migration would overwrite is not known yet.";
const NOT_CHECKED_TEXT: &str = "MigrateX does not look at the destination for conflicts yet. Files and settings that are already there have not been compared.";
pub(super) const NEEDS_DECISION: &str = "Needs a decision";
const SAFE: &str = "Safe";
const REPLACES: &str = "Replaces data";
/// `.g4` here: `repeat(auto-fit,minmax(150px,1fr))`.
const STAT_MIN: f32 = 150.0;
const STAT_GAP: f32 = SPACE_4;
/// The Resolved bar's `margin-top:6px`, after the stat's 2px gap.
const BAR_GAP: f32 = 6.0;
/// `.card-h` with a 24px `.ico` and a 14px icon.
const HEADER_HEIGHT: f32 = 24.0;
const HEADER_ICO: f32 = 24.0;
const HEADER_ICON: f32 = 14.0;
/// `.card-b.col{gap:14px}`.
const BODY_GAP: f32 = 14.0;
/// `.g3{gap:10px}` with `repeat(auto-fit,minmax(260px,1fr))`.
const OPT_MIN: f32 = 260.0;
const OPT_GAP: f32 = 10.0;
/// `.opt`'s padding and border, top and bottom: a stretched option's content height is
/// the row's less these.
const OPT_CHROME_Y: f32 = 26.0;
/// The option's `.col{gap:2px}`.
const OPT_LINE_GAP: f32 = 2.0;
const COLUMNS: [Col; 3] = [Col::AUTO, Col::AUTO, Col::AUTO];

/// The resolution's label, its explanation, and whether it replaces destination data
/// (`copts`).
pub(super) fn option(r: ConflictResolution) -> (&'static str, &'static str, bool) {
    match r {
        ConflictResolution::Merge => ("Merge", "Combine both. Source wins on equal keys.", false),
        ConflictResolution::KeepDestination => (
            "Keep destination",
            "Leave the destination file as is. The source value is not applied.",
            false,
        ),
        ConflictResolution::Overwrite => (
            "Overwrite with source",
            "Replace the destination. A backup copy is made first.",
            true,
        ),
        ConflictResolution::KeepBoth => (
            "Keep both (rename incoming)",
            "Incoming files get a “-migrated” suffix. Nothing is replaced.",
            false,
        ),
    }
}

/// The four stats' values (`sum`): total, resolved, overwrites, and the overwrites backed
/// up first, "0 (backup off)" when backups are off.
pub(super) struct Summary {
    pub total: usize,
    pub done: usize,
    pub overwrites: usize,
    pub backed_up: String,
}

pub(super) fn summary(conflicts: &[Conflict], backups: bool) -> Summary {
    let done = conflicts.iter().filter(|c| c.choice.is_some()).count();
    let overwrites = conflicts
        .iter()
        .filter(|c| c.choice == Some(ConflictResolution::Overwrite))
        .count();
    Summary {
        total: conflicts.len(),
        done,
        overwrites,
        backed_up: if backups {
            overwrites.to_string()
        } else {
            "0 (backup off)".to_owned()
        },
    }
}

/// `stepGate('conflicts')`, word for word.
pub(super) fn blocker(page: &MigrationPage, ws: &WorkspaceState) -> Option<String> {
    let pending = pending_conflicts(ws, page.choice.destination.as_deref());
    let plural = if pending == 1 { "" } else { "s" };
    (pending > 0).then(|| format!("{pending} conflict{plural} still need a resolution."))
}

pub(super) fn show(ui: &mut Ui, page: &MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    let conflicts = conflicts_for(ws, page.choice.destination.as_deref());
    let sum = summary(&conflicts, page.backup.overwrite);
    let dest = destination_device(page, ws).map_or("the destination", |d| d.name.as_str());
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::plain("These items already exist on "),
        Run::bold(dest),
        Run::plain(
            ". Preview the difference and choose what happens. Nothing is replaced until you confirm the migration.",
        ),
    ];
    if !ws.conflicts_checked {
        page_header(ui, TITLE, &[Run::plain(NOT_CHECKED_SUBTITLE)], |_| {});
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::Alert,
                Tone::Warn,
                NOT_CHECKED,
                NOT_CHECKED_TEXT,
                |_| {},
            );
        });
        return None;
    }
    page_header(ui, TITLE, &subtitle, |ui| {
        let safest = Button::new(SAFEST)
            .icon(Icon::Shieldcheck, 14.0)
            .enabled(sum.done < sum.total);
        if safest.show(ui).clicked() {
            intent = Some(Intent::ResolveSafest);
        }
    });
    stats(ui, &sum);
    if conflicts.is_empty() {
        surface::card(ui, |ui| {
            surface::empty(ui, Icon::Checkc, Tone::Ok, NONE_TITLE, NONE_TEXT, |_| {});
        });
    }
    for c in &conflicts {
        let name = ws
            .items
            .iter()
            .find(|i| i.id == c.item)
            .map_or(c.item.as_str(), |i| i.name.as_str());
        if let Some(choice) = conflict_card(ui, c, name) {
            intent = Some(Intent::SetConflict(c.id.clone(), choice));
        }
    }
    intent
}

/// Conflicts, Resolved with its bar (`ok` once all are resolved), Overwrite choices, and
/// Backed up first, in `minmax(150px,1fr)` columns.
fn stats(ui: &mut Ui, sum: &Summary) {
    let values = [
        sum.total.to_string(),
        format!("{} of {}", sum.done, sum.total),
        sum.overwrites.to_string(),
        sum.backed_up.clone(),
    ];
    let labels = [
        "Conflicts",
        RESOLVED,
        "Overwrite choices",
        "Backed up first",
    ];
    let pct = if sum.total == 0 {
        100.0
    } else {
        (sum.done as f32 / sum.total as f32 * 100.0).round()
    };
    let tone = if sum.done == sum.total {
        Tone::Ok
    } else {
        Tone::Neutral
    };
    surface::auto_fit(
        ui,
        "conflict-stats",
        values.len(),
        STAT_MIN,
        STAT_GAP,
        |i, ui, height| {
            surface::stat(ui, labels[i], &values[i], height.unwrap_or(0.0), |ui| {
                if i == 1 {
                    ui.add_space(BAR_GAP);
                    surface::bar(ui, pct, tone, false);
                }
            });
        },
    );
}

/// One conflict: its state in the header, what exists, the rows that differ, and the
/// resolutions offered. Returns the resolution clicked.
fn conflict_card(ui: &mut Ui, c: &Conflict, name: &str) -> Option<ConflictResolution> {
    let mut picked = None;
    let p = theme::palette(ui);
    let (tone, icon, state) = match c.choice {
        Some(_) => (Tone::Ok, Icon::Checkc, RESOLVED),
        None => (Tone::Warn, Icon::Alert, NEEDS_DECISION),
    };
    ui.push_id(("conflict", &c.id), |ui| {
        surface::card(ui, |ui| {
            surface::card_header(ui, HEADER_HEIGHT, |ui| {
                surface::ico(ui, tone, icon, HEADER_ICO, HEADER_ICON);
                surface::card_title(ui, name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge::badge(ui, tone, None, state);
                });
            });
            surface::card_body(ui, false, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
                crate::ui::components::text::text(ui, typography::T_SUB, p.text2, &c.what);
                Table::new(&COLUMNS, c.rows.len()).bordered().show(
                    ui,
                    |ui, col| {
                        table::th(
                            ui,
                            [
                                "Setting or file",
                                "Source (WORKSTATION-OLD)",
                                "Destination (existing)",
                            ][col],
                        );
                    },
                    |ui, r, col| {
                        let value = &c.rows[r][col];
                        if col == 0 {
                            table::td_mono(ui, value);
                        } else {
                            table::td(ui, p.text, value);
                        }
                    },
                );
                surface::auto_fit(
                    ui,
                    ("conflict-opts", &c.id),
                    c.options.len(),
                    OPT_MIN,
                    OPT_GAP,
                    |i, ui, height| {
                        let r = c.options[i];
                        let (label, _, _) = option(r);
                        let on = c.choice == Some(r);
                        let response = form::opt(ui, on, true, label, |ui| {
                            if let Some(h) = height {
                                ui.set_min_height(h - OPT_CHROME_Y);
                            }
                            opt_body(ui, r);
                        });
                        if height.is_some() && response.clicked() {
                            picked = Some(r);
                        }
                    },
                );
            });
        });
    });
    picked
}

/// The option's label and risk badge over its explanation.
fn opt_body(ui: &mut Ui, r: ConflictResolution) {
    let p = theme::palette(ui);
    let (label, text, high) = option(r);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, OPT_LINE_GAP);
        ui.allocate_ui_with_layout(
            vec2(width, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let name = typography::T_BODY13.rich(ui, &[Run::bold(label)], p.text, None);
                let (rect, _) = ui.allocate_exact_size(name.size(), Sense::hover());
                ui.painter().galley(rect.min, name, p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (tone, risk) = if high {
                        (Tone::Warn, REPLACES)
                    } else {
                        (Tone::Ok, SAFE)
                    };
                    badge::badge(ui, tone, None, risk);
                });
            },
        );
        let g = typography::T_CAP.galley(ui, text, p.text3, Some(width));
        let (rect, _) = ui.allocate_exact_size(vec2(width, g.size().y), Sense::hover());
        ui.painter().galley(rect.min, g, p.text3);
    });
}
