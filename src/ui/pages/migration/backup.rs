//! Backup Configuration (`BackupCfg.dc.html` in the wizard): whether the destination's
//! files are backed up before they are overwritten, whether a restore point is made,
//! where backups go and how long they are kept, and an estimate of the backup.
//!
//! The source is never touched; every setting here concerns the destination.

use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::NOT_CHECKED;
use super::package::{KV_LABEL, estimate, help, titled};
use std::num::NonZeroU32;

use super::{MigrationPage, destination_device, storage_device};
use crate::application::services::workspace::{
    DeviceKind, DeviceSummary, WorkspaceState, active_conflicts, format_size,
};
use crate::domain::entities::backup::{BackupLocation, BackupPolicy, Retention};
use crate::domain::entities::device::DeviceId;
use crate::ui::components::badge::Tone;
use crate::ui::components::{form, surface};
use crate::ui::pages::{Confirmation, Intent, page_title};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Backup Configuration";
const SUBTITLE: &str = "Protect the destination before MigrateX changes it. These settings \
                        apply to files and settings that would be overwritten.";
const SOURCE_SAFE: &str = "The source is never modified.";
const SOURCE_SAFE_REST: &str = " This page only concerns the destination PC.";
pub(super) const OVERWRITE_TITLE: &str = "Back up destination files before overwriting";
const OVERWRITE_NOTE: &str = "Copies every file or setting that would be replaced into the \
                              backup location, so it can be restored.";
pub(super) const RESTORE_TITLE: &str = "Create a Windows restore point on the destination";
const UNAVAILABLE: &str = "Not available yet.";
const RESTORE_NOTE: &str = "Needed for a system-level rollback of installed applications. \
                            Requires System Protection to be enabled.";
pub(super) const BACKUPS_OFF: &str = "Backups are off. Items you resolve with “Overwrite \
                                      with source” cannot be undone from MigrateX.";
const KEEP_HELP: &str =
    "Expired backups are listed for review before deletion. They are never removed silently.";
/// `.card-b.col{gap:16px}` in Backup policy, and the column's cards 16 apart.
const CARD_GAP: f32 = SPACE_4;
/// A policy row's `.row{gap:12px}`, and `.opt`'s children 12 apart.
const ROW_GAP: f32 = 12.0;
/// The policy text's `.col{gap:2px}`.
const NOTE_GAP: f32 = 2.0;
const SWITCH_WIDTH: f32 = 36.0;
/// The location options' `.col` gap (8).
const OPT_GAP: f32 = SPACE_2;
/// `.opt .ico`: 32 square with a 16px icon.
const OPT_ICO: f32 = 32.0;
const OPT_ICON: f32 = 16.0;
/// The Retention field's `max-width:280px`.
const KEEP_WIDTH: f32 = 280.0;
/// `<b style="font-size:13px">` under the card body's 20px line height.
const BOLD13: typography::TextSpec = typography::T_BODY13;

/// Where backups are written (`b.loc`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Location {
    /// `D:\MigrateX\backups` on the destination (`dest`, the default).
    #[default]
    Destination,
    /// The external SSD (`ssd`).
    Ssd,
    /// The network drive (`nas`).
    Nas,
}

impl Location {
    pub fn label(self) -> &'static str {
        match self {
            Location::Destination => "On the destination PC",
            Location::Ssd => "External SSD",
            Location::Nas => "Network drive",
        }
    }
}

/// `Keep backups for`'s options; the second is the default (`keep: '30 days'`).
pub(super) const RETENTION: [&str; 4] = ["7 days", "30 days", "90 days", "Until I remove them"];

/// The step's settings (`w.backup`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupForm {
    /// Back up what would be overwritten. Turning it off asks first.
    pub overwrite: bool,
    /// Create a Windows restore point on the destination.
    pub restore: bool,
    pub location: Location,
    /// An index into `RETENTION`.
    pub keep: usize,
}

impl Default for BackupForm {
    fn default() -> Self {
        Self {
            overwrite: true,
            restore: true,
            location: Location::Destination,
            keep: 1,
        }
    }
}

impl BackupForm {
    /// The choices as the plan carries them. A chosen place with no device keeps its
    /// kind: it is never swapped for the destination.
    pub(crate) fn policy(&self, ws: &WorkspaceState) -> BackupPolicy {
        let on = |kind, none: &str| {
            let id = storage_device(ws, kind).map_or(none, |d| d.id.as_str());
            let id = DeviceId::new(id).or_else(|| DeviceId::new(none));
            BackupLocation::Storage(id.expect("the stand-in is not empty"))
        };
        let days = |days| NonZeroU32::new(days).map_or(Retention::UntilRemoved, Retention::Days);
        BackupPolicy {
            before_overwrite: self.overwrite,
            // Nothing creates one for real data, so the plan does not record one.
            restore_point: self.restore && ws.simulated,
            location: match self.location {
                Location::Destination => BackupLocation::Destination,
                Location::Ssd => on(DeviceKind::Drive, "external-drive"),
                Location::Nas => on(DeviceKind::Server, "network-drive"),
            },
            retention: match self.keep {
                0 => days(7),
                2 => days(90),
                3 => Retention::UntilRemoved,
                _ => days(30),
            },
        }
    }
}

