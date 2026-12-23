//! Settings (`Settings.dc.html`): the app's own preferences, in a 220px section nav
//! beside the cards each section shows. Changes apply to the workspace state at once;
//! the three risky switches (exporting secrets, unverified packages, unverified
//! plugins) and Restore defaults go through a confirmation first, and the theme select
//! turns the whole app light, dark or system like the top bar's theme menu.

use std::sync::LazyLock;

use eframe::egui::{
    Align, Context, CornerRadius, Id, Layout, Rect, ScrollArea, Sense, ThemePreference, Ui,
    UiBuilder, pos2, vec2,
};

use crate::application::services::workspace::{Setting, SettingFlag, WorkspaceState};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form::{self, Input, Item};
use crate::ui::components::{overlay, surface, text};
use crate::ui::pages::dashboard::layout::WidgetId;
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Settings";
const SUBTITLE: &str = "Changes apply immediately and are saved on this PC. Nothing here \
     changes a source or destination device.";
/// The header button's icon (`size="14"`); the Dashboard card's, `size="13"`.
const HEADER_ICON: f32 = 14.0;
const RESET_ICON: f32 = 13.0;
/// The section column (`.split`'s first track) and its `.nav` rows.
const NAV_WIDTH: f32 = 220.0;
const NAV_HEIGHT: f32 = 34.0;
const NAV_ICON: f32 = 15.0;
/// `.nav`: padding 0 10px, then a 10px gap to the label.
const NAV_PAD: f32 = 10.0;
const NAV_GAP: f32 = 10.0;
/// The sections sit 2 apart; the cards column, 16.
const SECTIONS_GAP: f32 = 2.0;
const CARDS_GAP: f32 = 16.0;
/// `.card-b`'s children sit 14 apart.
const CARD_GAP: f32 = 14.0;
/// A switch row: the bold 13px title over its `.t-cap`; switch and text 10 apart.
const ROW_TITLE: TextSpec = typography::T_BODY13;
const ROW_GAP: f32 = 10.0;
const SWITCH: f32 = 36.0;
/// `border-top:1px solid var(--border)` of a widget row.
const BORDER: f32 = 1.0;
/// A widget row: `padding:10px 0;border-top:1px solid var(--border);gap:12px`.
const WIDGET_PAD: f32 = 10.0;
const WIDGET_GAP: f32 = 12.0;
/// The brand tile in About and its 16px 600 name.
const BRAND_SIZE: f32 = 56.0;
const BRAND_TEXT: TextSpec = TextSpec::new(16.0, 20.0, 600.0);
/// The About card's `.kv` label column: the mockup's `minmax(110px,160px)` at rest.
const KV_LABEL: f32 = 160.0;
/// The About card's `gap:12px`, and its name (20) over its line (18).
const ABOUT_GAP: f32 = 12.0;
/// The license notices, and the share of the window's height they scroll in.
const LICENSE_TEXT: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(11.0, LICENSE_LINE, 400.0)
};
const LICENSE_LINE: f32 = 16.0;
const LICENSES_HEIGHT: f32 = 0.6;
const BRAND_LINES: f32 = 38.0;
/// The row `.opt` radios of the Destination agent card sit 8 apart.
const OPT_GAP: f32 = 8.0;

/// The section nav, in the mockup's `names` order (`ui.setTab`).
const SECTIONS: [(Icon, &str); 11] = [
    (Icon::Settings, "General"),
    (Icon::Sun, "Appearance"),
    (Icon::Dashboard, "Dashboard"),
    (Icon::Bell, "Notifications"),
    (Icon::Radio, "Connections"),
    (Icon::Lock, "Security"),
    (Icon::Package, "Storage"),
    (Icon::Archive, "Backup"),
    (Icon::Plugins, "Plugins"),
    (Icon::Activity, "Diagnostics"),
    (Icon::Info, "About"),
];

/// The theme select's choices (`themes`): the pick turns the app's theme at once.
const THEMES: [(ThemePreference, &str, Icon); 3] = [
    (ThemePreference::Light, "Light", Icon::Sun),
    (ThemePreference::Dark, "Dark", Icon::Moon),
    (ThemePreference::System, "System", Icon::Devices),
];

/// The transfer methods, in the mockup's `MT` order: field, label, caption.
const METHODS: [(SettingFlag, &str, &str); 5] = [
    (
        SettingFlag::Lan,
        "LAN",
        "Transfer over your local network with an encrypted channel.",
    ),
    (
        SettingFlag::Wifi,
        "Wi-Fi",
        "Same as LAN over wireless. Slower and less stable for large packages.",
    ),
    (
        SettingFlag::Direct,
        "Direct PC-to-PC",
        "Ethernet cable or peer-to-peer link between two PCs.",
    ),
    (
        SettingFlag::Nas,
        "Network Drive / NAS",
        "Write packages to an SMB share and restore from it later.",
    ),
    (
        SettingFlag::Cloud,
        "Cloud (optional)",
        "Off by default. Encrypted before upload. Never required.",
    ),
];

/// The destination agent's modes (`AG`): label and caption, one `.opt` each.
const AGENT_MODES: [(&str, &str); 3] = [
    (
        "On demand",
        "Started for a migration and stopped afterwards. Recommended.",
    ),
    (
        "Installed service",
        "Stays installed on trusted destinations so they are always reachable. Needs \
         administrator approval on each PC.",
    ),
    (
        "Manual only",
        "Never started automatically. You run the agent yourself on the destination.",
    ),
];

/// The page's view state: the section nav's pick (`ui.setTab`). The mockup remounts
/// the component on every visit, so it starts over on General; `pages::show` resets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsView {
    pub section: usize,
    /// The third-party license notices are open (Q-006).
    pub licenses: bool,
}

pub fn show(
    ui: &mut Ui,
    view: &mut SettingsView,
    ws: &WorkspaceState,
    layout: &crate::ui::pages::dashboard::layout::Layout,
) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        if Button::new("Restore defaults")
            .icon(Icon::Undo, HEADER_ICON)
            .show(ui)
            .clicked()
        {
            intent = Some(Intent::Confirm(Confirmation::RestoreDefaultSettings));
        }
    });
    // `.split` with `grid-template-columns:220px minmax(0,1fr)`, 16 between.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = CARDS_GAP;
        sections(ui, view);
        cards(ui, view, ws, layout, &mut intent);
    });
    intent
}

