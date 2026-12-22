//! Device Details (`DeviceDetails.dc.html`): one device's identity, hardware, operating
//! system, volumes, software, network and scan snapshot, chosen by the header's select.

use eframe::egui::{Align, Layout, Ui, vec2};

use crate::application::services::workspace::{
    CatalogItem, DeviceDetails, DeviceRole, DeviceSummary, Support, Volume, WorkspaceState,
    device_details,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form::{self, Tab};
use crate::ui::components::table::{self, Col, Table, Width};
use crate::ui::components::{Lead, surface, text};
use crate::ui::pages::{Intent, device_icon, page_header_icon};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::PAGE_GAP;
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

/// The device tabs (`names`).
const TABS: [&str; 7] = [
    "Overview",
    "Hardware",
    "Operating system",
    "Storage",
    "Software",
    "Network",
    "Snapshot",
];
/// The badge row (`.row.wrap`), 8 apart.
const ROW_GAP: f32 = 8.0;
const BUTTON_ICON: f32 = 14.0;
/// The Overview's two cards (`.g2`), 16 apart.
const OVERVIEW_GAP: f32 = 16.0;
const KV_LABEL: f32 = 160.0;
/// `.col{gap:8px}`.
const COL_GAP: f32 = 8.0;
const CARD_BORDER: f32 = 1.0;
/// The glance row's bar sits 4 under its caption row (`gap:4px`).
const GLANCE_GAP: f32 = 4.0;
const BAR_HEIGHT: f32 = 6.0;
/// `.t-cap.t-num`: the caption with tabular figures.
const CAP_NUM: TextSpec = TextSpec {
    face: Face::Tabular,
    ..typography::T_CAP
};
/// The glance row's volume letter: 13px, 600.
const VOLUME_NAME: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
const COLUMNS: [Col; 6] = [
    Col::AUTO,
    Col::AUTO,
    Col::AUTO.right(),
    Col::AUTO.right(),
    Col::AUTO.right(),
    Col::AUTO.width(Width::Percent(30.0)),
];
const APP_COLUMNS: [Col; 4] = [Col::AUTO, Col::AUTO, Col::AUTO, Col::AUTO];
/// The software table holds the snapshot's first applications (`s.items.slice`): five
/// of a destination's, fourteen of a source's.
const DESTINATION_APPS: usize = 5;
const SOURCE_APPS: usize = 14;

/// The page's view state: the open tab (`tab`). The mockup remounts the component on
/// every visit, so it starts over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetailsView {
    pub tab: usize,
}

/// Whether the device can take part in a migration (`noSrc`, `noDst`): not storage, and
/// online.
fn usable(d: &DeviceSummary) -> bool {
    d.role != DeviceRole::Storage && d.online
}

/// The snapshot badge (`snap`): `Stale` when the snapshot says so, else `Valid` when it
/// found applications, else `None`.
fn snapshot_look(d: &DeviceSummary, det: Option<&DeviceDetails>) -> (&'static str, Tone) {
    if d.snapshot.contains("stale") {
        ("Stale", Tone::Warn)
    } else if det.is_some_and(|det| det.apps > 0) {
        ("Valid", Tone::Ok)
    } else {
        ("None", Tone::Neutral)
    }
}

/// A volume's usage-bar tone: `err` past 85% used, `warn` past 70 (`k.bar`).
fn volume_tone(volume: &Volume) -> Tone {
    let pct = (volume.used_gb as f32 / volume.size_gb as f32) * 100.0;
    if pct > 85.0 {
        Tone::Err
    } else if pct > 70.0 {
        Tone::Warn
    } else {
        Tone::Neutral
    }
}

/// The software rows: the snapshot's applications (`apps`), or none for storage and
/// unscanned devices.
fn software<'a>(
    d: &DeviceSummary,
    det: Option<&DeviceDetails>,
    items: &'a [CatalogItem],
) -> Vec<&'a CatalogItem> {
    match det {
        Some(det) if d.role != DeviceRole::Storage && det.apps > 0 => {
            let n = if d.role == DeviceRole::Destination {
                DESTINATION_APPS
            } else {
                SOURCE_APPS
            };
            items.iter().take(n).collect()
        }
        _ => Vec::new(),
    }
}