/// One `.opt` in Backup location.
struct Place {
    location: Location,
    icon: Icon,
    text: String,
    free: String,
}

/// The three places, from the devices: the destination, the first external drive, and
/// the first network share (the mockup's `d6` and `d5`).
fn places(page: &MigrationPage, ws: &WorkspaceState) -> [Place; 3] {
    let destination = destination_device(page, ws);
    let ssd = storage_device(ws, DeviceKind::Drive);
    let nas = storage_device(ws, DeviceKind::Server);
    let free = |d: Option<&DeviceSummary>| {
        d.and_then(|d| d.free_gb)
            .map_or_else(|| "—".to_owned(), |gb| format!("{gb} GB free"))
    };
    let name = |d: Option<&DeviceSummary>, fallback: &str| {
        d.map_or_else(|| fallback.to_owned(), |d| d.name.clone())
    };
    let nas_name = name(nas, "NAS-DS920");
    let mut places = [
        Place {
            location: Location::Destination,
            icon: Icon::Devices,
            text: format!(
                "D:\\MigrateX\\backups on {}",
                name(destination, "destination")
            ),
            free: free(destination),
        },
        Place {
            location: Location::Ssd,
            icon: Icon::Drive,
            text: format!(
                "{}, {}",
                name(ssd, "SAMSUNG-T7 (E:)"),
                ssd.map_or("USB 3.2", |d| d.address.as_str())
            ),
            free: free(ssd),
        },
        Place {
            location: Location::Nas,
            icon: Icon::Server,
            text: format!("{nas_name} share \\\\{nas_name}\\migratex"),
            free: free(nas),
        },
    ];
    if !ws.simulated {
        let [here, others @ ..] = &mut places;
        here.text = format!(
            "MigrateX's backups folder on {}",
            name(destination, "the destination")
        );
        for place in others {
            place.text = UNAVAILABLE.to_owned();
            place.free = "—".to_owned();
        }
    }
    places
}

/// The Backup estimate's values.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Estimate {
    pub conflicts: String,
    pub size: String,
    pub location: &'static str,
    pub restore: &'static str,
    pub keep: &'static str,
}

/// What the backup will hold: the active items' conflicts, their backup size, and the
/// settings; "None" and "No backup" when backups are off.
pub(super) fn estimate_of(form: &BackupForm, ws: &WorkspaceState) -> Estimate {
    let conflicts = active_conflicts(ws);
    let mb: u64 = conflicts.iter().map(|c| c.backup_mb).sum();
    Estimate {
        conflicts: if ws.conflicts_checked {
            format!("{} items may overwrite", conflicts.len())
        } else {
            NOT_CHECKED.to_owned()
        },
        size: if !form.overwrite {
            "None".to_owned()
        } else if ws.conflicts_checked {
            format_size(mb)
        } else {
            NOT_CHECKED.to_owned()
        },
        location: if form.overwrite {
            form.location.label()
        } else {
            "No backup"
        },
        restore: if form.restore && ws.simulated {
            "Will be created"
        } else {
            "Not created"
        },
        keep: RETENTION.get(form.keep).copied().unwrap_or(RETENTION[1]),
    }
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let places = places(page, ws);
    let estimate = estimate_of(&page.backup, ws);
    let form = &mut page.backup;
    let before = *form;
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_title(ui, TITLE, &[Run::plain(SUBTITLE)]);
    surface::callout(ui, Tone::Ok, Icon::Shieldcheck, |ui| {
        surface::callout_text(ui, &[Run::bold(SOURCE_SAFE), Run::plain(SOURCE_SAFE_REST)]);
    });
    super::split(
        ui,
        "backup",
        CARD_GAP,
        |ui| {
            intent = policy_card(ui, form, ws.simulated);
            location_card(ui, form, &places, ws.simulated);
            retention_card(ui, form);
        },
        |ui| estimate_card(ui, &estimate),
    );
    // A validation run carries the choices it was started with.
    if *form != before {
        intent = Some(Intent::ResetValidation);
    }
    intent
}