/// The left `nav.col`: one `.nav` button per section, 2 apart.
fn sections(ui: &mut Ui, view: &mut SettingsView) {
    let p = theme::palette(ui);
    ui.allocate_ui_with_layout(vec2(NAV_WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(NAV_WIDTH);
        ui.spacing_mut().item_spacing.y = SECTIONS_GAP;
        for (i, (icon, label)) in SECTIONS.iter().enumerate() {
            let on = view.section == i;
            let (rect, response) =
                ui.allocate_exact_size(vec2(NAV_WIDTH, NAV_HEIGHT), Sense::click());
            response.widget_info(|| {
                eframe::egui::WidgetInfo::selected(eframe::egui::Role::Button, true, on, label)
            });
            let painter = ui.painter();
            if on || response.hovered() {
                painter.rect_filled(rect, CornerRadius::same(7), p.surface2);
            }
            if on {
                // `::before`: 3 wide, top and bottom 8 in, radius 0 3 3 0, at the
                // column's edge.
                let bar = Rect::from_min_max(
                    pos2(rect.left() - 8.0, rect.top() + 8.0),
                    pos2(rect.left() - 5.0, rect.bottom() - 8.0),
                );
                painter.rect_filled(
                    bar,
                    CornerRadius {
                        nw: 0,
                        sw: 0,
                        ne: 3,
                        se: 3,
                    },
                    p.text,
                );
            }
            // `button{color:inherit}` outranks `.nav{color:var(--text2)}`.
            let color = p.text;
            let glyph = Rect::from_min_size(
                pos2(rect.left() + NAV_PAD, rect.center().y - NAV_ICON / 2.0),
                vec2(NAV_ICON, NAV_ICON),
            );
            icons::paint(painter, glyph, *icon, color);
            let weight = if on { 600.0 } else { 500.0 };
            let g = typography::T_BODY13
                .with_weight(weight)
                .galley(ui, label, color, None);
            painter.galley(
                pos2(glyph.right() + NAV_GAP, rect.center().y - g.size().y / 2.0),
                g,
                color,
            );
            if response.clicked() {
                view.section = i;
            }
        }
    });
}

/// The right cards column: each section's cards, 16 apart. Connections shows two.
fn cards(
    ui: &mut Ui,
    view: &mut SettingsView,
    ws: &WorkspaceState,
    layout: &crate::ui::pages::dashboard::layout::Layout,
    intent: &mut Option<Intent>,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = CARDS_GAP;
        match view.section {
            0 => general(ui, ws, intent),
            1 => appearance(ui, ws, intent),
            2 => dashboard(ui, layout, intent),
            3 => notifications(ui, ws, intent),
            4 => {
                methods(ui, ws, intent);
                agent(ui, ws, intent);
            }
            5 => security(ui, ws, intent),
            6 => storage(ui, ws, intent),
            7 => backups(ui, ws, intent),
            8 => plugins(ui, ws, intent),
            9 => diagnostics(ui, ws, intent),
            10 => about(ui, &mut view.licenses, ws.simulated),
            _ => {}
        }
    });
}

/// A titled card: `.card-h` with `title`, then `.card-b` with `body` whose children
/// sit 14 apart.
fn titled<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, title));
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing.y = CARD_GAP;
            body(ui)
        })
    })
    .inner
}

/// `.help`: 12/16 `text3`, `err` when it reports a problem.
const TOASTS_SHOWN: &str = "Toast messages are shown. Use Do not disturb to hide them.";
const BACKUPS_ON: &str = "Backups before overwriting are on for every new migration. Change \
                          it on Backup Configuration.";
const NOT_USED: &str = "Not available yet.";
/// The flags nothing reads outside this page (the cloud one only by the Transfer
/// step, which offers no cloud for real data).
const UNREAD_FLAGS: [SettingFlag; 15] = [
    SettingFlag::Autosave,
    SettingFlag::Toasts,
    SettingFlag::Sound,
    SettingFlag::Dedupe,
    SettingFlag::Lan,
    SettingFlag::Wifi,
    SettingFlag::Direct,
    SettingFlag::Nas,
    SettingFlag::Cloud,
    SettingFlag::RequirePass,
    SettingFlag::TrustedOnly,
    SettingFlag::AllowUnverified,
    SettingFlag::BackupAuto,
    SettingFlag::ShareDiagnostics,
    SettingFlag::PluginUnverified,
];

/// `controls` as drawn for the sample. A real workspace's settings that nothing reads
/// are drawn off, cannot be changed, and say so.
fn unread(ui: &mut Ui, ws: &WorkspaceState, controls: impl FnOnce(&mut Ui, &WorkspaceState)) {
    if ws.simulated {
        return controls(ui, ws);
    }
    help(ui, NOT_USED, false);
    let mut off = ws.clone();
    for flag in UNREAD_FLAGS {
        off.settings.set_flag(flag, false);
    }
    off.settings.agent_mode = String::new();
    let gap = ui.spacing().item_spacing;
    ui.add_enabled_ui(false, |ui| {
        ui.spacing_mut().item_spacing = gap;
        controls(ui, &off);
    });
}

fn help(ui: &mut Ui, s: &str, error: bool) {
    let p = theme::palette(ui);
    let color = if error { p.err } else { p.text3 };
    text::text(ui, typography::T_CAP, color, s);
}

/// One `select` field: label, the closed select showing the stored label, its help. A
/// pick raises `SetSetting` with the label.
fn pick(
    ui: &mut Ui,
    label: &str,
    id: &'static str,
    setting: Setting,
    stored: &str,
    note: Option<&str>,
    intent: &mut Option<Intent>,
) {
    let options = setting.options();
    let mut index = setting.index(stored);
    form::field(ui, &[Run::plain(label)], |ui| {
        let response = form::select(ui, id, label, &mut index, options, None, true);
        if response.changed()
            && let Some(picked) = options.get(index)
        {
            *intent = Some(Intent::SetSetting(setting, (*picked).to_owned()));
        }
        if let Some(text) = note {
            help(ui, text, false);
        }
    });
}

/// A switch row (`label.row` `gap:10px`): the switch, then the bold 13px title over its
/// `.t-cap`, the switch centered. The mockup's row is a `<label>`, so a click anywhere
/// on it flips the switch. `on` starts at the setting; a flip returns the new value.
fn switch_row(ui: &mut Ui, title: &str, note: &str, aria: &str, on: &mut bool) -> Option<bool> {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let wrap = Some(width - ROW_GAP - SWITCH);
    let head = ROW_TITLE.rich(ui, &[Run::bold(title)], p.text, wrap);
    let body = typography::T_CAP.rich(ui, &[Run::plain(note)], p.text3, wrap);
    let head_y = head.size().y;
    let height = head_y + body.size().y;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    // Registered before the switch, which sits above it and keeps its own click.
    let id = ui.scope_id().with(("switch-row", aria));
    // `CLICK` alone: the switch is the row's only Tab stop.
    let words = ui.interact(rect, id, Sense::CLICK);
    let x = rect.left() + SWITCH + ROW_GAP;
    ui.painter().galley(pos2(x, rect.top()), head, p.text);
    ui.painter()
        .galley(pos2(x, rect.top() + head_y), body, p.text3);
    let slot = Rect::from_min_size(
        pos2(rect.left(), rect.center().y - 10.0),
        vec2(SWITCH, 20.0),
    );
    // A child that does not allocate: the row already holds the switch's place.
    let mut child = ui.new_child(UiBuilder::new().max_rect(slot));
    if form::switch(&mut child, on, aria).changed() {
        Some(*on)
    } else if words.clicked() {
        *on = !*on;
        Some(*on)
    } else {
        None
    }
}

