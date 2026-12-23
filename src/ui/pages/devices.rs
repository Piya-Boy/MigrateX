//! Device Manager (`Devices.dc.html`): every device this PC knows, searched and filtered
//! by role, as a table or as cards, with connect, diagnostics and remove-trust actions
//! and the Add device form.

use eframe::egui::{Align, Id, Layout, Rect, Ui, UiBuilder, Vec2, vec2};

use crate::application::services::device_registry::parse_manual_address;
use crate::application::services::workspace::{
    DeviceRole, DeviceSummary, NewDevice, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::form::{self, Input, Item};
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{DOT, overlay, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Confirmation, Intent, device_icon, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::PAGE_GAP;
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Device Manager";
const SUBTITLE: &str = "PCs and storage MigrateX knows about. Only trusted devices can take \
     part in a migration.";
/// The role filters and the roles they keep (`filters`; `All` keeps everything).
const FILTERS: [&str; 4] = ["All", "Source", "Destination", "Storage"];
const FILTER_ROLES: [DeviceRole; 3] = [
    DeviceRole::Source,
    DeviceRole::Destination,
    DeviceRole::Storage,
];
/// `.search` in the toolbar: 260px wide.
const SEARCH_WIDTH: f32 = 260.0;
/// `.row.wrap` in the toolbar: 8px, the chips 6 apart (`shared.css`).
const TOOLBAR_GAP: f32 = 8.0;
const CHIP_GAP: f32 = 6.0;
const BUTTON_ICON: f32 = 14.0;
const TILE: f32 = 28.0;
const TILE_ICON: f32 = 15.0;
const ICON: f32 = 15.0;
/// A `.btn-s` sits 5px under the top of a 32px icon button on the same line (baseline
/// alignment), so the line is 33px high.
const BTN_DROP: f32 = 5.0;
const ACTIONS_LINE: f32 = 33.0;
/// A cell's 13px text line.
const CELL_LINE: f32 = 20.0;
/// The status dot and its label, 6 apart (`gap:6px`).
const DOT_GAP: f32 = 6.0;
const DEVICE_GAP: f32 = 10.0;
/// `.g3`: `repeat(auto-fit,minmax(260px,1fr))`, 16px apart.
const CARD_MIN: f32 = 260.0;
const CARD_GAP: f32 = 16.0;
/// The card's `.col` children, 10 apart.
const CARD_BODY_GAP: f32 = 10.0;
const CARD_ICO: f32 = 32.0;
const CARD_BORDER: f32 = 1.0;
const CARD_ICON: f32 = 16.0;
/// The card's `.kv`: `grid-template-columns:90px minmax(0,1fr)`.
const KV_LABEL: f32 = 90.0;
const COLUMNS: [Col; 8] = [
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO.right(),
];
/// The card's name: 14px, 600.
const CARD_NAME: TextSpec = TextSpec::new(14.0, 20.0, 600.0);

/// The Add device form's connections and roles (`add.setConn`, `add.setRole`).
const CONNECTIONS: [&str; 4] = ["LAN", "Wi-Fi", "Direct", "Network Drive"];
const ROLE_OPTIONS: [&str; 2] = ["Source (read from)", "Destination (restore to)"];

/// The Add device callout. The mockup adds the device trusted and says the prototype
/// skips pairing; the app adds it untrusted (`SECURITY.md` §5.2), so the sentence says
/// what pairing still owes instead.
const ADD_NOTE: &str = "The device is added without trust. It can take part in a migration \
     after a pairing code matches on both PCs.";

/// The toolbar's view switch (`seg`).
const VIEWS: [Item<'static>; 2] = [
    Item::new("Table").icon(Icon::List),
    Item::new("Cards").icon(Icon::Grid),
];

/// The page's view state (`Devices` component state). The mockup remounts the component
/// on every visit, so all of it starts over; `pages::show` resets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevicesView {
    /// The search text (`q`).
    pub query: String,
    /// The role filter: 0 `All`, then Source, Destination, Storage (`role`).
    pub filter: usize,
    /// Cards instead of the table (`view`).
    pub cards: bool,
    /// What the table sorts by: 0 device, 1 status; 1 ascending, -1 descending
    /// (`key`, `dir`).
    pub sort_key: usize,
    pub sort_dir: i32,
    /// The Add device form (`add`, `nm`, `ip`, `conn`, `arole`). Closing it keeps what
    /// was typed, as the mockup's state does.
    pub add_open: bool,
    pub add_name: String,
    pub add_address: String,
    pub add_connection: usize,
    pub add_role: usize,
}

impl Default for DevicesView {
    fn default() -> Self {
        Self {
            query: String::new(),
            filter: 0,
            cards: false,
            sort_key: 0,
            sort_dir: 1,
            add_open: false,
            add_name: String::new(),
            add_address: String::new(),
            add_connection: 0,
            add_role: 0,
        }
    }
}

fn status_label(online: bool) -> &'static str {
    if online { "Online" } else { "Offline" }
}

fn status_tone(online: bool) -> Tone {
    if online { Tone::Ok } else { Tone::Err }
}

const NO_CONNECTION: &str = "Connecting to a device is not available yet.";

