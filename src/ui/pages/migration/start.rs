//! New Migration (`NewMigration.dc.html`): pick the source and the destination, see the
//! route checks, and approve the agent on the destination.

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use super::{MigrationPage, NAME_LINE, NAME_TEXT, RowPad, check_row, wrapped};
use crate::application::services::workspace::{DeviceRole, DeviceSummary, WorkspaceState};
use crate::application::use_cases::choose_devices::{self, CheckStatus};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form;
use crate::ui::components::surface::{self, stretch_row};
use crate::ui::components::{Lead, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Confirmation, Intent, device_icon, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_0_5, SPACE_1_5, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, TextSpec};

const SUBTITLE: &str = "Choose the PC to read from and the PC to restore to. Scanning is read-only: nothing on the source is changed.";
const NOTE: &str = "Your choices stay editable until you start the migration. Each later step explains what will change, and nothing is restored without your final confirmation.";
/// `.g2{grid-template-columns:repeat(auto-fit,minmax(380px,1fr));gap:16px}`.
const DEVICE_COLUMN_MIN: f32 = 380.0;
const GRID_GAP: f32 = SPACE_4;
/// Icons: the header button and the `.opt` tiles 16 (`Discover devices` 14), the badge's
/// lock 12, the route rows' 15 in 28px tiles.
const BUTTON_ICON: f32 = 14.0;
const BADGE_ICON: f32 = 12.0;
const OPT_ICO: f32 = 32.0;
const OPT_ICON: f32 = 16.0;
/// The status `font-size:12px`.
const STATUS_TEXT: TextSpec = TextSpec::new(12.0, 20.0, 400.0);
/// A route row: `padding:10px 0;border-bottom:1px`; the agent row `padding-top:14px`.
const ROUTE_ROW: RowPad = RowPad {
    top: 10.0,
    bottom: 10.0,
    gap: 0.0,
};
const AGENT_ROW: RowPad = RowPad {
    top: 14.0,
    bottom: 0.0,
    gap: 0.0,
};
const RULE: f32 = 1.0;

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(
        ui,
        "New Migration",
        &[typography::Run::plain(SUBTITLE)],
        |ui| {
            let r = Button::new("Discover devices")
                .icon(Icon::Radio, BUTTON_ICON)
                .show(ui);
            if r.clicked() {
                intent = Some(Intent::Go(Route::new(Page::Devices, "discovery")));
            }
        },
    );
    if let Some(reset) = devices(ui, page, ws) {
        intent = Some(reset);
    }
    if route_check(ui, page, ws) {
        intent = Some(Intent::Confirm(Confirmation::ApproveAgent));
    }
    surface::callout(ui, Tone::Info, Icon::Info, |ui| {
        surface::callout_text(ui, &[typography::Run::plain(NOTE)]);
    });
    intent
}

fn find<'a>(ws: &'a WorkspaceState, id: Option<&String>) -> Option<&'a DeviceSummary> {
    id.and_then(|id| ws.devices.iter().find(|d| &d.id == id))
}

/// `.g2` of the Source and Destination cards, side by side when both fit 380 wide.
/// Returns `SourceChanged` when the source changed.
fn devices(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let width = ui.available_width();
    let columns = if 2.0 * DEVICE_COLUMN_MIN + GRID_GAP <= width {
        2
    } else {
        1
    };
    let cell = (width - GRID_GAP * (columns - 1) as f32) / columns as f32;
    let roles = [DeviceRole::Source, DeviceRole::Destination];
    let mut picked: Option<(DeviceRole, String)> = None;
    // `height` is the row's (0 in `stretch_row`'s hidden pass, which takes no clicks).
    let mut card = |i: usize, ui: &mut Ui, height: f32| {
        let role = roles[i];
        let chosen = match role {
            DeviceRole::Destination => page.choice.destination.clone(),
            _ => page.choice.source.clone(),
        };
        surface::card(ui, |ui| {
            ui.set_min_height((height - 2.0 * RULE).max(0.0));
            surface::card_header(ui, 20.0, |ui| {
                let (title, label) = match role {
                    DeviceRole::Destination => {
                        ("Destination device", "Will be modified after you approve")
                    }
                    _ => ("Source device", "Read-only"),
                };
                surface::card_title(ui, title);
                end_aligned(ui, |ui| {
                    if role == DeviceRole::Destination {
                        badge::badge(ui, Tone::Warn, None, label);
                    } else {
                        badge::badge(
                            ui,
                            Tone::Neutral,
                            Some(Lead::Icon(Icon::Lock, BADGE_ICON)),
                            label,
                        );
                    }
                });
            });
            surface::card_body(ui, false, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
                for d in ws.devices.iter().filter(|d| d.role == role) {
                    let on = chosen.as_deref() == Some(d.id.as_str());
                    let r = form::opt(ui, on, d.online, &d.name, |ui| option(ui, d, on, role));
                    if r.clicked() {
                        picked = Some((role, d.id.clone()));
                    }
                }
            });
        });
    };
    if columns == 2 {
        stretch_row(
            ui,
            "devices",
            &[(0.0, cell), (cell + GRID_GAP, cell)],
            |i, ui, h| card(i, ui, h.unwrap_or(0.0)),
        );
    } else {
        for i in 0..2 {
            if i > 0 {
                // `.g2`'s row gap, not the page's.
                ui.add_space(GRID_GAP - PAGE_GAP);
            }
            card(i, ui, 0.0);
        }
    }
    match picked {
        Some((DeviceRole::Destination, id)) => page.choice.destination = Some(id),
        // A new source starts its diagnostics over (`setSrc`).
        Some((_, id)) if page.choice.source.as_ref() != Some(&id) => {
            page.choice.source = Some(id);
            return Some(Intent::SourceChanged);
        }
        _ => {}
    }
    None
}