/// General (`t.general`).
fn general(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "General", |ui| {
        unread(ui, ws, |ui, shown| {
            let s = &shown.settings;
            pick(
                ui,
                "Language",
                "st-lang",
                Setting::Language,
                &s.language,
                Some(
                    "Interface labels. Thai text in file names and reports is always \
                 supported.",
                ),
                intent,
            );
            pick(
                ui,
                "Open on startup",
                "st-start",
                Setting::Startup,
                &s.startup,
                None,
                intent,
            );
            let mut autosave = s.autosave;
            if let Some(on) = switch_row(
                ui,
                "Save migration wizard progress",
                "Lets you leave a half-configured migration and return to it.",
                "Save wizard progress",
                &mut autosave,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::Autosave, on));
            }
        });
        pick(
            ui,
            "Parallel jobs",
            "st-par",
            Setting::Parallel,
            &ws.settings.parallel,
            Some("Queue order is always kept. Applies to the Job Center."),
            intent,
        );
    });
}

/// Appearance (`t.appearance`): the theme `.seg`, the disabled density, the refresh
/// select. The theme pick turns the app at once, like the top bar's theme menu.
fn appearance(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    titled(ui, "Appearance", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            text::text(ui, typography::T_CAP, p.text3, "Theme");
            let preference = ui.ctx().options(|o| o.theme_preference);
            let mut picked = THEMES
                .iter()
                .position(|(want, _, _)| *want == preference)
                .unwrap_or(0);
            let items: Vec<Item> = THEMES
                .iter()
                .map(|(_, label, icon)| Item::new(label).icon(*icon))
                .collect();
            let response = form::seg_stretched(ui, &mut picked, &items);
            if response.changed()
                && let Some((choice, _, _)) = THEMES.get(picked)
            {
                ui.ctx().set_theme(*choice);
            }
            text::text(
                ui,
                typography::T_CAP,
                p.text3,
                "System follows your Windows setting.",
            );
        });
        // Density: the mockup's only option, disabled.
        form::field(ui, &[Run::plain("Density")], |ui| {
            let mut index = 0;
            form::select(
                ui,
                "st-den",
                "Density",
                &mut index,
                &["Comfortable"],
                None,
                false,
            );
            help(
                ui,
                "Comfortable is the only density in this version.",
                false,
            );
        });
        unread(ui, ws, |ui, shown| {
            pick(
                ui,
                "Live data refresh",
                "st-ref",
                Setting::Refresh,
                &shown.settings.refresh,
                None,
                intent,
            );
        });
    });
}

/// Notifications (`t.notifications`): the three switches. Do not disturb goes through
/// its own intent so the shell's toast filter follows it.
fn notifications(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Notifications", |ui| {
        if ws.simulated {
            let mut toasts = ws.settings.toasts;
            if let Some(on) = switch_row(
                ui,
                "Show toast messages",
                "Short pop-ups for job events.",
                "Show toasts",
                &mut toasts,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::Toasts, on));
            }
        } else {
            help(ui, TOASTS_SHOWN, false);
        }
        unread(ui, ws, |ui, shown| {
            let s = &shown.settings;
            let mut sound = s.sound;
            if let Some(on) = switch_row(
                ui,
                "Play a sound",
                "For failed and interrupted jobs only.",
                "Play sound",
                &mut sound,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::Sound, on));
            }
        });
        let mut dnd = ws.do_not_disturb;
        if let Some(on) = switch_row(
            ui,
            "Do not disturb",
            "Hides toasts. Notifications are still listed.",
            "Do not disturb",
            &mut dnd,
        ) {
            *intent = Some(Intent::SetDoNotDisturb(on));
        }
    });
}

/// Connections (`t.connections`) shows two cards: Transfer methods, then the
/// Destination agent.
fn methods(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Transfer methods", |ui| {
        let p = theme::palette(ui);
        text::text(
            ui,
            typography::T_SUB,
            p.text2,
            "Choose which methods can be offered in a migration. Core migration works \
             with all cloud options off.",
        );
        unread(ui, ws, |ui, shown| {
            for (flag, title, note) in METHODS {
                let mut on = flag_of(shown, flag);
                if let Some(next) = switch_row(ui, title, note, title, &mut on) {
                    *intent = Some(Intent::SetSettingFlag(flag, next));
                }
            }
            pick(
                ui,
                "Resource cap during transfers",
                "st-cap",
                Setting::ResourceCap,
                &shown.settings.resource_cap,
                Some("Upper bound of CPU and disk MigrateX may use while you keep working."),
                intent,
            );
        });
    });
}

fn flag_of(ws: &WorkspaceState, flag: SettingFlag) -> bool {
    let s = &ws.settings;
    match flag {
        SettingFlag::Autosave => s.autosave,
        SettingFlag::Toasts => s.toasts,
        SettingFlag::Sound => s.sound,
        SettingFlag::Dedupe => s.dedupe,
        SettingFlag::Lan => s.lan,
        SettingFlag::Wifi => s.wifi,
        SettingFlag::Direct => s.direct,
        SettingFlag::Nas => s.nas,
        SettingFlag::Cloud => s.cloud,
        SettingFlag::ExportSecrets => s.export_secrets,
        SettingFlag::RequirePass => s.require_passphrase,
        SettingFlag::TrustedOnly => s.trusted_only,
        SettingFlag::AllowUnverified => s.allow_unverified,
        SettingFlag::BackupAuto => s.backup_auto,
        SettingFlag::ShareDiagnostics => s.share_diagnostics,
        SettingFlag::PluginUnverified => s.plugin_unverified,
    }
}

/// Destination agent (`t.connections`): the mockup's three `.opt` radios.
fn agent(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Destination agent", |ui| {
        let p = theme::palette(ui);
        text::text(
            ui,
            typography::T_SUB,
            p.text2,
            "The agent runs on the destination PC to receive and restore data. It is \
             installed or started only with your approval.",
        );
        unread(ui, ws, |ui, shown| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = OPT_GAP;
                for (label, note) in AGENT_MODES {
                    let on = shown.settings.agent_mode == label;
                    if form::opt(ui, on, true, label, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            text::rich(ui, ROW_TITLE, p.text, &[Run::bold(label)]);
                            text::text(ui, typography::T_CAP, p.text3, note);
                        });
                    })
                    .clicked()
                    {
                        *intent = Some(Intent::SetSetting(Setting::AgentMode, label.to_owned()));
                    }
                }
            });
        });
    });
}

