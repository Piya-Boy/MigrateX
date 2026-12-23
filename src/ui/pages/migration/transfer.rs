//! Transfer Configuration (`TransferCfg.dc.html` in the wizard): how the package reaches
//! the destination (six methods, each available or not from the devices), and, once one
//! is chosen, its options: SHA-256 verification, resumable transfer, and a bandwidth
//! limit.
//!
//! MigrateX works offline; the cloud method stays off unless it is enabled in Settings.

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use super::package::{help, titled};
use super::{MigrationPage, destination_device, storage_device};
use crate::application::services::workspace::{DeviceKind, DeviceSummary, WorkspaceState};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::{form, surface};
use crate::ui::pages::page_title;
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Transfer Configuration";
pub(super) const GATE: &str = "Choose a transfer method.";
pub(super) const VERIFY_TITLE: &str = "Verify every part with SHA-256 after transfer";
const VERIFY_NOTE: &str =
    "Recommended. A part that fails the check is sent again before restore begins.";
pub(super) const RESUME_TITLE: &str = "Make the transfer resumable";
const RESUME_NOTE: &str =
    "Writes checkpoints so an interrupted transfer continues instead of starting over.";
const BANDWIDTH_HELP: &str = "0 means unlimited. Useful on shared or Wi-Fi networks.";
const TLS_NOTE: &str = "The package is already encrypted. The connection adds TLS 1.3 with a \
                        key you confirm by comparing a short code on both PCs.";
/// `.g2`'s gap, between the method options both ways.
const GRID_GAP: f32 = SPACE_4;
/// `grid-template-columns:repeat(auto-fit,minmax(340px,1fr))`.
const CELL_MIN: f32 = 340.0;
/// The option's `.col{gap:3px}`.
const LINE_GAP: f32 = 3.0;
/// `.opt`'s children 12 apart; `.opt .ico` 32 square with a 16px icon.
const OPT_GAP: f32 = 12.0;
const OPT_ICO: f32 = 32.0;
const OPT_ICON: f32 = 16.0;
/// `.opt`'s 1px border and 12px vertical padding, both sides.
const OPT_CHROME_Y: f32 = 26.0;
/// The options card's `.card-b.col{gap:14px}`.
const BODY_GAP: f32 = 14.0;
/// The bandwidth field's `max-width:420px`.
const BANDWIDTH_WIDTH: f32 = 420.0;
/// The range: `min="0" max="500" step="50"`, in MB/s.
const BANDWIDTH_MAX: f32 = 500.0;
const BANDWIDTH_STEP: f32 = 50.0;

/// How the package travels (`t.method`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Ssd,
    Lan,
    Wifi,
    Direct,
    Nas,
    Cloud,
}

impl Method {
    pub const ALL: [Method; 6] = [
        Method::Ssd,
        Method::Lan,
        Method::Wifi,
        Method::Direct,
        Method::Nas,
        Method::Cloud,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Method::Ssd => "External SSD / USB",
            Method::Lan => "LAN",
            Method::Wifi => "Wi-Fi",
            Method::Direct => "Direct PC-to-PC",
            Method::Nas => "Network Drive / NAS",
            Method::Cloud => "Cloud (optional)",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Method::Ssd => Icon::Drive,
            Method::Lan | Method::Wifi => Icon::Wifi,
            Method::Direct => Icon::Link,
            Method::Nas => Icon::Server,
            Method::Cloud => Icon::Cloud,
        }
    }

    fn text(self) -> &'static str {
        match self {
            Method::Ssd => "Copy the package to a drive, then plug it into the destination.",
            Method::Lan => "Send over the wired local network to the destination agent.",
            Method::Wifi => "Same as LAN over wireless. Slower and less stable for large packages.",
            Method::Direct => "Ethernet or USB-C cable between the two PCs, no router needed.",
            Method::Nas => {
                "Store the package on a network share. The destination fetches it later."
            }
            Method::Cloud => {
                "Upload the encrypted package to your own cloud storage. Never required."
            }
        }
    }

    /// The badge while it can be used.
    fn ready(self) -> &'static str {
        match self {
            Method::Ssd | Method::Nas => "Detected",
            Method::Lan | Method::Wifi => "Available",
            Method::Direct => "Needs cable",
            Method::Cloud => "Optional",
        }
    }
}

/// The step's settings (`w.transfer`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransferForm {
    /// Nothing is chosen for the user.
    pub method: Option<Method>,
    pub verify: bool,
    pub resume: bool,
    /// MB/s; 0 is unlimited.
    pub bandwidth: f32,
}