/// The table's Connect / Disconnect label (`toggleLabel`).
fn toggle_label(online: bool) -> &'static str {
    if online { "Disconnect" } else { "Connect" }
}

/// The address field's rule: an IPv4 address another device can have (`ipOk` plus the
/// registry's refusals: loopback, broadcast, multicast).
fn address_ok(text: &str) -> bool {
    parse_manual_address(text.trim()).is_ok()
}

/// The devices the search and role filter keep, in the sorted order (`rows`). The search
/// matches a device's name or address, case ignored; names compare case ignored too, as
/// `localeCompare` does for these.
fn rows<'a>(view: &DevicesView, ws: &'a WorkspaceState) -> Vec<&'a DeviceSummary> {
    let q = view.query.trim().to_lowercase();
    let mut list: Vec<&DeviceSummary> = ws
        .devices
        .iter()
        .filter(|d| {
            let role_ok = view.filter == 0 || FILTER_ROLES.get(view.filter - 1) == Some(&d.role);
            let q_ok = q.is_empty()
                || format!("{} {}", d.name, d.address)
                    .to_lowercase()
                    .contains(&q);
            role_ok && q_ok
        })
        .collect();
    list.sort_by(|a, b| {
        let order = match view.sort_key {
            1 => status_label(a.online).cmp(status_label(b.online)),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        if view.sort_dir == 1 {
            order
        } else {
            order.reverse()
        }
    });
    list
}

/// The sorted column's arrow: up ascending, down descending, a dash elsewhere (`ar`).
fn sort_icon(view: &DevicesView, key: usize) -> Icon {
    if view.sort_key != key {
        Icon::Minus
    } else if view.sort_dir == 1 {
        Icon::ArrowU
    } else {
        Icon::ArrowD
    }
}

/// `sortName` / `sortStatus`: flip the sorted column's direction, or start ascending.
fn sort_by(view: &DevicesView, key: usize) -> (usize, i32) {
    if view.sort_key == key {
        (key, -view.sort_dir)
    } else {
        (key, 1)
    }
}

pub fn show(ui: &mut Ui, view: &mut DevicesView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        if Button::new("Discover")
            .icon(Icon::Radio, BUTTON_ICON)
            .show(ui)
            .clicked()
        {
            intent = Some(Intent::Go(Route::new(Page::Devices, "discovery")));
        }
        if Button::new("Add device")
            .icon(Icon::Plus, BUTTON_ICON)
            .primary()
            .show(ui)
            .clicked()
        {
            view.add_open = true;
        }
    });
    toolbar(ui, view, ws);
    let list = rows(view, ws);
    if view.cards {
        if let Some(next) = cards(ui, view, &list, ws.simulated) {
            intent = Some(next);
        }
    } else if let Some(next) = table_card(ui, view, &list, ws.simulated) {
        intent = Some(next);
    }
    if let Some(next) = add_modal(ui, view) {
        intent = Some(next);
    }
    intent
}

/// The search, the role chips, then the table / cards switch past a `.sp`.
fn toolbar(ui: &mut Ui, view: &mut DevicesView, ws: &WorkspaceState) {
    surface::wrap_row_with(ui, TOOLBAR_GAP, 4, Some(2), |i, ui| match i {
        0 => {
            Input::new(&mut view.query, "Search devices")
                .placeholder("Search name or address")
                .width(SEARCH_WIDTH)
                .search()
                .show(ui);
        }
        1 => {
            ui.spacing_mut().item_spacing.x = CHIP_GAP;
            for (i, label) in FILTERS.iter().enumerate() {
                let n = match i {
                    0 => ws.devices.len(),
                    n => ws
                        .devices
                        .iter()
                        .filter(|d| d.role == FILTER_ROLES[n - 1])
                        .count(),
                };
                if badge::chip_tally(ui, label, &n.to_string(), view.filter == i).clicked() {
                    view.filter = i;
                }
            }
        }
        2 => {}
        _ => {
            let mut picked = usize::from(view.cards);
            if form::seg(ui, &mut picked, &VIEWS).changed() {
                view.cards = picked == 1;
            }
        }
    });
}

/// A `.btn-s.btn-g`, dropped to the baseline it shares with the icon buttons.
fn small_ghost(ui: &mut Ui, label: &str) -> eframe::egui::Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(BTN_DROP);
        Button::new(label).small().kind(Kind::Ghost).show(ui)
    })
    .inner
}