fn support_label(support: Support) -> (&'static str, Tone) {
    match support {
        Support::Full => ("Supported", Tone::Ok),
        Support::Partial => ("Partial", Tone::Warn),
        Support::None => ("Unsupported", Tone::Err),
    }
}

pub fn show(ui: &mut Ui, view: &mut DetailsView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    // The device Details shows (`selDevice`); a removed selection falls back to the
    // first device.
    let d = ws
        .devices
        .iter()
        .find(|d| d.id == ws.selected_device)
        .or_else(|| ws.devices.first())
        .expect("the workspace always knows this computer");
    let det = device_details(ws, &d.id);
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let sub = format!("{} \u{b7} {}", d.role.label(), d.os);
    page_header_icon(
        ui,
        device_icon(d.kind),
        &d.name,
        &[Run::plain(&sub)],
        |ui| {
            // The Device select: every device by name, the shown one picked.
            let p = theme::palette(ui);
            let names: Vec<&str> = ws.devices.iter().map(|d| d.name.as_str()).collect();
            let mut picked = ws
                .devices
                .iter()
                .position(|d| d.id == ws.selected_device)
                .unwrap_or(0);
            // Edge sizes the select in whole pixels (174 for these names).
            let width = form::select_width(ui, &names).ceil();
            let label = typography::T_LABEL.galley(ui, "Device", p.text2, None);
            ui.allocate_ui_with_layout(
                vec2(label.size().x + 6.0 + width, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    text::text(ui, typography::T_LABEL, p.text2, "Device");
                    if form::select(
                        ui,
                        "device-details-picker",
                        "Device",
                        &mut picked,
                        &names,
                        Some(width),
                        true,
                    )
                    .changed()
                    {
                        intent = Some(Intent::SelectDevice(ws.devices[picked].id.clone()));
                    }
                },
            );
            if Button::new("Diagnostics")
                .icon(Icon::Activity, BUTTON_ICON)
                .show(ui)
                .clicked()
            {
                intent = Some(Intent::OpenDiagnostics(d.id.clone()));
            }
            if Button::new("Use as source")
                .enabled(usable(d))
                .show(ui)
                .clicked()
            {
                intent = Some(Intent::MigrateFrom(d.id.clone()));
            }
            if Button::new("Use as destination")
                .primary()
                .enabled(usable(d))
                .show(ui)
                .clicked()
            {
                intent = Some(Intent::MigrateTo(d.id.clone()));
            }
        },
    );
    status_row(ui, d);
    let tabs: Vec<Tab> = TABS.iter().map(|label| Tab::new(label)).collect();
    form::tabs(ui, &mut view.tab, &tabs);
    match view.tab {
        0 => overview(ui, d, det),
        1 => {
            facts_card(ui, "Hardware", |kv| {
                kv.text("Processor", hardware(det).0);
                kv.text("Memory", hardware(det).1);
                kv.text("Graphics", hardware(det).2);
                kv.text("Firmware", "UEFI, Secure Boot on");
                kv.text("TPM", "2.0 present");
            });
        }
        2 => {
            facts_card(ui, "Operating system", |kv| {
                kv.text("Edition", &d.os);
                kv.mono("Build", &d.build);
                kv.text("Install date", "14 Mar 2022");
                kv.text(
                    "Pending restart",
                    det.map_or("\u{2014}", |det| det.pending_restart.as_str()),
                );
                kv.text("Language", "English (US), Thai (Thailand)");
                kv.text("Time zone", "(UTC+07:00) Bangkok");
            });
        }
        3 => {
            volumes_card(ui, det);
        }
        4 => {
            software_card(ui, d, det, &ws.items);
        }
        5 => {
            facts_card(ui, "Network", |kv| {
                kv.text("Connection", &d.connection);
                kv.mono("Address", &d.address);
                kv.text("Link speed", "1 Gbps (full duplex)");
                kv.text("Latency", "2 ms (simulated)");
                kv.mono(
                    "Hardware address",
                    "\u{2022}\u{2022}:\u{2022}\u{2022}:\u{2022}\u{2022}:3F:A2:11",
                );
                kv.text(
                    "Firewall rule",
                    "MigrateX Agent: inbound allowed on private networks only",
                );
            });
        }
        _ => snapshot_card(ui, d, det, &mut intent),
    }
    intent
}