/// Security (`t.security`).
fn security(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Security", |ui| {
        surface::callout(ui, Tone::Info, Icon::Lock, |ui| {
            surface::callout_text(
                ui,
                &[Run::plain(
                    "Packages with sensitive data are always encrypted: AES-256-GCM with a \
                 key derived from your passphrase using Argon2id. This cannot be turned \
                 off.",
                )],
            );
        });
        unread(ui, ws, |ui, shown| {
            let s = &shown.settings;
            let mut require = s.require_passphrase;
            if let Some(on) = switch_row(
                ui,
                "Require a passphrase for every package",
                "When off, MigrateX asks each time before creating one.",
                "Require passphrase",
                &mut require,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::RequirePass, on));
            }
        });
        // Turning it on goes through the dialog; turning it off is silent.
        let mut secrets = ws.settings.export_secrets;
        if let Some(on) = switch_row(
            ui,
            if ws.simulated {
                "Allow exporting secrets and private keys"
            } else {
                "Allow exporting detected secrets"
            },
            if ws.simulated {
                "Off by default. SSH keys, tokens and saved passwords are never exported \
                     silently."
            } else {
                "Off by default. Detected secrets are never exported silently."
            },
            "Allow exporting secrets",
            &mut secrets,
        ) {
            *intent = Some(if on {
                Intent::Confirm(Confirmation::AllowExportingSecrets)
            } else {
                Intent::SetSettingFlag(SettingFlag::ExportSecrets, false)
            });
        }
        unread(ui, ws, |ui, shown| {
            let s = &shown.settings;
            let mut trusted = s.trusted_only;
            if let Some(on) = switch_row(
                ui,
                "Only connect to paired, trusted devices",
                "Blocks transfers to unknown hosts.",
                "Trusted devices only",
                &mut trusted,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::TrustedOnly, on));
            }
            let mut unverified = s.allow_unverified;
            if let Some(on) = switch_row(
                ui,
                "Allow restoring unverified packages",
                "Off by default. Validation is otherwise required before restore.",
                "Allow unverified packages",
                &mut unverified,
            ) {
                *intent = Some(if on {
                    Intent::Confirm(Confirmation::AllowUnverifiedPackages)
                } else {
                    Intent::SetSettingFlag(SettingFlag::AllowUnverified, false)
                });
            }
        });
    });
}

/// Storage (`t.storage`): the store path input, the quota, the dedupe switch.
fn storage(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Packages and storage", |ui| {
        let ok = ws.settings.store_path_ok();
        form::field(ui, &[Run::plain("Package store")], |ui| {
            let mut path = ws.settings.store_path.clone();
            let response = Input::new(&mut path, "Package store")
                .mono()
                .error(!ok)
                .show(ui);
            if response.changed() {
                *intent = Some(Intent::SetStorePath(path));
            }
            help(
                ui,
                if ok {
                    "Packages are written here. The folder is created if it does not \
                     exist."
                } else {
                    "Enter a full Windows path such as E:\\MigrateX or \\\\NAS\\share."
                },
                !ok,
            );
        });
        unread(ui, ws, |ui, shown| {
            pick(
                ui,
                "Storage quota",
                "st-quota",
                Setting::Quota,
                &shown.settings.quota,
                None,
                intent,
            );
            let mut dedupe = shown.settings.dedupe;
            if let Some(on) = switch_row(
                ui,
                "Deduplicate identical files in packages",
                "Saves space. Each package is still self-contained for restore.",
                "Deduplicate",
                &mut dedupe,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::Dedupe, on));
            }
        });
    });
}

/// Backup (`t.backup`).
fn backups(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Backups", |ui| {
        if ws.simulated {
            let mut auto = ws.settings.backup_auto;
            if let Some(on) = switch_row(
                ui,
                "Back up destination files before they are overwritten",
                "Default for new migrations. You can change it per migration.",
                "Automatic backups",
                &mut auto,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::BackupAuto, on));
            }
        } else {
            help(ui, BACKUPS_ON, false);
        }
        unread(ui, ws, |ui, shown| {
            pick(
                ui,
                "Keep backups for",
                "st-keep",
                Setting::BackupKeep,
                &shown.settings.backup_keep,
                Some("Backups are never removed while a job that uses them is recoverable."),
                intent,
            );
        });
    });
}

/// Plugin defaults (`t.plugins`).
fn plugins(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Plugin defaults", |ui| {
        unread(ui, ws, |ui, shown| {
            pick(
                ui,
                "Plugin updates",
                "st-pu",
                Setting::PluginUpdates,
                &shown.settings.plugin_updates,
                Some(
                    "Updates are never installed without your approval, and the previous \
                 version is kept for rollback.",
                ),
                intent,
            );
            // Turning it on goes through the dialog; turning it off is silent.
            let mut unverified = shown.settings.plugin_unverified;
            if let Some(on) = switch_row(
                ui,
                "Allow installing unverified plugins",
                "Off by default. Unverified plugins are always shown with a warning and no \
             permission is granted silently.",
                "Allow unverified plugins",
                &mut unverified,
            ) {
                *intent = Some(if on {
                    Intent::Confirm(Confirmation::AllowUnverifiedPlugins)
                } else {
                    Intent::SetSettingFlag(SettingFlag::PluginUnverified, false)
                });
            }
            pick(
                ui,
                "Default CPU limit per plugin",
                "st-pc",
                Setting::PluginCpu,
                &shown.settings.plugin_cpu,
                Some(
                    "Applies to newly installed plugins. Each plugin can be changed in \
                 Plugin Manager.",
                ),
                intent,
            );
        });
        if Button::new("Open Plugin Manager").show(ui).clicked() {
            *intent = Some(Intent::Go(crate::ui::navigation::Route::page(
                crate::ui::navigation::Page::Plugins,
            )));
        }
    });
}

/// Diagnostics (`t.diagnostics`).
fn diagnostics(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    titled(ui, "Diagnostics and logs", |ui| {
        unread(ui, ws, |ui, shown| {
            pick(
                ui,
                "Log level",
                "st-log",
                Setting::LogLevel,
                &shown.settings.log_level,
                Some(
                    "Logs never contain credentials, tokens, private keys or file \
                 contents.",
                ),
                intent,
            );
            let mut share = shown.settings.share_diagnostics;
            if let Some(on) = switch_row(
                ui,
                "Share anonymous diagnostics",
                "Off by default. MigrateX is offline-first and sends nothing unless you \
             turn this on.",
                "Share diagnostics",
                &mut share,
            ) {
                *intent = Some(Intent::SetSettingFlag(SettingFlag::ShareDiagnostics, on));
            }
        });
        surface::row(ui, button::HEIGHT, SPACE_2, |ui| {
            if Button::new("Clear scan cache").show(ui).clicked() {
                *intent = Some(Intent::ClearScanCache);
            }
            let p = theme::palette(ui);
            text::text(
                ui,
                typography::T_CAP,
                p.text3,
                if ws.simulated {
                    "Removes cached snapshots. Packages and backups are not touched."
                } else {
                    "The next scan reads everything again. Packages and backups are not touched."
                },
            );
        });
    });
}

