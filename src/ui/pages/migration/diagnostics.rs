//! Read-only Diagnostics (`Diagnostics.dc.html`): checks on one device, run one a
//! second by the workspace, paused when a check needs administrator rights. The wizard
//! shows it for its source; the Devices group shows it for the selected device (the
//! mockup's `embedded ? srcDev : selDevice`), under its own title and with a select of
//! the online devices.

use eframe::egui::{Sense, Ui, vec2};

use super::{RowPad, check_row};
use crate::application::services::workspace::{
    CheckState, DeviceSummary, DiagnosticsSummary, RunStatus, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::surface::{self, stretch_row};
use crate::ui::components::{Lead, text};
use crate::ui::pages::{Intent, device_picker, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1, SPACE_1_5, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Read-only Diagnostics";
/// The Devices group's title.
const STANDALONE_TITLE: &str = "Device Diagnostics";
const SUBTITLE_AFTER: &str = ". No settings, files or registry values are changed.";
const PERMISSION_TEXT: &str = "Reading the HKLM registry and service list needs administrator rights. MigrateX only reads these values. Grant elevation for this session to continue; you can also skip this check and review a partial inventory.";
pub(super) const BLOCKED_DETAIL: &str =
    "Needs administrator rights to read HKLM. Grant elevation to continue.";
pub(super) const COPIED: &str = "Copied to clipboard.";
/// Icons: header buttons 14, the badge's lock 12, the callout's 16.
const BUTTON_ICON: f32 = 14.0;
const BADGE_ICON: f32 = 12.0;
const CALLOUT_ICON_GAP: f32 = SPACE_1_5;
/// `.g4{grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:16px}`; the last
/// stat is Progress.
const STAT_GAP: f32 = SPACE_4;
const PROGRESS: usize = 3;
/// The Progress bar's `margin-top:6px`, after the stat's 2px gap.
const BAR_GAP: f32 = SPACE_1_5;
/// `.card-b.flush{padding:8px 16px 4px}`; rows `padding:11px 0`, title and text 1 apart.
const BODY_TOP: f32 = SPACE_2;
const BODY_X: f32 = SPACE_4;
const BODY_BOTTOM: f32 = SPACE_1;
const ROW: RowPad = RowPad {
    top: 11.0,
    bottom: 11.0,
    gap: 1.0,
};
const RULE: f32 = 1.0;

pub(in crate::ui) fn show(
    ui: &mut Ui,
    device: Option<&str>,
    ws: &WorkspaceState,
    standalone: bool,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let run = &ws.diagnostics.of(device);
    let source = device.and_then(|id| ws.devices.iter().find(|d| d.id == id));
    let name = source.map_or("—", |d| d.name.as_str());
    let summary = run.summary();
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::plain("Read-only checks on "),
        Run::bold(name),
        Run::plain(SUBTITLE_AFTER),
    ];
    let title = if standalone { STANDALONE_TITLE } else { TITLE };
    page_header(ui, title, &subtitle, |ui| {
        if standalone {
            // The online devices, and the shown one even if it is not (the mockup's
            // select would then name another device than the page reads).
            let pickable: Vec<&DeviceSummary> = ws
                .devices
                .iter()
                .filter(|d| d.online || Some(d.id.as_str()) == device)
                .collect();
            let shown = device.unwrap_or_default();
            if let Some(id) = device_picker(ui, "diagnostics-picker", &pickable, shown) {
                // As from Device Manager: select it and reset the run.
                intent = Some(Intent::OpenDiagnostics(id));
            }
        }
        badge::badge(
            ui,
            Tone::Neutral,
            Some(Lead::Icon(Icon::Lock, BADGE_ICON)),
            "Read-only",
        );
        let start = || source.map(|d| Intent::StartDiagnostics(d.id.clone()));
        match run.status {
            RunStatus::Idle => {
                let b = Button::new("Run diagnostics")
                    .icon(Icon::Play, BUTTON_ICON)
                    .primary();
                if b.show(ui).clicked() {
                    intent = start();
                }
            }
            RunStatus::Done => {
                let again = Button::new("Run again").icon(Icon::Refresh, BUTTON_ICON);
                if again.show(ui).clicked() {
                    intent = start();
                }
                let copy = Button::new("Copy summary").icon(Icon::Copy, BUTTON_ICON);
                if copy.show(ui).clicked() {
                    let mark = if ws.simulated { ", simulated" } else { "" };
                    ui.ctx().copy_text(format!(
                        "Diagnostics for {name}: {} passed, {} warning. Read-only run{mark}.",
                        summary.passed, summary.warnings
                    ));
                    intent = Some(Intent::Inform(COPIED));
                }
            }
            RunStatus::Running | RunStatus::Blocked => {}
        }
    });
    if run.status == RunStatus::Blocked {
        surface::callout(ui, Tone::Warn, Icon::Lock, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, CALLOUT_ICON_GAP);
            surface::callout_text(ui, &[Run::bold("Permission required")]);
            surface::callout_text(ui, &[Run::plain(PERMISSION_TEXT)]);
            let b = Button::new("Grant elevation (UAC)").small().primary();
            if b.show(ui).clicked() {
                intent = Some(Intent::GrantElevation);
            }
        });
    }
    stats(ui, run.status, summary);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Checks");
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| {
                    let status = match run.status {
                        RunStatus::Idle => "Not run",
                        RunStatus::Running => "Running…",
                        RunStatus::Blocked => "Paused: permission required",
                        RunStatus::Done if ws.simulated => "Finished. No blocking issues.",
                        // The real checks are readings; none can block.
                        RunStatus::Done => {
                            "Finished. These checks do not decide whether the device is ready."
                        }
                    };
                    text::text(ui, typography::T_CAP, p.text3, status);
                },
            );
        });
        surface::card_body(ui, true, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(BODY_TOP);
            let inner = ui.available_width() - 2.0 * BODY_X;
            ui.horizontal(|ui| {
                ui.add_space(BODY_X);
                ui.vertical(|ui| {
                    ui.set_width(inner);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if run.status == RunStatus::Idle {
                        surface::empty(
                            ui,
                            Icon::Activity,
                            Tone::Neutral,
                            "Diagnostics have not run yet",
                            if ws.simulated {
                                "Run the read-only checks to verify the device is ready for a scan."
                            } else {
                                "Run the read-only checks to read this device's facts."
                            },
                            |_| {},
                        );
                    }
                    for (check, state) in run.checks.iter().zip(run.states()) {
                        let (tone, icon, label, detail) = match state {
                            CheckState::Pending => {
                                (Tone::Neutral, Icon::Circle, "Pending", "Waiting")
                            }
                            CheckState::Running => {
                                (Tone::Neutral, Icon::Loader, "Running", "Checking…")
                            }
                            CheckState::NeedsPermission => (
                                Tone::Warn,
                                Icon::Lock,
                                "Permission required",
                                BLOCKED_DETAIL,
                            ),
                            CheckState::Passed => {
                                (Tone::Ok, Icon::Checkc, "Passed", check.detail.as_str())
                            }
                            CheckState::Warning => {
                                (Tone::Warn, Icon::Alert, "Warning", check.detail.as_str())
                            }
                            CheckState::Note => {
                                (Tone::Info, Icon::Info, "Note", check.detail.as_str())
                            }
                        };
                        // A running check's badge is `b-info`; its tile stays plain.
                        let badge_tone = if state == CheckState::Running {
                            Tone::Info
                        } else {
                            tone
                        };
                        check_row(ui, ROW, tone, icon, &check.title, detail, |ui| {
                            badge::badge(ui, badge_tone, None, label);
                        });
                        let (rule, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), RULE), Sense::hover());
                        ui.painter().rect_filled(rule, 0, p.border);
                    }
                });
            });
            ui.add_space(BODY_BOTTOM);
        });
    });
    intent
}