/// The device's facts as badges: its state, its connection and address, its trust, and
/// when it was last seen.
fn status_row(ui: &mut Ui, d: &DeviceSummary) {
    surface::wrap_row(ui, ROW_GAP, 4, |i, ui| match i {
        0 => {
            let p = theme::palette(ui);
            let (tone, label) = if d.online {
                (Tone::Ok, "Online")
            } else {
                (Tone::Err, "Offline")
            };
            badge::badge(ui, tone, Some(Lead::Dot(tone.solid(p))), label);
        }
        1 => {
            let parts = [d.connection.as_str(), "\u{b7}", d.address.as_str()];
            badge::badge_parts(ui, Tone::Neutral, &parts);
        }
        2 => {
            // The mockup pairs every device, so its badge always says Trusted; the app
            // shows a hand-added device as what it is.
            let (tone, label) = if d.trusted {
                (Tone::Ok, "Trusted")
            } else {
                (Tone::Neutral, "Not trusted")
            };
            badge::badge(ui, tone, Some(Lead::Icon(Icon::Shieldcheck, 12.0)), label);
        }
        _ => {
            let p = theme::palette(ui);
            let label = format!("Last seen {}", d.seen);
            text::text(ui, typography::T_CAP, p.text3, &label);
        }
    });
}

/// The processor, memory and graphics, `—` where nothing was detected.
fn hardware(det: Option<&DeviceDetails>) -> (&str, &str, &str) {
    det.map_or(("—", "—", "—"), |det| {
        (det.cpu.as_str(), det.ram.as_str(), det.gpu.as_str())
    })
}

/// The Overview: Identity and Storage at a glance, side by side or stacked (`.g2`).
fn overview(ui: &mut Ui, d: &DeviceSummary, det: Option<&DeviceDetails>) {
    surface::auto_fit(
        ui,
        "device-overview",
        2,
        320.0,
        OVERVIEW_GAP,
        |i, ui, height| {
            if i == 0 {
                facts_card(ui, "Identity", |kv| {
                    kv.text("Name", &d.name);
                    kv.text("Operating system", &d.os);
                    kv.mono("Build", &d.build);
                    kv.text("Agent", &d.agent);
                    kv.text(
                        "Applications",
                        &det.map_or_else(|| "—".to_owned(), |det| format!("{} detected", det.apps)),
                    );
                });
            } else {
                glance_card(ui, det, height);
            }
        },
    );
}

/// Storage at a glance: a caption row and a usage bar per volume.
fn glance_card(ui: &mut Ui, det: Option<&DeviceDetails>, row_height: Option<f32>) {
    surface::card(ui, |ui| {
        // `.g2` stretches its cards to the row.
        if let Some(h) = row_height {
            ui.set_min_height(h - 2.0 * CARD_BORDER);
        }
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Storage at a glance")
        });
        surface::card_body(ui, false, |ui| {
            let volumes = det.map(|det| det.volumes.as_slice()).unwrap_or(&[]);
            if volumes.is_empty() {
                let p = theme::palette(ui);
                text::text(
                    ui,
                    typography::T_SUB,
                    p.text2,
                    "No storage information yet.",
                );
                return;
            }
            ui.spacing_mut().item_spacing = vec2(0.0, COL_GAP);
            for volume in volumes {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, GLANCE_GAP);
                    surface::row(ui, 20.0, 8.0, |ui| {
                        let p = theme::palette(ui);
                        text::text(ui, VOLUME_NAME, p.text, &volume.label);
                        text::text(ui, typography::T_CAP, p.text3, &volume.kind);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let caption = format!("{} of {} GB", volume.used_gb, volume.size_gb);
                            text::text(ui, CAP_NUM, p.text3, &caption);
                        });
                    });
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), BAR_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            surface::bar(
                                ui,
                                (volume.used_gb as f32 / volume.size_gb as f32) * 100.0,
                                volume_tone(volume),
                                false,
                            );
                        },
                    );
                });
            }
        });
    });
}