/// Dashboard (`t.dashboard`): a switch per widget, and Reset layout in the header.
/// The card reads the Dashboard page's layout; the shell's `apply` arms raise the
/// intents this page asks for.
fn dashboard(
    ui: &mut Ui,
    layout: &crate::ui::pages::dashboard::layout::Layout,
    intent: &mut Option<Intent>,
) {
    surface::card(ui, |ui| {
        surface::card_header(ui, button::HEIGHT_SMALL, |ui| {
            surface::card_title(ui, "Dashboard");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Button::new("Reset layout")
                    .icon(Icon::Undo, RESET_ICON)
                    .small()
                    .show(ui)
                    .clicked()
                {
                    *intent = Some(Intent::ResetDashboardLayout);
                }
            });
        });
        surface::card_body(ui, false, |ui| {
            let p = theme::palette(ui);
            ui.spacing_mut().item_spacing.y = 0.0;
            text::text(
                ui,
                typography::T_SUB,
                p.text2,
                "Choose which widgets appear. Drag, resize and add widgets with \
                 Customize on the Dashboard itself.",
            );
            ui.add_space(10.0);
            for (id, title, note) in WIDGETS {
                widget_row(ui, id, title, note, layout, intent);
            }
        });
    });
}

/// Each Dashboard widget's settings row (`WN`): the widget, its title and caption, in
/// the mockup's order, which is not [`WidgetId::ALL`]'s. The card lists hidden and
/// removed widgets too.
const WIDGETS: [(WidgetId, &str, &str); 8] = [
    (
        WidgetId::Overview,
        "Migration Overview",
        "Status of active, queued and finished jobs.",
    ),
    (
        WidgetId::Devices,
        "Connected Devices",
        "Sources, destinations and storage that are online.",
    ),
    (
        WidgetId::Packages,
        "Packages and Storage",
        "Package library and space used.",
    ),
    (
        WidgetId::Quick,
        "Quick Actions",
        "Shortcuts to common tasks.",
    ),
    (
        WidgetId::Activity,
        "Migration Activity",
        "Timeline of recent events.",
    ),
    (
        WidgetId::System,
        "System Status",
        "CPU, memory, network and disk of this PC.",
    ),
    (
        WidgetId::ActiveJob,
        "Active Job",
        "Live progress of the job in focus.",
    ),
    (
        WidgetId::Attention,
        "Needs Attention",
        "Failed, interrupted and unverified items.",
    ),
];

/// One widget row: the switch, the title and its note, the size badge at the end,
/// `border-top` above. The row shows the layout's slot for the widget; the switch
/// asks the shell to flip it between shown and hidden.
fn widget_row(
    ui: &mut Ui,
    id: WidgetId,
    title: &str,
    note: &str,
    layout: &crate::ui::pages::dashboard::layout::Layout,
    intent: &mut Option<Intent>,
) {
    use crate::ui::pages::dashboard::layout::{Span, Visibility};
    let p = theme::palette(ui);
    let width = ui.available_width();
    let slot = layout.slot(id);
    let size = match slot.map(|s| s.span).unwrap_or(Span::Medium) {
        Span::Small => "Small",
        Span::Medium | Span::Full => "Medium",
        Span::Large => "Large",
    };
    let badge_width = typography::T_CAP.galley(ui, size, p.text2, None).size().x + 16.0;
    let shown = slot
        .map(|s| s.visibility == Visibility::Shown)
        .unwrap_or(false);
    let text_width = width - SWITCH - WIDGET_GAP - badge_width - WIDGET_GAP;
    let head = ROW_TITLE.rich(ui, &[Run::bold(title)], p.text, None);
    let body = typography::T_CAP.rich(ui, &[Run::plain(note)], p.text3, Some(text_width));
    let inner = head.size().y + body.size().y;
    let height = BORDER + WIDGET_PAD + inner + WIDGET_PAD;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        eframe::epaint::Stroke::new(1.0, p.border),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(rect.left(), rect.top() + BORDER + WIDGET_PAD),
                pos2(rect.right(), rect.bottom() - WIDGET_PAD),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = WIDGET_GAP;
    let mut on = shown;
    let flipped = form::switch(&mut row, &mut on, &format!("Show {title}")).changed();
    if flipped {
        *intent = Some(Intent::SetWidgetVisibility {
            widget: id,
            shown: on,
        });
    }
    let head_y = head.size().y;
    // The text column paints its own galleys: the placeholder keeps the row's size.
    let origin = row.cursor().min;
    let text_height = inner;
    let _ = row.allocate_ui_with_layout(
        vec2(text_width, text_height),
        Layout::top_down(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
        },
    );
    row.painter().galley(origin, head, p.text);
    row.painter()
        .galley(pos2(origin.x, origin.y + head_y), body, p.text3);
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        badge::badge(ui, Tone::Neutral, None, size);
    });
}

/// What is compiled into this program and its license texts, written by
/// `scripts/gen_notices.py`.
const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.txt");
static NOTICE_LINES: LazyLock<Vec<&str>> = LazyLock::new(|| NOTICES.lines().collect());
const LICENSES_TITLE: &str = "Third-party licenses";

/// The notices in a large dialog. Only the lines in view are laid out.
fn licenses_dialog(ctx: &Context, open: &mut bool) {
    let mut close = false;
    let response = overlay::modal(ctx, Id::unique("settings-licenses"), true, |ui| {
        overlay::modal_header(ui, Tone::Info, Icon::Info, LICENSES_TITLE);
        overlay::modal_body(ui, |ui| {
            let p = theme::palette(ui);
            let height = ui.ctx().content_rect().height() * LICENSES_HEIGHT;
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, true])
                .show_rows(ui, LICENSE_LINE, NOTICE_LINES.len(), |ui, rows| {
                    for line in &NOTICE_LINES[rows] {
                        text::text(ui, LICENSE_TEXT, p.text2, line);
                    }
                });
        });
        overlay::modal_footer(ui, |ui| {
            close |= Button::new("Close").show(ui).clicked();
        });
    });
    if close || response.should_close() {
        *open = false;
    }
}