/// `.g4` of Passed, Warnings, Needs permission, and Progress with its bar, all as tall
/// as the tallest. The page is at least 672 wide, so the four always fit 150 wide.
fn stats(ui: &mut Ui, status: RunStatus, summary: DiagnosticsSummary) {
    let cell = (ui.available_width() - 3.0 * STAT_GAP) / 4.0;
    let bar = match status {
        RunStatus::Done if summary.warnings > 0 => Tone::Warn,
        RunStatus::Done => Tone::Ok,
        RunStatus::Blocked => Tone::Warn,
        RunStatus::Idle | RunStatus::Running => Tone::Neutral,
    };
    let values = [
        ("Passed", summary.passed.to_string()),
        ("Warnings", summary.warnings.to_string()),
        ("Needs permission", summary.needs_permission.to_string()),
        ("Progress", format!("{}%", summary.percent)),
    ];
    let cells: Vec<(f32, f32)> = (0..4)
        .map(|i| (i as f32 * (cell + STAT_GAP), cell))
        .collect();
    stretch_row(ui, "diag-stats", &cells, |i, ui, height| {
        let (label, value) = &values[i];
        surface::stat(ui, label, value, height.unwrap_or(0.0), |ui| {
            if i == PROGRESS {
                ui.add_space(BAR_GAP);
                surface::bar(ui, summary.percent as f32, bar, false);
            }
        });
    });
}