/// A titled card of `kv` facts.
fn facts_card(ui: &mut Ui, title: &str, rows: impl FnOnce(&mut surface::Kv<'_>)) {
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, title));
        surface::card_body(ui, false, |ui| {
            surface::kv(ui, KV_LABEL, rows);
        });
    });
}

/// The volumes table.
fn volumes_card(ui: &mut Ui, det: Option<&DeviceDetails>) {
    let p = theme::palette(ui);
    let volumes: &[Volume] = det.map(|det| det.volumes.as_slice()).unwrap_or(&[]);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, "Volumes"));
        surface::card_body(ui, true, |ui| {
            Table::new(&COLUMNS, volumes.len()).show(
                ui,
                |ui, c| {
                    let label = ["Volume", "Type", "Size", "Used", "Free", "Usage"][c];
                    table::th(ui, label);
                },
                |ui, r, c| {
                    let volume = &volumes[r];
                    match c {
                        0 => table::td_mono(ui, &volume.label),
                        1 => table::td(ui, p.text, &volume.kind),
                        2 => table::td_num(ui, &format!("{} GB", volume.size_gb)),
                        3 => table::td_num(ui, &format!("{} GB", volume.used_gb)),
                        4 => table::td_num(ui, &format!("{} GB", volume.free_gb())),
                        _ => {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), BAR_HEIGHT),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    surface::bar(
                                        ui,
                                        (volume.used_gb as f32 / volume.size_gb as f32) * 100.0,
                                        volume_tone(volume),
                                        false,
                                    );
                                },
                            )
                            .response
                        }
                    };
                },
            );
        });
    });
}

/// The software inventory of the last snapshot, or its empty state.
fn software_card(
    ui: &mut Ui,
    d: &DeviceSummary,
    det: Option<&DeviceDetails>,
    items: &[CatalogItem],
) {
    let p = theme::palette(ui);
    let apps = software(d, det, items);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Software (from last snapshot)")
        });
        surface::card_body(ui, true, |ui| {
            Table::new(&APP_COLUMNS, apps.len()).show(
                ui,
                |ui, c| {
                    let label = ["Application", "Version", "Publisher", "Migration support"][c];
                    table::th(ui, label);
                },
                |ui, r, c| {
                    let item = apps[r];
                    match c {
                        0 => {
                            let g = typography::T_BODY13
                                .with_weight(500.0)
                                .galley(ui, &item.name, p.text, None);
                            let (rect, _) =
                                ui.allocate_exact_size(g.size(), eframe::egui::Sense::hover());
                            ui.painter().galley(rect.min, g, p.text);
                        }
                        1 => {
                            table::td(ui, p.text2, &item.version);
                        }
                        2 => {
                            table::td(ui, p.text2, &item.publisher);
                        }
                        _ => {
                            let (label, tone) = support_label(item.support);
                            table::td_badge(ui, tone, None, label);
                        }
                    }
                },
            );
            if apps.is_empty() {
                surface::empty_bare(ui, "No software inventory", |ui| {
                    text::text(
                        ui,
                        typography::T_SUB,
                        p.text2,
                        "Storage devices and unscanned PCs have no snapshot.",
                    );
                });
            }
        });
    });
}

/// The scan snapshot card: what the last scan made, and the way to a new one.
fn snapshot_card(
    ui: &mut Ui,
    d: &DeviceSummary,
    det: Option<&DeviceDetails>,
    intent: &mut Option<Intent>,
) {
    let (label, tone) = snapshot_look(d, det);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Scan snapshot");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge::badge(ui, tone, None, label);
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, COL_GAP);
            surface::kv(ui, KV_LABEL, |kv| {
                kv.mono("Snapshot", &d.snapshot);
                kv.text(
                    "Applications",
                    &det.map_or_else(|| "—".to_owned(), |det| det.apps.to_string()),
                );
                kv.text("Mode", "Read-only inventory");
            });
            surface::row(ui, 28.0, 8.0, |ui| {
                if Button::new("Open Application Scanner")
                    .small()
                    .enabled(usable(d))
                    .show(ui)
                    .clicked()
                {
                    *intent = Some(Intent::ScanSource(d.id.clone()));
                }
                let p = theme::palette(ui);
                text::text(
                    ui,
                    typography::T_CAP,
                    p.text3,
                    "Snapshots are never edited. A new scan creates a new snapshot.",
                );
            });
        });
    });
}