/// Draws the rest of a row at its end (`.sp` then the item).
fn end_aligned(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}

/// One `.opt`: the device tile, then its name and status, the system and address line,
/// the agent and snapshot (or free space) line, and why an offline one cannot be picked.
fn option(ui: &mut Ui, d: &DeviceSummary, on: bool, role: DeviceRole) {
    let p = theme::palette(ui);
    let tone = if on { Tone::Ok } else { Tone::Neutral };
    surface::ico(ui, tone, device_icon(d.kind), OPT_ICO, OPT_ICON);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_2, SPACE_0_5);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = NAME_LINE;
            text::text(ui, NAME_TEXT, p.text, &d.name);
            end_aligned(ui, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_1_5;
                let status = if d.online { "Online" } else { "Offline" };
                text::text(ui, STATUS_TEXT, p.text, status);
                badge::dot(ui, if d.online { Tone::Ok } else { Tone::Err });
            });
        });
        let sub = format!("{} · {} · {}", d.os, d.connection, d.address);
        wrapped(ui, typography::T_SUB, p.text2, &sub);
        let cap = match role {
            DeviceRole::Destination => format!("Agent: {} · Free: {}", d.agent, free_space(d)),
            _ => format!("Agent: {} · Snapshot: {}", d.agent, d.snapshot),
        };
        wrapped(ui, typography::T_CAP, p.text3, &cap);
        if !d.online {
            wrapped(
                ui,
                typography::T_CAP,
                p.warn,
                "Offline. Reconnect this device to select it.",
            );
        }
    });
}

/// The free space as read, or a dash: an unread size is not zero.
fn free_space(d: &DeviceSummary) -> String {
    d.free_gb
        .map_or_else(|| "—".to_owned(), |gb| format!("{gb} GB"))
}

/// The Route check card; returns whether "Review and approve" was clicked.
fn route_check(ui: &mut Ui, page: &MigrationPage, ws: &WorkspaceState) -> bool {
    let p = theme::palette(ui);
    let src = find(ws, page.choice.source.as_ref());
    let dst = find(ws, page.choice.destination.as_ref());
    let checks = choose_devices::route_checks(src, dst);
    let name =
        |d: Option<&DeviceSummary>, none: &str| d.map_or(none.to_owned(), |d| d.name.clone());
    let os = |d: Option<&DeviceSummary>| d.map_or("—".to_owned(), |d| d.os.clone());
    let rows = [
        (
            "Different devices",
            if checks.different == CheckStatus::Blocked {
                "Source and destination are the same PC. Pick another destination.".to_owned()
            } else {
                format!("{} to {}", name(src, "—"), name(dst, "—"))
            },
            checks.different,
        ),
        (
            "Both devices online",
            match (src, dst) {
                (Some(s), Some(d)) if checks.online == CheckStatus::Passed => {
                    format!("Both reachable over {} and {}.", s.connection, d.connection)
                }
                _ => "At least one device is offline.".to_owned(),
            },
            checks.online,
        ),
        (
            "Operating system compatibility",
            if checks.os == CheckStatus::Review {
                format!(
                    "{} to {}. Upgrading Windows version: some applications are re-checked in the Preview step.",
                    os(src),
                    os(dst)
                )
            } else {
                format!("{} to {}.", os(src), os(dst))
            },
            checks.os,
        ),
        (
            "Destination storage",
            format!(
                "{} free on {}. The exact need is calculated after you select items.",
                dst.map_or_else(|| "—".to_owned(), free_space),
                name(dst, "destination")
            ),
            checks.storage,
        ),
    ];
    let approved = page.choice.agent_approved();
    let mut clicked = false;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Route check");
            end_aligned(ui, |ui| {
                text::text(
                    ui,
                    typography::T_CAP,
                    p.text3,
                    "Based on last known device information",
                );
            });
        });
        surface::card_body(ui, false, |ui| {
            for (title, body, status) in &rows {
                let (tone, icon, label) = match status {
                    CheckStatus::Passed => (Tone::Ok, Icon::Checkc, "Passed"),
                    CheckStatus::Review => (Tone::Warn, Icon::Alert, "Review"),
                    CheckStatus::Blocked => (Tone::Err, Icon::Xc, "Blocked"),
                };
                check_row(ui, ROUTE_ROW, tone, icon, title, body, |ui| {
                    badge::badge(ui, tone, None, label);
                });
                let (rule, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), RULE), Sense::hover());
                ui.painter().rect_filled(rule, 0, p.border);
            }
            let (tone, text, label) = if approved {
                (
                    Tone::Ok,
                    "Approved: the agent starts on demand for this migration only and stops when it finishes.".to_owned(),
                    "Approved",
                )
            } else {
                (
                    Tone::Warn,
                    format!(
                        "Not approved. MigrateX starts a temporary agent on {} only after you approve.",
                        name(dst, "the destination")
                    ),
                    "Review and approve",
                )
            };
            check_row(
                ui,
                AGENT_ROW,
                tone,
                Icon::Shield,
                "MigrateX Agent on the destination",
                &text,
                |ui| {
                    let mut b = Button::new(label).small().enabled(!approved);
                    if !approved {
                        b = b.primary();
                    }
                    clicked = b.show(ui).clicked();
                },
            );
        });
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;

    #[test]
    fn free_space_that_was_not_read_is_a_dash_not_zero() {
        let ws = SimulatedWorkspace::new(1);
        let mut device = ws.state().devices[0].clone();
        device.free_gb = Some(0);
        assert_eq!(free_space(&device), "0 GB");
        device.free_gb = None;
        assert_eq!(free_space(&device), "\u{2014}");
    }
}