/// Backup policy: the two switches, and a warning while backups are off.
fn policy_card(ui: &mut Ui, form: &mut BackupForm, simulated: bool) -> Option<Intent> {
    titled(ui, "Backup policy", |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, CARD_GAP);
        let mut intent = None;
        let mut overwrite = form.overwrite;
        if switch_row(
            ui,
            OVERWRITE_TITLE,
            OVERWRITE_NOTE,
            "Back up before overwriting",
            &mut overwrite,
        ) {
            // `toggleOverwrite`: turning backups off asks first; on applies at once.
            if overwrite {
                form.overwrite = true;
            } else {
                intent = Some(Intent::Confirm(Confirmation::DisableBackups));
            }
        }
        surface::hr(ui);
        if simulated {
            switch_row(
                ui,
                RESTORE_TITLE,
                RESTORE_NOTE,
                "Create restore point",
                &mut form.restore,
            );
        } else {
            let mut off = false;
            ui.add_enabled_ui(false, |ui| {
                switch_row(
                    ui,
                    RESTORE_TITLE,
                    UNAVAILABLE,
                    "Create restore point",
                    &mut off,
                )
            });
        }
        if !form.overwrite {
            surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
                surface::callout_text(ui, &[Run::plain(BACKUPS_OFF)]);
            });
        }
        intent
    })
}

/// A policy row: the bold title and its `.t-sub` note, the switch at the top right.
/// Returns whether the switch was flipped.
fn switch_row(ui: &mut Ui, title: &str, note: &str, label: &str, on: &mut bool) -> bool {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let wrap = Some(width - ROW_GAP - SWITCH_WIDTH);
    let head = BOLD13.rich(ui, &[Run::bold(title)], p.text, wrap);
    let body = typography::T_SUB.rich(ui, &[Run::plain(note)], p.text2, wrap);
    let head_height = head.size().y;
    let height = head_height + NOTE_GAP + body.size().y;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().galley(rect.min, head, p.text);
    ui.painter().galley(
        pos2(rect.left(), rect.top() + head_height + NOTE_GAP),
        body,
        p.text2,
    );
    let slot = Rect::from_min_size(
        pos2(rect.right() - SWITCH_WIDTH, rect.top()),
        vec2(SWITCH_WIDTH, 20.0),
    );
    // A child that does not allocate: the row already holds the switch's place.
    let mut child = ui.new_child(UiBuilder::new().max_rect(slot));
    form::switch(&mut child, on, label).changed()
}

/// Backup location: one `.opt` per place, the picked one marked.
fn location_card(ui: &mut Ui, form: &mut BackupForm, places: &[Place; 3], simulated: bool) {
    titled(ui, "Backup location", |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, OPT_GAP);
        for place in places {
            let on = form.location == place.location;
            let label = place.location.label();
            // Real backups are kept on the destination only.
            let usable = simulated || place.location == Location::Destination;
            if form::opt(ui, on, usable, label, |ui| option(ui, place)).clicked() {
                form.location = place.location;
            }
        }
    });
}

/// One place: its tile, name and path, and the free space at the end.
fn option(ui: &mut Ui, place: &Place) {
    let p = theme::palette(ui);
    surface::ico(ui, Tone::Neutral, place.icon, OPT_ICO, OPT_ICON);
    let cap = typography::T_CAP.galley(ui, &place.free, p.text3, None);
    let width = ui.available_width() - ROW_GAP - cap.size().x;
    let head = BOLD13.rich(
        ui,
        &[Run::bold(place.location.label())],
        p.text,
        Some(width),
    );
    let body = typography::T_SUB.rich(ui, &[Run::plain(&place.text)], p.text2, Some(width));
    let head_height = head.size().y;
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, head_height + body.size().y), Sense::hover());
    ui.painter().galley(rect.min, head, p.text);
    ui.painter()
        .galley(pos2(rect.left(), rect.top() + head_height), body, p.text2);
    let (slot, _) = ui.allocate_exact_size(cap.size(), Sense::hover());
    ui.painter().galley(slot.min, cap, p.text3);
}

/// Retention: how long backups are kept, in a field at most 280 wide.
fn retention_card(ui: &mut Ui, form: &mut BackupForm) {
    titled(ui, "Retention", |ui| {
        ui.allocate_ui_with_layout(
            vec2(KEEP_WIDTH.min(ui.available_width()), 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                form::field(ui, &[Run::plain("Keep backups for")], |ui| {
                    form::select(
                        ui,
                        "bk-keep",
                        "Keep backups for",
                        &mut form.keep,
                        &RETENTION,
                        None,
                        true,
                    );
                    help(ui, KEEP_HELP, false);
                });
            },
        );
    });
}

/// Backup estimate: conflicts, size, location, restore point, and retention.
fn estimate_card(ui: &mut Ui, e: &Estimate) {
    titled(ui, "Backup estimate", |ui| {
        surface::kv(ui, KV_LABEL, |kv| {
            kv.text("Conflicts", &e.conflicts);
            // Not a figure, so no "est." after it.
            if e.size == NOT_CHECKED {
                kv.text("Backup size", &e.size);
            } else {
                kv.row("Backup size", |ui| estimate(ui, &e.size));
            }
            kv.text("Location", e.location);
            kv.text("Restore point", e.restore);
            kv.text("Retention", e.keep);
        });
    });
}