/// A `.kv` row whose value is `JetBrains Mono` (`class="t-mono"`).
impl surface::Kv<'_> {
    fn mono(&mut self, label: &str, value: &str) {
        self.row(label, |ui| {
            let p = theme::palette(ui);
            text::text(ui, table::T_MONO, p.text, value);
        });
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2};

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::texts;

    /// The 1152px page at the 1440 window (Edge: `board_probe.py DeviceDetails.dc.html
    /// 1176`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut DetailsView,
        ws: &WorkspaceState,
        width: f32,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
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

    fn texts_of(view: &mut DetailsView, ws: &WorkspaceState, width: f32) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, width);
        let (out, _) = run(&ctx, view, ws, width);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    // ---- behavior ----------------------------------------------------------

    /// Only an online PC can take part; storage and offline devices cannot
    /// (`noSrc`, `noDst`).
    #[test]
    fn only_online_pcs_are_usable() {
        let ws = ws();
        let state = ws.state();
        let by_name = |name: &str| {
            state
                .devices
                .iter()
                .find(|d| d.name == name)
                .expect("fixture device")
        };
        assert!(usable(by_name("WORKSTATION-OLD")));
        assert!(!usable(by_name("DEV-LAPTOP-2022")), "offline");
        assert!(!usable(by_name("NAS-DS920")), "storage");
    }

    /// The snapshot badge: stale over valid over none.
    #[test]
    fn the_snapshot_badge_reads_the_state() {
        let ws = ws();
        let state = ws.state();
        let by_id = |id: &str| {
            state
                .devices
                .iter()
                .find(|d| d.id == id)
                .expect("fixture device")
        };
        let det = |id: &str| device_details(state, id);
        assert_eq!(snapshot_look(by_id("d2"), det("d2")), ("Stale", Tone::Warn));
        assert_eq!(snapshot_look(by_id("d1"), det("d1")), ("Valid", Tone::Ok));
        assert_eq!(
            snapshot_look(by_id("d5"), det("d5")),
            ("None", Tone::Neutral)
        );
    }

    /// A volume's bar turns amber past 70% used and red past 85.
    #[test]
    fn volume_tones_follow_the_mockup() {
        let volume = |used: u64| Volume {
            label: "C:".into(),
            kind: "SSD".into(),
            size_gb: 100,
            used_gb: used,
        };
        assert_eq!(volume_tone(&volume(60)), Tone::Neutral);
        assert_eq!(volume_tone(&volume(71)), Tone::Warn);
        assert_eq!(volume_tone(&volume(86)), Tone::Err);
    }

    /// The software table holds the snapshot's first applications: five of a
    /// destination's, fourteen of a source's, none for storage or the unscanned.
    #[test]
    fn software_follows_the_mockups_slices() {
        let ws = ws();
        let state = ws.state();
        let by_id = |id: &str| {
            state
                .devices
                .iter()
                .find(|d| d.id == id)
                .expect("fixture device")
        };
        let det = |id: &str| device_details(state, id);
        assert_eq!(software(by_id("d1"), det("d1"), &state.items).len(), 14);
        assert_eq!(software(by_id("d3"), det("d3"), &state.items).len(), 5);
        assert!(software(by_id("d5"), det("d5"), &state.items).is_empty());
        // A device without details has no inventory.
        let mut no_det = by_id("d1").clone();
        no_det.id = "added".into();
        assert!(software(&no_det, None, &state.items).is_empty());
    }

    /// Support badges read the catalog's support levels.
    #[test]
    fn support_labels_match_the_mockup() {
        assert_eq!(support_label(Support::Full), ("Supported", Tone::Ok));
        assert_eq!(support_label(Support::Partial), ("Partial", Tone::Warn));
        assert_eq!(support_label(Support::None), ("Unsupported", Tone::Err));
    }

    // ---- rendering ---------------------------------------------------------

    /// The page draws the device: header with its tile and actions, the badge row, the
    /// tabs, and the Overview's two cards (`DeviceDetails.dc.html`).
    #[test]
    fn the_details_page_draws_the_device() {
        let ws = ws();
        let view = &mut DetailsView::default();
        let t = texts_of(view, ws.state(), PAGE);
        for label in [
            "WORKSTATION-OLD",
            "Source \u{b7} Windows 10 Pro 22H2",
            "Device",
            "Diagnostics",
            "Use as source",
            "Use as destination",
            "Online",
            "LAN",
            "192.168.1.24",
            "Trusted",
            "Last seen Now",
            "Overview",
            "Hardware",
            "Operating system",
            "Storage",
            "Software",
            "Network",
            "Snapshot",
            "Identity",
            "Storage at a glance",
            "142 detected",
            "318 of 512 GB",
            "C:",
            "SSD",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
    }

    /// The other tabs draw their cards: hardware, operating system, volumes, software,
    /// network, and the snapshot with its badge and scanner button.
    #[test]
    fn every_tab_draws_its_card() {
        let ws = ws();
        let state = ws.state();
        let cases: [(usize, &[&str]); 6] = [
            (
                1,
                &[
                    "Hardware",
                    "Processor",
                    "Intel Core i7-8700 (6C/12T)",
                    "Memory",
                    "16 GB DDR4",
                    "Graphics",
                    "NVIDIA GTX 1060 6 GB",
                    "Firmware",
                    "TPM",
                ],
            ),
            (
                2,
                &[
                    "Operating system",
                    "Edition",
                    "Install date",
                    "Yes (KB5034441)",
                    "Pending restart",
                ],
            ),
            (
                3,
                &[
                    "Volumes", "Volume", "Type", "Size", "Used", "Free", "Usage", "1000 GB",
                ],
            ),
            (
                4,
                &[
                    "Software (from last snapshot)",
                    "Application",
                    "Version",
                    "Publisher",
                    "Migration support",
                    "Supported",
                    "Partial",
                ],
            ),
            (
                5,
                &[
                    "Network",
                    "Link speed",
                    "1 Gbps (full duplex)",
                    "\u{2022}\u{2022}:\u{2022}\u{2022}:\u{2022}\u{2022}:3F:A2:11",
                ],
            ),
            (
                6,
                &[
                    "Scan snapshot",
                    "Valid",
                    "SNAP-0412 · today 13:48",
                    "Read-only inventory",
                    "Open Application Scanner",
                    "Snapshots are never edited. A new scan creates a new snapshot.",
                ],
            ),
        ];
        for (tab, labels) in cases {
            let view = &mut DetailsView { tab };
            let t = texts_of(view, state, PAGE);
            for label in labels {
                assert!(t.iter().any(|s| s == label), "tab {tab}: no {label:?}");
            }
        }
    }

    /// A storage device has no software inventory. Its scanner button still draws, but
    /// `usable` keeps it off (covered by `only_online_pcs_are_usable`).
    #[test]
    fn storage_has_no_inventory() {
        let mut ws = ws();
        ws.select_device("d5");
        let view = &mut DetailsView { tab: 4 };
        let t = texts_of(view, ws.state(), PAGE);
        assert!(t.iter().any(|s| s == "No software inventory"));
    }

    // ---- edge boxes --------------------------------------------------------

    /// Edge (`board_probe.py DeviceDetails.dc.html 1176`, `--replace "tab: 'overview'"`
    /// per tab): boxes to 0.1.
    #[test]
    fn device_details_matches_edge() {
        let ws = ws();
        let cases: [(usize, &[[f32; 4]]); 7] = [
            (
                0,
                &[
                    // The tile, the header's controls, the badge row.
                    [0.0, 5.0, 40.0, 40.0],
                    [580.31, 0.0, 174.0, 32.0],
                    [762.31, 0.0, 118.98, 32.0],
                    [889.30, 0.0, 114.17, 32.0],
                    [1011.47, 0.0, 140.53, 32.0],
                    [0.0, 70.0, 64.73, 20.0],
                    [72.73, 70.0, 120.66, 20.0],
                    [201.39, 70.0, 75.92, 20.0],
                    // Identity and the stretched glance card with its two bars.
                    [0.0, 166.0, 568.0, 226.0],
                    [584.0, 166.0, 568.0, 226.0],
                    [601.0, 241.0, 534.0, 6.0],
                    [601.0, 279.0, 534.0, 6.0],
                ],
            ),
            (1, &[[0.0, 166.0, 1152.0, 226.0]]),
            (2, &[[0.0, 166.0, 1152.0, 254.0]]),
            (
                3,
                &[
                    [0.0, 166.0, 1152.0, 154.0],
                    [818.0, 255.0, 321.0, 6.0],
                    [818.0, 296.0, 321.0, 6.0],
                ],
            ),
            (
                4,
                &[
                    [0.0, 166.0, 1152.0, 660.0],
                    [963.47, 249.0, 76.34, 20.0],
                    [963.47, 795.0, 76.34, 20.0],
                ],
            ),
            (5, &[[0.0, 166.0, 1152.0, 254.0]]),
            (
                6,
                &[
                    [0.0, 166.0, 1152.0, 206.0],
                    [1090.84, 181.0, 44.16, 20.0],
                    [17.0, 327.0, 184.34, 28.0],
                ],
            ),
        ];
        for (tab, boxes) in cases {
            let ctx = ctx();
            let view = &mut DetailsView { tab };
            run(&ctx, view, ws.state(), PAGE);
            let (out, _) = run(&ctx, view, ws.state(), PAGE);
            let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
            let painted = crate::ui::pages::test_support::rects(&s);
            for &want in boxes {
                let found = painted.iter().any(|r| {
                    let r = r.rect;
                    [r.min.x, r.min.y, r.width(), r.height()]
                        .iter()
                        .zip(want)
                        .all(|(a, e)| (a - e).abs() <= 0.1)
                });
                assert!(found, "tab {tab}: no rect {want:?}");
            }
        }
    }

    fn shapes_of(tab: usize, ws: &WorkspaceState) -> Vec<Shape> {
        let ctx = ctx();
        let view = &mut DetailsView { tab };
        run(&ctx, view, ws, PAGE);
        let (out, _) = run(&ctx, view, ws, PAGE);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge's text boxes, which the painted rects cannot show: the `.num` columns end
    /// 12 inside their cells, a `.t-mono` value is 12px, and the empty inventory sits
    /// under the table's header.
    #[test]
    fn device_details_text_matches_edge() {
        use crate::ui::pages::test_support::text;

        let mut ws = ws();
        let s = shapes_of(3, ws.state());
        for (label, right) in [
            ("Size", 458.69),
            ("512 GB", 458.69),
            ("Used", 626.33),
            ("318 GB", 626.33),
            ("Free", 794.0),
            ("194 GB", 794.0),
        ] {
            let at = text(&s, label).max.x;
            assert!(
                (at - right).abs() <= 0.1,
                "{label} ends at {at}, not {right}"
            );
        }
        let build = text(&shapes_of(0, ws.state()), "19045.4780").width();
        assert!((build - 72.0).abs() <= 0.1, "{build}");

        ws.select_device("d5");
        let s = shapes_of(4, ws.state());
        // `.empty b` at 278 under the 36.5px header, and the card 199 high.
        let title = text(&s, "No software inventory");
        // A centered galley is placed by its middle: 501.02 + 149.97 / 2.
        assert!((title.min.x - 576.0).abs() <= 0.5, "{title:?}");
        assert!((title.min.y - 278.0).abs() <= 0.5, "{title:?}");
        text(&s, "Migration support");
        assert!(
            crate::ui::pages::test_support::rects(&s)
                .iter()
                .any(|r| (r.rect.min.y - 166.0).abs() <= 0.1
                    && (r.rect.height() - 199.0).abs() <= 0.1),
            "no 199px card"
        );
    }
}