/// The table of devices, with the empty state under it when none match.
fn table_card(
    ui: &mut Ui,
    view: &mut DevicesView,
    list: &[&DeviceSummary],
    simulated: bool,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    let mut sorted = None;
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        Table::new(&COLUMNS, list.len()).show(
            ui,
            |ui, c| match c {
                0 => {
                    if table::th_sort(ui, "Device", Some(sort_icon(view, 0))).clicked() {
                        sorted = Some(sort_by(view, 0));
                    }
                }
                4 => {
                    if table::th_sort(ui, "Status", Some(sort_icon(view, 1))).clicked() {
                        sorted = Some(sort_by(view, 1));
                    }
                }
                1 => {
                    table::th(ui, "Role");
                }
                2 => {
                    table::th(ui, "Connection");
                }
                3 => {
                    table::th(ui, "Address");
                }
                5 => {
                    table::th(ui, "Agent");
                }
                6 => {
                    table::th(ui, "Last seen");
                }
                _ => {}
            },
            |ui, r, c| {
                let d = list[r];
                match c {
                    0 => {
                        // `.row` centers the tile on the name and caption,
                        // however many lines they wrap to: they go first.
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let start = ui.cursor().min;
                            ui.add_space(TILE + DEVICE_GAP);
                            let column = ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                if table::row_button(ui, &d.name, 13.0, 600.0).clicked() {
                                    intent = Some(Intent::OpenDevice(d.id.clone()));
                                }
                                text::text(ui, typography::T_CAP, p.text3, &d.os);
                            });
                            let height = column.response.rect.height();
                            let tile = Rect::from_min_size(
                                start + vec2(0.0, (height - TILE) / 2.0),
                                Vec2::splat(TILE),
                            );
                            let mut child = ui.new_child(UiBuilder::new().max_rect(tile));
                            surface::ico(
                                &mut child,
                                Tone::Neutral,
                                device_icon(d.kind),
                                TILE,
                                TILE_ICON,
                            );
                        });
                    }
                    1 => {
                        table::td(ui, p.text, d.role.label());
                    }
                    2 => {
                        table::td_badge(ui, Tone::Neutral, None, &d.connection);
                    }
                    3 => {
                        table::td_mono(ui, &d.address);
                    }
                    4 => {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), CELL_LINE),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = DOT_GAP;
                                badge::dot(ui, status_tone(d.online));
                                text::text(
                                    ui,
                                    typography::T_BODY13,
                                    p.text,
                                    status_label(d.online),
                                );
                            },
                        );
                    }
                    5 => {
                        table::td(ui, p.text2, &d.agent);
                    }
                    6 => {
                        table::td(ui, p.text2, &d.seen);
                    }
                    _ => {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), ACTIONS_LINE),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                let toggle = ui
                                    .add_enabled_ui(simulated, |ui| {
                                        small_ghost(ui, toggle_label(d.online))
                                    })
                                    .inner
                                    .on_disabled_hover_text(NO_CONNECTION);
                                if toggle.clicked() {
                                    intent = Some(Intent::ToggleDevice(d.id.clone()));
                                }
                                if button::named_icon_button(
                                    ui,
                                    Icon::Activity,
                                    ICON,
                                    &format!("Diagnostics for {}", d.name),
                                    "Diagnostics",
                                )
                                .clicked()
                                {
                                    intent = Some(Intent::OpenDiagnostics(d.id.clone()));
                                }
                                if button::named_icon_button(
                                    ui,
                                    Icon::Trash,
                                    ICON,
                                    &format!("Remove trust for {}", d.name),
                                    "Remove trust",
                                )
                                .clicked()
                                {
                                    intent = Some(Intent::Confirm(Confirmation::RemoveTrust(
                                        d.id.clone(),
                                    )));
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
                Icon::Devices,
                Tone::Neutral,
                "No devices match",
                "Clear the filters or discover devices on your network.",
                |ui| {
                    if Button::new("Clear filters").small().show(ui).clicked() {
                        view.query.clear();
                        view.filter = 0;
                    }
                },
            );
        }
    });
    if let Some((key, dir)) = sorted {
        view.sort_key = key;
        view.sort_dir = dir;
    }
    intent
}

/// The devices as cards in a `.g3` grid.
fn cards(
    ui: &mut Ui,
    view: &mut DevicesView,
    list: &[&DeviceSummary],
    simulated: bool,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    if list.is_empty() {
        surface::card(ui, |ui| {
            surface::empty_bare(ui, "No devices match", |ui| {
                if Button::new("Clear filters").small().show(ui).clicked() {
                    view.query.clear();
                    view.filter = 0;
                }
            });
        });
        return None;
    }
    surface::auto_fit(
        ui,
        "device-cards",
        list.len(),
        CARD_MIN,
        CARD_GAP,
        |i, ui, row_height| {
            let d = list[i];
            surface::card(ui, |ui| {
                // A grid row is as tall as its tallest card.
                if let Some(h) = row_height {
                    ui.set_min_height(h - 2.0 * CARD_BORDER);
                }
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, CARD_BODY_GAP);
                    // `.col.grow`: what the tile and the status leave; its text wraps.
                    let status = status_label(d.online);
                    let status_width =
                        typography::T_CAP.galley(ui, status, p.text, None).size().x + DOT + DOT_GAP;
                    let name_width =
                        ui.available_width() - CARD_ICO - status_width - 2.0 * DEVICE_GAP;
                    let sub = format!("{} \u{b7} {}", d.role.label(), d.os);
                    let height = CARD_NAME
                        .galley(ui, &d.name, p.text, Some(name_width))
                        .size()
                        .y
                        + typography::T_CAP
                            .galley(ui, &sub, p.text3, Some(name_width))
                            .size()
                            .y;
                    surface::row(ui, height.max(CARD_ICO), DEVICE_GAP, |ui| {
                        surface::ico(ui, Tone::Neutral, device_icon(d.kind), CARD_ICO, CARD_ICON);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            ui.set_width(name_width);
                            text::text(ui, CARD_NAME, p.text, &d.name);
                            text::text(ui, typography::T_CAP, p.text3, &sub);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = DOT_GAP;
                            badge::dot(ui, status_tone(d.online));
                            text::text(ui, typography::T_CAP, p.text, status);
                        });
                    });
                    surface::kv(ui, KV_LABEL, |kv| {
                        kv.row("Connection", |ui| {
                            let line = format!("{} \u{b7} ", d.connection);
                            let runs = [Run::plain(&line), Run::mono(&d.address)];
                            text::rich(ui, typography::T_BODY13, p.text, &runs);
                        });
                        kv.text("Agent", &d.agent);
                        kv.text("Last seen", &d.seen);
                    });
                    surface::row(ui, CARD_ICO, 8.0, |ui| {
                        if Button::new("Details").small().show(ui).clicked() {
                            intent = Some(Intent::OpenDevice(d.id.clone()));
                        }
                        let toggle = ui
                            .add_enabled_ui(simulated, |ui| {
                                Button::new(toggle_label(d.online)).small().show(ui)
                            })
                            .inner
                            .on_disabled_hover_text(NO_CONNECTION);
                        if toggle.clicked() {
                            intent = Some(Intent::ToggleDevice(d.id.clone()));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button::named_icon_button(
                                ui,
                                Icon::Trash,
                                ICON,
                                &format!("Remove trust for {}", d.name),
                                "Remove trust",
                            )
                            .clicked()
                            {
                                intent =
                                    Some(Intent::Confirm(Confirmation::RemoveTrust(d.id.clone())));
                            }
                        });
                    });
                });
            });
        },
    );
    intent
}