/// About (`t.about`).
fn about(ui: &mut Ui, licenses: &mut bool, simulated: bool) {
    titled(ui, "About", |ui| {
        let p = theme::palette(ui);
        ui.spacing_mut().item_spacing.y = ABOUT_GAP;
        surface::row(ui, BRAND_SIZE, 12.0, |ui| {
            let tile = Rect::from_min_size(ui.cursor().min, vec2(BRAND_SIZE, BRAND_SIZE));
            ui.allocate_rect(tile, Sense::hover());
            crate::ui::navigation::paint_logo(ui, tile);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space((BRAND_SIZE - BRAND_LINES) / 2.0);
                text::text(ui, BRAND_TEXT, p.text, "MigrateX");
                text::text(
                    ui,
                    typography::T_SUB,
                    p.text2,
                    "Windows migration and environment transfer",
                );
            });
        });
        surface::kv(ui, KV_LABEL, |kv| {
            kv.text(
                "Version",
                &format!("{} (design prototype)", env!("CARGO_PKG_VERSION")),
            );
            kv.text("Stack", "Rust and egui (this is a visual reference)");
            kv.text("Mode", "Offline-first. No cloud account needed.");
            if simulated {
                kv.text("Data", "All data in this prototype is simulated.");
            }
        });
        surface::row(ui, button::HEIGHT, SPACE_2, |ui| {
            if Button::new("Copy version info")
                .icon(Icon::Copy, HEADER_ICON)
                .show(ui)
                .clicked()
            {
                ui.ctx().copy_text(format!(
                    "MigrateX {} (design prototype), Windows, offline-first",
                    env!("CARGO_PKG_VERSION")
                ));
            }
            if Button::new(LICENSES_TITLE).show(ui).clicked() {
                *licenses = true;
            }
        });
    });
    if *licenses {
        licenses_dialog(ui.ctx(), licenses);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2, vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::{Setting, Workspace};
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (`Settings.dc.html`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut SettingsView,
        ws: &WorkspaceState,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let layout = crate::ui::pages::dashboard::layout::Layout::default();
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE + 312.0, 4000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 4000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(PAGE);
            intent = show(&mut col, view, ws, &layout);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn texts_of(view: &mut SettingsView, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut SettingsView, ws: &WorkspaceState) -> Vec<Shape> {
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
        view: &mut SettingsView,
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

    // ---- the initial page --------------------------------------------------

    /// The page opens on General: the section nav lists all eleven sections, and the
    /// General card shows the fixture's selects and its help lines.
    #[test]
    fn the_page_opens_on_general() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView::default();
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Settings"));
        assert!(t.iter().any(|s| s.starts_with("Changes apply immediately")));
        for label in [
            "General",
            "Appearance",
            "Dashboard",
            "Notifications",
            "Connections",
            "Security",
            "Storage",
            "Backup",
            "Plugins",
            "Diagnostics",
            "About",
        ] {
            assert!(t.iter().any(|s| s == label), "missing section: {label}");
        }
        for text in [
            "Language",
            "Open on startup",
            "Save migration wizard progress",
            "Parallel jobs",
            "Interface labels. Thai text in file names and reports is always supported.",
            "Lets you leave a half-configured migration and return to it.",
            "Queue order is always kept. Applies to the Job Center.",
        ] {
            assert!(t.iter().any(|s| s == text), "missing: {text}");
        }
    }

    /// About opens the license notices (Q-006), which start with their heading and
    /// close again.
    #[test]
    fn about_shows_the_license_notices() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView {
            section: 10,
            ..SettingsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == LICENSES_TITLE), "the button");
        assert!(
            !t.iter().any(|s| s == "THIRD-PARTY NOTICES"),
            "closed at first"
        );
        let at = |view: &mut SettingsView, label: &str| {
            let found = texts(&shapes(view, state));
            let text = found.iter().find(|(s, _)| s == label).expect("label");
            text.1.center()
        };
        let button = at(view, LICENSES_TITLE);
        click(view, state, button);
        assert!(view.licenses, "the button opens the notices");
        let t = texts_of(view, state);
        for line in ["THIRD-PARTY NOTICES", "COMPONENTS", "Close"] {
            assert!(t.iter().any(|s| s == line), "missing {line}: {t:?}");
        }
        // Only the lines in view are laid out.
        assert!(t.len() < 200, "{} texts", t.len());
        let close = at(view, "Close");
        click(view, state, close);
        assert!(!view.licenses, "Close closes them");
    }

    /// The General select shows the fixture's stored labels, word for word.
    #[test]
    fn the_selects_show_the_fixture_labels() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView::default();
        let t = texts_of(view, state);
        for label in ["English", "Dashboard", "2"] {
            assert!(t.iter().any(|s| s == label), "missing: {label}");
        }
    }

    // ---- the section nav ---------------------------------------------------

    /// Clicking a section shows its card: Security's callout, Connections' two cards,
    /// and Diagnostics' clear-cache row.
    #[test]
    fn the_nav_picks_a_section() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView::default();
        view.section = 5;
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s.starts_with("Packages with sensitive")));
        view.section = 4;
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Transfer methods"));
        assert!(t.iter().any(|s| s == "Destination agent"));
        assert!(
            t.iter()
                .any(|s| s.starts_with("Choose which methods can be offered"))
        );
        assert!(t.iter().any(|s| s == "LAN"));
        assert!(t.iter().any(|s| s == "Cloud (optional)"));
        assert!(t.iter().any(|s| s == "On demand"));
        view.section = 9;
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Clear scan cache"));
        assert!(
            t.iter()
                .any(|s| s == "Removes cached snapshots. Packages and backups are not touched.")
        );
    }

    // ---- the switches ------------------------------------------------------

    /// The autosave switch asks for the flag; the workspace stores it.
    #[test]
    fn the_autosave_switch_flips_the_flag() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView::default();
        // The first 36x20 switch on the page is autosave's, below the two selects.
        let switches: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .collect();
        let at = switches
            .first()
            .map(|r| r.center())
            .expect("General has a switch");
        let intent = click(view, state, at);
        assert_eq!(
            intent,
            Some(Intent::SetSettingFlag(SettingFlag::Autosave, false))
        );
        let mut after = ws();
        after.set_flag(SettingFlag::Autosave, false);
        assert!(!after.state().settings.autosave);
    }

    /// Turning "Allow exporting secrets" on asks for the dialog; turning it off is
    /// silent. The dialog's yes arm flips the flag through the shell.
    #[test]
    fn the_danger_switches_confirm_before_they_turn_on() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView {
            section: 5,
            ..SettingsView::default()
        };
        let switches: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .collect();
        // The second switch is export secrets' (the first is Require passphrase).
        let at = switches[1].center();
        let intent = click(view, state, at);
        assert_eq!(
            intent,
            Some(Intent::Confirm(Confirmation::AllowExportingSecrets))
        );
        // With the flag on, the same switch flips it back without a dialog.
        let mut on = ws();
        on.set_flag(SettingFlag::ExportSecrets, true);
        let state = on.state();
        let intent = click(view, state, at);
        assert_eq!(
            intent,
            Some(Intent::SetSettingFlag(SettingFlag::ExportSecrets, false))
        );
    }

    /// The Do not disturb switch goes through its own intent.
    #[test]
    fn the_dnd_switch_uses_its_intent() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView {
            section: 3,
            ..SettingsView::default()
        };
        let switches: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .collect();
        let third = switches.get(2).map(|r| r.center()).expect("three switches");
        let intent = click(view, state, third);
        assert_eq!(intent, Some(Intent::SetDoNotDisturb(true)));
    }

    // ---- the store path ----------------------------------------------------

    /// The store path check accepts a drive path and a UNC share, refuses a bare name
    /// and the characters Windows forbids.
    #[test]
    fn the_store_path_check_follows_the_mockups_regex() {
        let ok = |path: &str| {
            crate::application::services::workspace::Settings {
                store_path: path.to_owned(),
                ..Default::default()
            }
            .store_path_ok()
        };
        assert!(ok("E:\\MigrateX"));
        assert!(ok("  E:\\MigrateX  "));
        assert!(ok("\\\\NAS\\share"));
        assert!(ok("C:\\"));
        assert!(!ok("E:MigrateX"));
        assert!(!ok("MigrateX"));
        assert!(!ok("E:\\Mig<x>"));
        assert!(!ok("E:\\a|b"));
        assert!(!ok("E:\\a?b"));
        assert!(!ok(""));
    }

    /// The input's help names the fix when the path is wrong.
    #[test]
    fn a_bad_store_path_shows_the_error_help() {
        let mut w = ws();
        w.set_store_path("not a path".to_owned());
        let state = w.state();
        let view = &mut SettingsView {
            section: 6,
            ..SettingsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s.starts_with("Enter a full Windows path")));
        let w = ws();
        let state = w.state();
        let t = texts_of(view, state);
        assert!(
            t.iter()
                .any(|s| s.starts_with("Packages are written here."))
        );
    }

    // ---- the Dashboard card ------------------------------------------------

    /// The card lists all eight widgets with their mockup captions, and the first
    /// switch asks the shell to hide the widget.
    #[test]
    fn the_widget_rows_ask_for_visibility_changes() {
        let w = ws();
        let state = w.state();
        let view = &mut SettingsView {
            section: 2,
            ..SettingsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Packages and Storage"));
        assert!(t.iter().any(|s| s == "Needs Attention"));
        assert!(
            t.iter()
                .any(|s| s == "Failed, interrupted and unverified items.")
        );
        assert!(t.iter().any(|s| s == "Small"));
        assert!(t.iter().any(|s| s == "Large"));
        let switches: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .collect();
        assert_eq!(switches.len(), 8);
        let intent = click(view, state, switches[0].center());
        assert_eq!(
            intent,
            Some(Intent::SetWidgetVisibility {
                widget: WidgetId::Overview,
                shown: false,
            })
        );
    }

    // ---- the workspace side ------------------------------------------------

    /// `set_setting` stores the mockup's labels and updates the parallel count; a
    /// label the field does not list is refused; `reset_settings` puts the fixture
    /// back.
    #[test]
    fn the_workspace_stores_and_resets_the_settings() {
        let mut w = ws();
        assert!(w.set_setting(Setting::Language, "ไทย (Thai)"));
        assert_eq!(w.state().settings.language, "ไทย (Thai)");
        assert!(w.set_setting(Setting::Parallel, "3"));
        assert_eq!(w.state().parallel_jobs, 3);
        assert!(w.set_setting(Setting::Refresh, "5 s"));
        assert!(!w.set_setting(Setting::Language, "Klingon"));
        assert_eq!(w.state().settings.language, "ไทย (Thai)");
        w.set_flag(SettingFlag::Cloud, true);
        w.set_store_path("\\\\NAS\\migratex".to_owned());
        assert!(w.state().settings.cloud);
        w.reset_settings();
        let s = &w.state().settings;
        assert_eq!(
            *s,
            crate::application::services::workspace::Settings::default()
        );
        assert_eq!(w.state().parallel_jobs, 2);
    }

    /// Each Dashboard row's switch asks for the widget the row names.
    #[test]
    fn a_widget_rows_switch_asks_for_that_widget() {
        let ws = ws();
        let rows = [
            WidgetId::Overview,
            WidgetId::Devices,
            WidgetId::Packages,
            WidgetId::Quick,
            WidgetId::Activity,
            WidgetId::System,
        ];
        for (row, want) in rows.into_iter().enumerate() {
            let view = &mut SettingsView {
                section: 2,
                ..SettingsView::default()
            };
            let at = pos2(271.0, 190.0 + 57.0 * row as f32);
            let intent = click(view, ws.state(), at);
            assert!(
                matches!(intent, Some(Intent::SetWidgetVisibility { widget, .. }) if widget == want),
                "row {row}: {intent:?}"
            );
        }
    }

    /// A switch row is a `<label>`: its words flip the switch too.
    #[test]
    fn a_switch_rows_words_flip_it() {
        let ws = ws();
        let view = &mut SettingsView::default();
        let s = shapes(view, ws.state());
        let words = crate::ui::pages::test_support::text(&s, "Save migration wizard progress");
        let intent = click(view, ws.state(), words.center());
        assert_eq!(
            intent,
            Some(Intent::SetSettingFlag(SettingFlag::Autosave, false))
        );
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

    /// Edge (`board_probe.py Settings.dc.html 1176`, one `ui.setTab` per section):
    /// boxes to 0.1.
    #[test]
    fn settings_sections_match_edge() {
        let ws = ws();
        let cases: [(usize, &[[f32; 4]]); 11] = [
            (
                0,
                &[
                    [236.0, 74.0, 916.0, 364.0],
                    // The switch at the row's left.
                    [253.0, 299.0, 36.0, 20.0],
                    [253.0, 151.0, 882.0, 32.0],
                    [253.0, 367.0, 882.0, 32.0],
                    // The picked section, from the column's top, and Restore defaults.
                    [0.0, 74.0, 220.0, 34.0],
                    [1004.72, 0.0, 147.28, 32.0],
                ],
            ),
            // The theme `.seg` as wide as the card's column.
            (1, &[[253.0, 147.0, 882.0, 32.0]]),
            (3, &[[236.0, 74.0, 916.0, 204.0]]),
            (5, &[[236.0, 74.0, 916.0, 330.0]]),
            (6, &[[236.0, 74.0, 916.0, 270.0]]),
            (7, &[[236.0, 74.0, 916.0, 198.0]]),
            (8, &[[236.0, 74.0, 916.0, 338.0]]),
            (
                2,
                &[
                    [236.0, 74.0, 916.0, 560.0],
                    [1017.8, 89.0, 117.2, 28.0],
                    [253.0, 180.0, 36.0, 20.0],
                    [253.0, 237.0, 36.0, 20.0],
                    [1072.67, 180.0, 62.33, 20.0],
                    // Quick Actions is the Small one, fourth.
                    [1087.72, 351.0, 47.28, 20.0],
                ],
            ),
            (
                4,
                &[
                    [236.0, 74.0, 916.0, 430.0],
                    [236.0, 520.0, 916.0, 308.0],
                    [253.0, 165.0, 36.0, 20.0],
                    [253.0, 603.0, 882.0, 64.0],
                    [253.0, 747.0, 882.0, 64.0],
                ],
            ),
            (
                9,
                &[
                    [236.0, 74.0, 916.0, 244.0],
                    [253.0, 227.0, 36.0, 20.0],
                    [253.0, 269.0, 133.73, 32.0],
                ],
            ),
            (
                10,
                &[[236.0, 74.0, 916.0, 310.0], [253.0, 335.0, 154.97, 32.0]],
            ),
        ];
        for (section, boxes) in cases {
            let s = shapes(
                &mut SettingsView {
                    section,
                    ..SettingsView::default()
                },
                ws.state(),
            );
            assert_boxes(SECTIONS[section].1, &s, boxes);
            // Rects miss the text beside them.
            let find = |label: &str| crate::ui::pages::test_support::text(&s, label);
            match section {
                0 => {
                    let second = find("Appearance");
                    assert!((second.min.x - 35.0).abs() <= 0.1, "{second:?}");
                    assert!((second.center().y - 127.0).abs() <= 1.0, "{second:?}");
                }
                9 => {
                    let at =
                        find("Removes cached snapshots. Packages and backups are not touched.");
                    assert!((at.min.x - 394.73).abs() <= 0.1, "{at:?}");
                }
                10 => {
                    let name = find("MigrateX").min;
                    assert!((name.x - 321.0).abs() <= 0.1, "{name:?}");
                    assert!((name.y - 134.0).abs() <= 0.1, "{name:?}");
                    let stack = find("Stack").min;
                    assert!((stack.y - 234.0).abs() <= 0.1, "{stack:?}");
                }
                _ => {}
            }
        }
    }

    /// The words of a risky switch ask the same confirmation as the switch.
    #[test]
    fn a_risky_rows_words_ask_before_setting() {
        let ws = ws();
        let view = &mut SettingsView {
            section: 5,
            ..SettingsView::default()
        };
        let s = shapes(view, ws.state());
        let words =
            crate::ui::pages::test_support::text(&s, "Allow exporting secrets and private keys");
        assert_eq!(
            click(view, ws.state(), words.center()),
            Some(Intent::Confirm(Confirmation::AllowExportingSecrets))
        );
    }

    /// A switch row takes clicks but no focus: Tab goes from switch to switch.
    #[test]
    fn tab_stops_on_no_switch_row() {
        use eframe::egui::{Event, Key, Modifiers};
        let ws = ws();
        let ctx = ctx();
        let view = &mut SettingsView {
            section: 3,
            ..SettingsView::default()
        };
        run(&ctx, view, ws.state(), vec![]);
        let tab = Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut switches = 0;
        // The header button, the eleven sections and the three switches.
        for _ in 0..15 {
            run(&ctx, view, ws.state(), vec![tab.clone()]);
            run(&ctx, view, ws.state(), vec![]);
            let focused = ctx.memory(|m| m.focused()).expect("Tab focuses something");
            let size = ctx.read_response(focused).expect("drawn").rect.size();
            assert!(size.x < 800.0, "a row took focus: {size:?}");
            switches += u32::from(size == vec2(SWITCH, 20.0));
        }
        assert_eq!(switches, 3);
    }

    /// `button{color:inherit}`: as Edge paints them. The token is the same in Dark.
    #[test]
    fn the_nav_labels_are_text_colored() {
        use crate::ui::pages::test_support::colors_of;
        use crate::ui::theme::colors::palette;
        use eframe::egui::Theme;
        let ws = ws();
        let s = shapes(&mut SettingsView::default(), ws.state());
        for label in ["Appearance", "About"] {
            let painted = colors_of(&s, label);
            assert!(!painted.is_empty(), "no {label}");
            assert!(
                painted.iter().all(|&c| c == palette(Theme::Light).text),
                "{label}: {painted:?}"
            );
        }
    }

    /// A real workspace's page: nothing reads these settings, so they cannot be
    /// changed and a protection stored as on is not drawn as on.
    #[test]
    fn settings_nothing_reads_are_shown_off_and_cannot_be_changed() {
        let mut on = ws().state().clone();
        on.simulated = false;
        let mut off = on.clone();
        for flag in UNREAD_FLAGS {
            on.settings.set_flag(flag, true);
            off.settings.set_flag(flag, false);
        }
        on.settings.agent_mode = "Installed service".to_owned();
        off.settings.agent_mode = String::new();
        for section in [0, 1, 3, 4, 5, 6, 7, 8, 9] {
            let view = &mut SettingsView {
                section,
                ..Default::default()
            };
            let drawn = shapes(view, &on);
            assert_eq!(drawn, shapes(view, &off), "section {section}");
            let said = texts(&drawn);
            assert!(
                said.iter().any(|t| t.0 == NOT_USED),
                "section {section}: {said:?}"
            );
        }
        // A click on a switch's words changes nothing.
        let view = &mut SettingsView {
            section: 5,
            ..Default::default()
        };
        let at = texts(&shapes(view, &on))
            .into_iter()
            .find(|t| t.0 == "Only connect to paired, trusted devices")
            .expect("row")
            .1
            .center();
        assert_eq!(click(view, &on, at), None);
        // The sample's are the mockup's, and work.
        let view = &mut SettingsView {
            section: 5,
            ..Default::default()
        };
        assert!(!texts_of(view, ws().state()).iter().any(|t| t == NOT_USED));
        let at = texts(&shapes(view, ws().state()))
            .into_iter()
            .find(|t| t.0 == "Only connect to paired, trusted devices")
            .expect("row")
            .1
            .center();
        assert!(click(view, ws().state(), at).is_some());
    }

    /// What is really in force is said, not drawn as a switch that is off; what the
    /// real workspace does read can still be changed.
    #[test]
    fn a_real_workspace_states_what_is_on_and_keeps_what_it_reads() {
        let mut real = ws().state().clone();
        real.simulated = false;
        let view = &mut SettingsView {
            section: 3,
            ..Default::default()
        };
        let said = texts_of(view, &real);
        assert!(said.iter().any(|t| t == TOASTS_SHOWN), "{said:?}");
        view.section = 7;
        let said = texts_of(view, &real);
        assert!(said.iter().any(|t| t == BACKUPS_ON), "{said:?}");
        // The secrets permission gates what a package takes.
        view.section = 5;
        let at = texts(&shapes(view, &real))
            .into_iter()
            .find(|t| t.0 == "Allow exporting detected secrets")
            .expect("row")
            .1
            .center();
        assert!(click(view, &real, at).is_some());
    }
}