impl Default for TransferForm {
    fn default() -> Self {
        Self {
            method: None,
            verify: true,
            resume: true,
            bandwidth: 0.0,
        }
    }
}

impl TransferForm {
    /// `stepGate`: a method must be chosen.
    pub fn blocker(&self) -> Option<&'static str> {
        self.method.is_none().then_some(GATE)
    }
}

/// One method as the page shows it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub method: Method,
    pub available: bool,
    pub detail: String,
}

impl Choice {
    /// The badge: ready, or "Off" for cloud and "Unavailable" for the rest.
    pub fn status(&self) -> &'static str {
        match (self.available, self.method) {
            (true, m) => m.ready(),
            (false, Method::Cloud) => "Off",
            (false, _) => "Unavailable",
        }
    }
}

/// Each method, available or not, with its detail line, from the devices.
pub(super) fn choices(page: &MigrationPage, ws: &WorkspaceState) -> Vec<Choice> {
    let dst = destination_device(page, ws);
    let ssd = storage_device(ws, DeviceKind::Drive);
    let nas = storage_device(ws, DeviceKind::Server);
    let online = |d: Option<&DeviceSummary>| d.is_some_and(|d| d.online);
    let conn = dst.map_or("", |d| d.connection.as_str());
    let dst_name = dst.map_or("the destination", |d| d.name.as_str());
    let direct = conn == "Direct";
    Method::ALL
        .into_iter()
        .map(|method| {
            let (available, detail) = match method {
                Method::Ssd => (
                    online(ssd),
                    format!(
                        "{} detected · typically 300 to 900 MB/s",
                        ssd.map_or("No drive", |d| d.name.as_str())
                    ),
                ),
                Method::Lan => (
                    online(dst) && (conn == "LAN" || conn == "Wi-Fi"),
                    match dst.filter(|d| !d.address.is_empty()) {
                        Some(d) => format!(
                            "{} reachable at {} · typically 80 to 110 MB/s on 1 Gbps",
                            d.name, d.address
                        ),
                        None => "Destination not reachable".to_owned(),
                    },
                ),
                Method::Wifi => (
                    online(dst),
                    "Typically 10 to 60 MB/s. Use resumable transfer.".to_owned(),
                ),
                Method::Direct => (
                    direct,
                    if direct {
                        format!("Direct link found on {dst_name}")
                    } else {
                        format!(
                            "No direct link detected on {dst_name}. Connect a cable to use this."
                        )
                    },
                ),
                // The share's path is the sample's, and nothing reaches a real one yet.
                Method::Nas if !ws.simulated => (false, "Not available yet".to_owned()),
                Method::Nas => (
                    online(nas),
                    format!(
                        "{} reachable · SMB share \\\\NAS-DS920\\migratex",
                        nas.map_or("NAS", |d| d.name.as_str())
                    ),
                ),
                // Nothing uploads anywhere yet, whatever a saved setting says.
                Method::Cloud if !ws.simulated => (false, "Not available yet".to_owned()),
                Method::Cloud => (
                    ws.settings.cloud,
                    if ws.settings.cloud {
                        "Provider configured in Settings".to_owned()
                    } else {
                        "Off. Enable it in Settings → Connections to use it.".to_owned()
                    },
                ),
            };
            Choice {
                method,
                available,
                detail,
            }
        })
        .collect()
}

/// `bwLabel`.
pub(super) fn bandwidth_label(bandwidth: f32) -> String {
    if bandwidth > 0.0 {
        format!("{bandwidth:.0} MB/s")
    } else {
        "Unlimited".to_owned()
    }
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) {
    let choices = choices(page, ws);
    let dest = destination_device(page, ws).map_or("the destination", |d| d.name.as_str());
    let form = &mut page.transfer;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_title(
        ui,
        TITLE,
        &[
            Run::plain("Choose how the package reaches "),
            Run::bold(dest),
            Run::plain(if ws.simulated {
                ". MigrateX works fully offline; the cloud option is off unless you enable it."
            } else {
                ". MigrateX works fully offline."
            }),
        ],
    );
    methods(ui, form, &choices);
    if let Some(method) = form.method {
        options_card(ui, form, method);
    }
}