/// `.help`: 12/16 `text3`, `err` when it reports a problem.
fn help(ui: &mut Ui, text: &str, error: bool) {
    let p = theme::palette(ui);
    let color = if error { p.err } else { p.text3 };
    text::text(ui, typography::T_CAP, color, text);
}

/// The Add device form over a scrim (`add`). Its Add device button waits for a name and
/// a valid address; saving asks the shell to add the device and clears the two fields,
/// keeping the connection and the role as the mockup's state does.
fn add_modal(ui: &mut Ui, view: &mut DevicesView) -> Option<Intent> {
    if !view.add_open {
        return None;
    }
    let ip_ok = address_ok(&view.add_address);
    let ip_bad = !view.add_address.trim().is_empty() && !ip_ok;
    let enabled = !view.add_name.trim().is_empty() && ip_ok;
    let mut close = false;
    let mut save = false;
    let response = overlay::modal(ui.ctx(), Id::unique("devices-add"), false, |ui| {
        overlay::modal_header(ui, Tone::Neutral, Icon::Plus, "Add device manually");
        overlay::modal_body(ui, |ui| {
            form::field_on(ui, 19.0, &[Run::plain("Device name")], |ui| {
                Input::new(&mut view.add_name, "Device name")
                    .placeholder("e.g. OFFICE-PC-07")
                    .width(ui.available_width())
                    .show(ui);
            });
            surface::columns(ui, 2, 12.0, |i, ui| match i {
                0 => {
                    form::field_on(ui, 19.0, &[Run::plain("Address")], |ui| {
                        Input::new(&mut view.add_address, "Address")
                            .placeholder("192.168.1.50")
                            .width(ui.available_width())
                            .error(ip_bad)
                            .show(ui);
                        if ip_bad {
                            help(ui, "Enter a valid IPv4 address.", true);
                        } else {
                            // The empty `.help` span: no height, but its field gap.
                            ui.allocate_space(Vec2::ZERO);
                        }
                    });
                }
                _ => {
                    form::field_on(ui, 19.0, &[Run::plain("Connection")], |ui| {
                        form::select(
                            ui,
                            "devices-add-conn",
                            "Connection",
                            &mut view.add_connection,
                            &CONNECTIONS,
                            None,
                            true,
                        );
                    });
                }
            });
            form::field_on(ui, 19.0, &[Run::plain("Role")], |ui| {
                form::select(
                    ui,
                    "devices-add-role",
                    "Role",
                    &mut view.add_role,
                    &ROLE_OPTIONS,
                    None,
                    true,
                );
            });
            surface::callout(ui, Tone::Info, Icon::Info, |ui| {
                surface::callout_text(ui, &[Run::plain(ADD_NOTE)]);
            });
        });
        overlay::modal_footer(ui, |ui| {
            if Button::new("Cancel").show(ui).clicked() {
                close = true;
            }
            if Button::new("Add device")
                .primary()
                .enabled(enabled)
                .show(ui)
                .clicked()
            {
                save = true;
            }
        });
    });
    if close || response.should_close() {
        view.add_open = false;
    }
    if save {
        let entry = NewDevice {
            name: view.add_name.trim().to_owned(),
            address: view.add_address.trim().to_owned(),
            connection: CONNECTIONS[view.add_connection].to_owned(),
            role: if view.add_role == 1 {
                DeviceRole::Destination
            } else {
                DeviceRole::Source
            },
        };
        view.add_open = false;
        view.add_name.clear();
        view.add_address.clear();
        return Some(Intent::AddDevice(entry));
    }
    None
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2};

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (Edge: `board_probe.py Devices.dc.html 1464`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut DevicesView,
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

    fn texts_of(view: &mut DevicesView, ws: &WorkspaceState, width: f32) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, width, vec![]);
        let (out, _) = run(&ctx, view, ws, width, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut DevicesView, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, width, vec![]);
        let (out, _) = run(&ctx, view, ws, width, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The default fixture: six devices, d2 offline.
    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    fn press(at: eframe::egui::Pos2) -> [Vec<eframe::egui::Event>; 3] {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [
            vec![Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ]
    }

    /// Clicks `at` on a settled page of `view`, and returns what the click asked for.
    fn click(
        view: &mut DevicesView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
        let ctx = ctx();
        run(&ctx, view, ws, PAGE, vec![]);
        run(&ctx, view, ws, PAGE, vec![]);
        let [a, b, c] = press(at);
        run(&ctx, view, ws, PAGE, a);
        run(&ctx, view, ws, PAGE, b);
        run(&ctx, view, ws, PAGE, c).1
    }

    /// The 32px buttons of the header row, left to right.
    fn header_buttons(view: &mut DevicesView, ws: &WorkspaceState) -> Vec<Rect> {
        let mut rs: Vec<Rect> = rects(&shapes(view, ws, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() < 40.0)
            .collect();
        rs.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        rs.dedup();
        rs
    }

    // ---- edge boxes --------------------------------------------------------

    /// `rect` is painted, to 0.1 (glyph widths drift up to 0.04 a column).
    fn has(shapes: &[Shape], rect: [f32; 4]) -> bool {
        crate::ui::pages::test_support::rects(shapes)
            .into_iter()
            .any(|r| {
                let r = r.rect;
                [r.min.x, r.min.y, r.width(), r.height()]
                    .iter()
                    .zip(rect)
                    .all(|(a, e)| (a - e).abs() <= 0.1)
            })
    }

    fn assert_has(shapes: &[Shape], rects: &[[f32; 4]]) {
        for &rect in rects {
            assert!(has(shapes, rect), "no rect {rect:?}");
        }
    }

    /// Edge on the table view (`board_probe.py Devices.dc.html 1176`): the header's
    /// buttons, the toolbar row, the table card and the first and last rows.
    #[test]
    fn devices_table_matches_edge() {
        let ws = ws();
        let s = shapes(&mut DevicesView::default(), ws.state(), PAGE);
        assert_has(
            &s,
            &[
                [927.38, 0.0, 100.66, 32.0],
                [1036.03, 0.0, 115.97, 32.0],
                [0.0, 74.0, 260.0, 32.0],
                [268.0, 77.0, 49.98, 26.0],
                [1000.83, 74.0, 151.17, 32.0],
                [1003.83, 77.0, 70.27, 26.0],
                [1076.09, 77.0, 72.91, 26.0],
                [0.0, 126.0, 1152.0, 381.0],
                // Row 1: the tile, the Connection badge, Connect and the two icons.
                [13.0, 179.0, 28.0, 28.0],
                [325.95, 183.5, 46.70, 20.0],
                [1000.41, 181.5, 74.59, 28.0],
                [1075.0, 176.5, 32.0, 32.0],
                [1107.0, 176.5, 32.0, 32.0],
                // Row 6.
                [13.0, 464.0, 28.0, 28.0],
                [325.95, 468.5, 40.38, 20.0],
                [982.78, 466.5, 92.22, 28.0],
            ],
        );
        // Column starts: the cell's left edge plus its 12px padding.
        for (label, x) in [
            ("Role", 226.11),
            ("Connection", 325.95),
            ("Address", 457.11),
            ("Status", 575.53),
            ("Agent", 660.81),
            ("Last seen", 838.38),
        ] {
            let at = crate::ui::pages::test_support::text(&s, label).min.x;
            assert!((at - x).abs() <= 0.1, "{label} at {at}, not {x}");
        }
    }

    /// Edge on the cards view (the same probe with `--replace "view: 'table'"
    /// "view: 'cards'"`): four across, a row as tall as its tallest card, the header
    /// and the connection line wrapping.
    #[test]
    fn devices_cards_match_edge() {
        let ws = ws();
        let view = &mut DevicesView {
            cards: true,
            ..DevicesView::default()
        };
        let s = shapes(view, ws.state(), PAGE);
        assert_has(
            &s,
            &[
                [0.0, 126.0, 276.0, 261.0],
                [292.0, 126.0, 276.0, 261.0],
                [584.0, 126.0, 276.0, 261.0],
                [876.0, 126.0, 276.0, 261.0],
                [0.0, 403.0, 276.0, 281.0],
                [292.0, 403.0, 276.0, 281.0],
                // Tiles center on a header of one (36px) or two wrapped lines.
                [17.0, 153.0, 32.0, 32.0],
                [601.0, 145.0, 32.0, 32.0],
                [17.0, 440.0, 32.0, 32.0],
                // Footers follow each card's own content.
                [17.0, 320.0, 64.45, 28.0],
                [309.0, 340.0, 64.45, 28.0],
                [601.0, 325.0, 64.45, 28.0],
                [227.0, 318.0, 32.0, 32.0],
                [1103.0, 318.0, 32.0, 32.0],
                [17.0, 637.0, 64.45, 28.0],
                [309.0, 597.0, 64.45, 28.0],
            ],
        );
    }

    /// Edge with the form open (`--replace "add: false" "add: true" --root body`): the
    /// 480x410 card and its controls, from the card's corner. The scrim centres it in
    /// the window, so the corner itself follows the window.
    #[test]
    fn devices_add_modal_matches_edge() {
        let ws = ws();
        let view = &mut DevicesView {
            add_open: true,
            ..DevicesView::default()
        };
        let s = shapes(view, ws.state(), PAGE);
        let all = rects(&s);
        let card = all
            .iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 480.0).abs() <= 0.1 && (r.height() - 410.0).abs() <= 0.1)
            // The card's shadow is the same size, 12px lower.
            .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
            .expect("no 480x410 card");
        for [x, y, w, h] in [
            [21.0, 86.0, 438.0, 32.0],
            [21.0, 155.0, 213.0, 32.0],
            [246.0, 155.0, 213.0, 32.0],
            [21.0, 230.0, 438.0, 32.0],
            [21.0, 274.0, 438.0, 62.0],
            [285.88, 365.0, 69.16, 32.0],
            [363.03, 365.0, 95.97, 32.0],
        ] {
            assert_has(&s, &[[card.min.x + x, card.min.y + y, w, h]]);
        }
    }

    /// Edge at the narrow page (the same probe at width 696): the header's buttons
    /// and the view switch each take a line of their own, and rows grow as cells wrap.
    #[test]
    fn devices_narrow_table_matches_edge() {
        let ws = ws();
        let s = shapes(&mut DevicesView::default(), ws.state(), 672.0);
        assert_has(
            &s,
            &[
                [0.0, 70.0, 100.66, 32.0],
                [108.66, 70.0, 115.97, 32.0],
                [0.0, 122.0, 260.0, 32.0],
                [268.0, 125.0, 49.98, 26.0],
                [518.31, 125.0, 82.61, 26.0],
                [0.0, 162.0, 151.17, 32.0],
                [0.0, 214.0, 672.0, 541.0],
                // Each tile centers on its wrapped name and caption.
                [13.0, 285.0, 28.0, 28.0],
                [13.0, 368.0, 28.0, 28.0],
                [13.0, 443.0, 28.0, 28.0],
                [13.0, 518.0, 28.0, 28.0],
                [13.0, 601.0, 28.0, 28.0],
                [13.0, 694.0, 28.0, 28.0],
                // The Connection badges; the row actions are scrolled out of the card.
                [270.86, 289.5, 46.70, 20.0],
                [270.86, 372.5, 98.28, 20.0],
                [270.86, 698.5, 40.38, 20.0],
            ],
        );
    }

    /// Edge at the narrow page, cards view: two across.
    #[test]
    fn devices_narrow_cards_match_edge() {
        let ws = ws();
        let view = &mut DevicesView {
            cards: true,
            ..DevicesView::default()
        };
        let s = shapes(view, ws.state(), 672.0);
        assert_has(
            &s,
            &[
                [0.0, 214.0, 328.0, 225.0],
                [344.0, 214.0, 328.0, 225.0],
                [0.0, 455.0, 328.0, 241.0],
                [344.0, 455.0, 328.0, 241.0],
                [0.0, 712.0, 328.0, 241.0],
                [344.0, 712.0, 328.0, 241.0],
                [17.0, 233.0, 32.0, 32.0],
                [361.0, 482.0, 32.0, 32.0],
                [361.0, 731.0, 32.0, 32.0],
                [17.0, 392.0, 64.45, 28.0],
                [361.0, 649.0, 64.45, 28.0],
                [433.45, 890.0, 92.22, 28.0],
            ],
        );
    }

    /// The boxes above are Light's: Dark paints the same ones, so they hold there too.
    #[test]
    fn devices_paint_the_same_boxes_in_dark() {
        let ws = ws();
        let boxes = |theme, cards, add_open, width| {
            let view = &mut DevicesView {
                cards,
                add_open,
                ..DevicesView::default()
            };
            let ctx = Context::default();
            crate::ui::theme::install(&ctx, theme);
            run(&ctx, view, ws.state(), width, vec![]);
            let (out, _) = run(&ctx, view, ws.state(), width, vec![]);
            let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
            // Without the card shadows, which only Light paints.
            let boxes: Vec<Rect> = rects(&shapes)
                .into_iter()
                .filter(|r| r.blur_width == 0.0)
                .map(|r| r.rect)
                .collect();
            boxes
        };
        for (cards, add_open, width) in [
            (false, false, PAGE),
            (true, false, PAGE),
            (false, true, PAGE),
            (false, false, 672.0),
            (true, false, 672.0),
        ] {
            assert_eq!(
                boxes(ThemePreference::Dark, cards, add_open, width),
                boxes(ThemePreference::Light, cards, add_open, width),
                "cards {cards}, add {add_open}, width {width}"
            );
        }
    }

    // ---- behavior ----------------------------------------------------------

    /// `rows`: the search matches a name or an address, case ignored; the role chips
    /// keep their role; together they narrow further.
    #[test]
    fn search_and_role_filter_narrow_the_list() {
        let ws = ws();
        let mut view = DevicesView::default();
        assert_eq!(rows(&view, ws.state()).len(), 6);
        view.query = "workstation".into();
        assert_eq!(rows(&view, ws.state()).len(), 2);
        view.query = "192.168.1.5".into();
        let list = rows(&view, ws.state());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "NAS-DS920");
        view.query.clear();
        view.filter = 3;
        let list = rows(&view, ws.state());
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|d| d.role == DeviceRole::Storage));
        view.query = "nas".into();
        assert_eq!(rows(&view, ws.state()).len(), 1);
    }

    /// The table sorts by name, then by status: ascending puts the offline laptop
    /// first (`Offline` < `Online`), and flipping the direction reverses the order.
    #[test]
    fn sorting_follows_the_mockup() {
        let ws = ws();
        let mut view = DevicesView::default();
        let names: Vec<&str> = rows(&view, ws.state())
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "DEV-LAPTOP-2022",
                "NAS-DS920",
                "SAMSUNG-T7 (E:)",
                "STUDIO-PC",
                "WORKSTATION-NEW",
                "WORKSTATION-OLD"
            ]
        );
        view.sort_key = 1;
        view.sort_dir = 1;
        let statuses: Vec<bool> = rows(&view, ws.state()).iter().map(|d| d.online).collect();
        assert_eq!(statuses, [false, true, true, true, true, true]);
        view.sort_dir = -1;
        assert!(rows(&view, ws.state())[0].online);
        // `sortName` on the status column starts over ascending; switching the key
        // back starts ascending again, as the mockup's `dir: 1` default does.
        assert_eq!(sort_by(&view, 1), (1, 1));
        assert_eq!(sort_by(&view, 0), (0, 1));
    }

    /// The header's arrow: the sorted column shows its direction, the others a dash.
    #[test]
    fn sort_icons_match_the_mockup() {
        let view = DevicesView::default();
        assert_eq!(sort_icon(&view, 0), Icon::ArrowU);
        assert_eq!(sort_icon(&view, 1), Icon::Minus);
        let mut desc = view.clone();
        desc.sort_key = 1;
        desc.sort_dir = -1;
        assert_eq!(sort_icon(&desc, 1), Icon::ArrowD);
        assert_eq!(sort_icon(&desc, 0), Icon::Minus);
    }

    /// Connect / Disconnect reads the device's state.
    /// Nothing connects to a real device yet: the button says so and asks nothing.
    #[test]
    fn a_real_workspace_offers_no_connection() {
        let mut real = ws().state().clone();
        real.simulated = false;
        for cards in [false, true] {
            let view = &mut DevicesView {
                cards,
                ..Default::default()
            };
            let at = texts(&shapes(view, &real, PAGE))
                .into_iter()
                .find(|t| t.0 == "Connect")
                .expect("button")
                .1
                .center();
            assert_eq!(click(view, &real, at), None, "cards: {cards}");
            assert!(click(view, ws().state(), at).is_some(), "cards: {cards}");
        }
    }

    #[test]
    fn toggle_label_reads_the_connection() {
        assert_eq!(toggle_label(true), "Disconnect");
        assert_eq!(toggle_label(false), "Connect");
    }

    /// `ipOk` plus the registry's refusals: loopback and broadcast cannot be another
    /// device; the modal's Add button waits for a name and a valid address.
    #[test]
    fn the_address_rule_refuses_what_cannot_be_a_device() {
        assert!(address_ok("192.168.1.50"));
        assert!(address_ok(" 192.168.1.50 "));
        assert!(!address_ok("192.168.1"));
        assert!(!address_ok("999.1.1.1"));
        assert!(!address_ok("127.0.0.1"));
        assert!(!address_ok("255.255.255.255"));
        assert!(!address_ok(""));
    }

    /// The role select's second option is the destination.
    #[test]
    fn the_role_select_matches_the_mockup() {
        assert_eq!(ROLE_OPTIONS[0], "Source (read from)");
        assert_eq!(ROLE_OPTIONS[1], "Destination (restore to)");
    }

    // ---- rendering ---------------------------------------------------------

    /// The page draws the manager: header, toolbar, and one row per device with its
    /// actions (`Devices.dc.html`, table view).
    #[test]
    fn the_manager_draws_its_rows() {
        let ws = ws();
        let view = &mut DevicesView::default();
        let t = texts_of(view, ws.state(), PAGE);
        for label in [
            "Device Manager",
            "PCs and storage MigrateX knows about. Only trusted devices can take part in a \
             migration.",
            "Discover",
            "Add device",
            "Search name or address",
            "Table",
            "Cards",
            "WORKSTATION-OLD",
            "Windows 10 Pro 22H2",
            "Source",
            "192.168.1.24",
            "Online",
            "Offline",
            "Disconnect",
            "Connect",
            "Running \u{b7} v0.9.2",
            "Yesterday 18:40",
            "Role",
            "Connection",
            "Address",
            "Status",
            "Agent",
            "Last seen",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
    }

    /// An empty result shows the mockup's empty state in both views.
    #[test]
    fn an_empty_result_has_its_state() {
        let ws = ws();
        let view = &mut DevicesView {
            query: "nothing matches this".into(),
            ..DevicesView::default()
        };
        let t = texts_of(view, ws.state(), PAGE);
        assert!(t.iter().any(|s| s == "No devices match"));
        assert!(
            t.iter()
                .any(|s| s == "Clear the filters or discover devices on your network.")
        );
        view.cards = true;
        let t = texts_of(view, ws.state(), PAGE);
        assert!(t.iter().any(|s| s == "No devices match"));
    }

    /// The cards view draws a card per device with its facts and its buttons.
    #[test]
    fn the_cards_view_draws_each_device() {
        let ws = ws();
        let view = &mut DevicesView {
            cards: true,
            ..DevicesView::default()
        };
        let t = texts_of(view, ws.state(), PAGE);
        for label in [
            "WORKSTATION-NEW",
            "Destination \u{b7} Windows 11 Pro 23H2",
            "LAN \u{b7} 192.168.1.41",
            "Agent",
            "Last seen",
            "Details",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        let s = shapes(view, ws.state(), PAGE);
        // Six 32px icon tiles: one per card.
        let tiles = crate::ui::pages::test_support::rects(&s)
            .into_iter()
            .filter(|r| (r.rect.width() - 32.0).abs() < 0.5 && (r.rect.height() - 32.0).abs() < 0.5)
            .count();
        assert!(tiles >= 6, "cards lost their tiles: {tiles}");
    }

    /// The table's rows paint at the sizes the mockup's probe gives
    /// (`board_probe.py Devices.dc.html 1464`, table view): 28px device tiles, 26px
    /// chips, 26px seg buttons in a 30px group, and 32px action icons.
    #[test]
    fn the_table_paints_the_mockup_boxes() {
        let ws = ws();
        let view = &mut DevicesView::default();
        let s = shapes(view, ws.state(), PAGE);
        let rects = crate::ui::pages::test_support::rects(&s);
        let has = |w: f32, h: f32| {
            rects
                .iter()
                .any(|r| (r.rect.width() - w).abs() <= 0.5 && (r.rect.height() - h).abs() <= 0.5)
        };
        // A chip's height alone: its width follows the label.
        let chip_high = rects.iter().any(|r| (r.rect.height() - 26.0).abs() <= 0.5);
        assert!(has(28.0, 28.0), "no 28px device tile");
        assert!(chip_high, "no 26px chip");
        assert!(has(32.0, 32.0), "no 32px action icon");
    }

    /// The header's Discover asks for the Discovery page; Add device opens the form;
    /// its Add device button, once the fields hold a name and an address, asks the
    /// shell to add the device untrusted and clears the two fields.
    #[test]
    fn the_actions_reach_the_shell() {
        let ws = ws();
        let state = ws.state();
        let view = &mut DevicesView::default();
        let buttons = header_buttons(view, state);
        assert_eq!(buttons.len(), 2, "the header has Discover and Add device");
        // Discover opens the (not yet built) Discovery page.
        let intent = click(view, state, buttons[0].center());
        assert_eq!(
            intent,
            Some(Intent::Go(Route::new(Page::Devices, "discovery")))
        );
        // Add device opens the form, which starts empty and disabled.
        let intent = click(view, state, buttons[1].center());
        assert_eq!(intent, None);
        assert!(view.add_open, "the form did not open");
        assert!(
            texts_of(view, state, PAGE)
                .iter()
                .any(|t| t == "Add device manually")
        );
        // Saving asks for the device untrusted, closes, and forgets the two fields.
        view.add_name = "OFFICE-PC-07".into();
        view.add_address = "192.168.1.50".into();
        let mut footer: Vec<Rect> = rects(&shapes(view, state, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() > 800.0)
            .collect();
        footer.sort_by(|a, b| {
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        let save = *footer.last().expect("the form's Add device button");
        let intent = click(view, state, save.center());
        assert_eq!(
            intent,
            Some(Intent::AddDevice(NewDevice {
                name: "OFFICE-PC-07".into(),
                address: "192.168.1.50".into(),
                connection: "LAN".into(),
                role: DeviceRole::Source,
            }))
        );
        assert!(!view.add_open);
        assert!(view.add_name.is_empty() && view.add_address.is_empty());
        // The connection and the role stay, as the mockup's state does.
        assert_eq!(view.add_connection, 0);
        assert_eq!(view.add_role, 0);
    }

    /// `button{color:inherit}`: as Edge paints them. The token is the same in Dark.
    #[test]
    fn the_role_cells_are_text_colored() {
        use crate::ui::pages::test_support::colors_of;
        use crate::ui::theme::colors::palette;
        use eframe::egui::Theme;
        let ws = ws();
        let s = shapes(&mut DevicesView::default(), ws.state(), PAGE);
        for label in ["Source", "Destination", "Storage"] {
            let painted = colors_of(&s, label);
            assert!(!painted.is_empty(), "no {label}");
            assert!(
                painted.iter().all(|&c| c == palette(Theme::Light).text),
                "{label}: {painted:?}"
            );
        }
    }
}