/// The methods in a `.g2` of 340px-minimum columns, each row as tall as its tallest.
fn methods(ui: &mut Ui, form: &mut TransferForm, choices: &[Choice]) {
    let width = ui.available_width();
    let columns = (((width + GRID_GAP) / (CELL_MIN + GRID_GAP)).floor() as usize).max(1);
    let cell = (width - GRID_GAP * (columns - 1) as f32) / columns as f32;
    let cells: Vec<(f32, f32)> = (0..columns)
        .map(|i| (i as f32 * (cell + GRID_GAP), cell))
        .collect();
    let mut picked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = GRID_GAP;
        for (r, row) in choices.chunks(columns).enumerate() {
            surface::stretch_row(ui, ("tr-row", r), &cells[..row.len()], |i, ui, height| {
                let c = &row[i];
                let on = form.method == Some(c.method);
                let label = c.method.label();
                let r = form::opt(ui, on, c.available, label, |ui| {
                    if let Some(h) = height {
                        ui.set_min_height(h - OPT_CHROME_Y);
                    }
                    option(ui, c, on);
                });
                // A disabled `.opt` only senses hover: an unavailable one cannot be picked.
                if height.is_some() && r.clicked() {
                    picked = Some(c.method);
                }
            });
        }
    });
    if picked.is_some() {
        form.method = picked;
    }
}

/// One method: its tile (`ok` when chosen), the name with its status badge at the end,
/// the description, and the detail.
fn option(ui: &mut Ui, c: &Choice, on: bool) {
    let p = theme::palette(ui);
    let tone = if on { Tone::Ok } else { Tone::Neutral };
    surface::ico(ui, tone, c.method.icon(), OPT_ICO, OPT_ICON);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(OPT_GAP, LINE_GAP);
        ui.allocate_ui_with_layout(
            vec2(width, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let name =
                    typography::T_BODY13.rich(ui, &[Run::bold(c.method.label())], p.text, None);
                let (rect, _) = ui.allocate_exact_size(name.size(), Sense::hover());
                ui.painter().galley(rect.min, name, p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let tone = if c.available { Tone::Ok } else { Tone::Neutral };
                    badge::badge(ui, tone, None, c.status());
                });
            },
        );
        let wrap = Some(width);
        let text = typography::T_SUB.rich(ui, &[Run::plain(c.method.text())], p.text2, wrap);
        let (rect, _) = ui.allocate_exact_size(vec2(width, text.size().y), Sense::hover());
        ui.painter().galley(rect.min, text, p.text2);
        let detail = typography::T_CAP.rich(ui, &[Run::plain(&c.detail)], p.text3, wrap);
        let (rect, _) = ui.allocate_exact_size(vec2(width, detail.size().y), Sense::hover());
        ui.painter().galley(rect.min, detail, p.text3);
    });
}

/// Options for the chosen method: the two checks, the bandwidth limit, and the note on
/// the connection's encryption.
fn options_card(ui: &mut Ui, form: &mut TransferForm, method: Method) {
    titled(ui, &format!("Options for {}", method.label()), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
        form::check_note(ui, &mut form.verify, VERIFY_TITLE, VERIFY_NOTE);
        form::check_note(ui, &mut form.resume, RESUME_TITLE, RESUME_NOTE);
        ui.allocate_ui_with_layout(
            vec2(BANDWIDTH_WIDTH.min(ui.available_width()), 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                let label = format!("Bandwidth limit: {}", bandwidth_label(form.bandwidth));
                form::field(ui, &[Run::plain(&label)], |ui| {
                    form::range(
                        ui,
                        &label,
                        &mut form.bandwidth,
                        0.0,
                        BANDWIDTH_MAX,
                        BANDWIDTH_STEP,
                    );
                    help(ui, BANDWIDTH_HELP, false);
                });
            },
        );
        surface::callout(ui, Tone::Info, Icon::Lock, |ui| {
            surface::callout_text(ui, &[Run::plain(TLS_NOTE)]);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::{SettingFlag, Workspace};

    /// The cloud method is offered only with Settings → Connections' Cloud switch on,
    /// the mockup's `settings.cloud`.
    #[test]
    fn the_cloud_method_follows_the_settings_switch() {
        let mut ws = SimulatedWorkspace::new(1);
        let page = MigrationPage::default();
        let off = choices(&page, ws.state())
            .into_iter()
            .find(|c| c.method == Method::Cloud)
            .expect("cloud is always listed");
        assert!(!off.available);
        assert!(off.detail.starts_with("Off. Enable it in Settings"));
        ws.set_flag(SettingFlag::Cloud, true);
        let on = choices(&page, ws.state())
            .into_iter()
            .find(|c| c.method == Method::Cloud)
            .expect("cloud is always listed");
        assert!(on.available);
        assert_eq!(on.detail, "Provider configured in Settings");
    }
}
