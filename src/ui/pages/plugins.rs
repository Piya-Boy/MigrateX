//! Plugin Manager (`Plugins.dc.html`): the installed plugins and the marketplace, in
//! two tabs. A card grid shows each plugin with its badges and actions; a drawer shows
//! one plugin's permissions, resource limits, and version history.

use eframe::egui::{Align, CornerRadius, Frame, Id, Layout, Margin, Sense, Stroke, Ui, Vec2, vec2};

use crate::application::services::workspace::{
    PermissionRisk, PluginAction, PluginPermission, PluginSummary, PluginTrust, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form::{self, Input, Tab};
use crate::ui::components::table::{T_MONO, row_button};
use crate::ui::components::{BINDING, Lead, button_name};
use crate::ui::components::{overlay, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Plugin Manager";
const SUBTITLE: &str = "Plugins add migration methods for specific software. Each runs \
     isolated with its own storage, only the permissions you grant, and resource limits.";
/// The header's runtime badge (`ph-a`).
const RUNTIMES: &str = "Native Rust \u{b7} WebAssembly \u{b7} External process";
/// The tabs, in the mockup's order (`st.tab`).
const TABS: [&str; 2] = ["Installed", "Available"];
/// The search box: 260px wide (`style="width:260px"`).
const SEARCH_WIDTH: f32 = 260.0;
/// The toolbar row's gap (`row wrap` `gap:8px`).
const TOOLBAR_GAP: f32 = 8.0;
/// The card body's column gap (`card-b col` `gap:10px`).
const CARD_GAP: f32 = 10.0;
/// `.switch`, at the head row's end.
const SWITCH_WIDTH: f32 = 36.0;
/// A card's icon tile and its glyph (`ico` 32 / 16).
const CARD_ICO: f32 = 32.0;
const CARD_ICON: f32 = 16.0;
/// The head row: the name over its caption.
const CARD_HEAD: f32 = 36.0;
/// `.card`'s 1px border.
const CARD_BORDER: f32 = 1.0;
/// The badges row's gap (`row wrap` `gap:6px`).
const BADGE_GAP: f32 = 6.0;
/// The drawer's header row and its tile sizes (`drawer-h`).
const DRAWER_HEAD: f32 = 36.0;
const DRAWER_ICO: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
/// `style="width:480px"`, and the head's `.icon-btn`.
const DRAWER_WIDTH: f32 = 480.0;
const DRAWER_CLOSE: f32 = 32.0;
/// The drawer's `.kv` label column (160 by default).
const KV_LABEL: f32 = 160.0;
/// `.col` gaps inside a drawer section: 6, and 10 between the resource limits.
const GROUP_GAP: f32 = 6.0;
const LIMIT_GAP: f32 = 10.0;
/// A permission box's radius and its two lines of text.
const PERM_RADIUS: u8 = 8;
const PERM_LINE: f32 = 34.0;
/// `.chk`: 13px on an 18px line.
const PERM_TEXT: TextSpec = TextSpec::new(13.0, 18.0, 400.0);
/// A history row's padding above and below.
const HIST_PAD: f32 = 8.0;

/// The page's view state: the active tab (`st.tab`), the search (`st.q`), and the open
/// drawer (`st.open`). The mockup remounts the component on every visit, so it starts
/// over; `pages::show` resets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginsView {
    /// 0 installed, 1 available.
    pub tab: usize,
    pub query: String,
    /// The plugin whose drawer is open (`st.open`), by id.
    pub open: Option<String>,
}

/// Whether `p` matches the search (`list`): name and description, case-insensitive.
fn matches(view: &PluginsView, p: &PluginSummary) -> bool {
    let q = view.query.trim().to_lowercase();
    q.is_empty()
        || format!("{} {}", p.name, p.description)
            .to_lowercase()
            .contains(&q)
}

/// The tab's rows, filtered (`list`): the fixture's order otherwise.
fn rows<'a>(ws: &'a WorkspaceState, view: &PluginsView) -> Vec<&'a PluginSummary> {
    let installed = view.tab == 0;
    ws.plugins
        .iter()
        .filter(|p| p.installed == installed && matches(view, p))
        .collect()
}

/// The trust badge: shieldcheck on green when Verified, alert on amber otherwise
/// (`tcls`, `ticon`).
fn trust_badge(trust: PluginTrust) -> (Tone, Icon) {
    match trust {
        PluginTrust::Verified => (Tone::Ok, Icon::Shieldcheck),
        PluginTrust::Unverified => (Tone::Warn, Icon::Alert),
    }
}

/// The permission risk badge (`RISK`).
fn risk_tone(risk: PermissionRisk) -> Tone {
    match risk {
        PermissionRisk::Low => Tone::Ok,
        PermissionRisk::Medium => Tone::Warn,
        PermissionRisk::High => Tone::Err,
    }
}

/// The drawer's Status row (`dr.status`).
fn status_label(p: &PluginSummary) -> &'static str {
    if !p.installed {
        "Not installed"
    } else if p.enabled {
        "Enabled"
    } else {
        "Disabled"
    }
}

pub fn show(ui: &mut Ui, view: &mut PluginsView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        badge::badge(ui, Tone::Neutral, None, RUNTIMES);
    });
    let installed = ws.plugins.iter().filter(|p| p.installed).count();
    let available = ws.plugins.len() - installed;
    let counts = [installed.to_string(), available.to_string()];
    let tabs = [
        Tab::new(TABS[0]).count(counts[0].as_str()),
        Tab::new(TABS[1]).count(counts[1].as_str()),
    ];
    form::tabs(ui, &mut view.tab, &tabs);
    toolbar(ui, view, ws);
    cards(ui, view, ws, &mut intent);
    if let Some(next) = drawer(ui, view, ws) {
        intent = Some(next);
    }
    intent
}

/// The search and the updates badge (`row wrap`): one badge per installed plugin with
/// an update, as the mockup's `{updates} update available`.
fn toolbar(ui: &mut Ui, view: &mut PluginsView, ws: &WorkspaceState) {
    let updates = ws
        .plugins
        .iter()
        .filter(|p| p.installed && !p.update.is_empty())
        .count();
    let parts = 1 + usize::from(updates > 0);
    surface::wrap_row(ui, TOOLBAR_GAP, parts, |part, ui| {
        if part == 0 {
            Input::new(&mut view.query, "Search plugins")
                .placeholder("Search plugins")
                .width(SEARCH_WIDTH)
                .search()
                .show(ui);
            return;
        }
        // `{{updates}} update available`: the binding is its own flex item.
        let noun = if updates == 1 { "update" } else { "updates" };
        let label = format!("{updates}{BINDING}{noun} available");
        let icon = Some(Lead::Icon(Icon::Refresh, 12.0));
        badge::badge(ui, Tone::Info, icon, &label);
    });
}

/// The cards grid (`.g2`): each plugin's name, badges, and actions.
fn cards(ui: &mut Ui, view: &mut PluginsView, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let list = rows(ws, view);
    if list.is_empty() {
        // The mockup's `.g2` is still there, empty, with the page's gap on both sides.
        ui.add_space(PAGE_GAP);
        surface::card(ui, |ui| {
            let note = if view.tab == 0 {
                "No installed plugin matches. Browse Available to add one."
            } else {
                "No available plugin matches your search."
            };
            surface::empty(
                ui,
                Icon::Plugins,
                Tone::Neutral,
                "No plugins found",
                note,
                |_| {},
            );
        });
        return;
    }
    let mut opened: Option<String> = None;
    let mut confirmed: Option<Intent> = None;
    surface::auto_fit(
        ui,
        "plugin-cards",
        list.len(),
        320.0,
        16.0,
        |i, ui, height| {
            let plugin = list[i];
            surface::card(ui, |ui| {
                // A grid row is as tall as its tallest card.
                if let Some(h) = height {
                    ui.set_min_height(h - 2.0 * CARD_BORDER);
                }
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, CARD_GAP);
                    top_row(ui, CARD_HEAD, CARD_GAP, |ui| {
                        surface::ico(ui, Tone::Neutral, Icon::Plugins, CARD_ICO, CARD_ICON);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            // `.col.grow`: the text wraps short of the switch.
                            if plugin.installed {
                                ui.set_max_width(ui.available_width() - SWITCH_WIDTH - CARD_GAP);
                            }
                            if row_button(ui, &plugin.name, 14.0, 600.0).clicked() {
                                opened = Some(plugin.id.clone());
                            }
                            let caption =
                                format!("{} \u{b7} v{}", plugin.publisher, plugin.version);
                            text::text(ui, typography::T_CAP, p.text3, &caption);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if plugin.installed {
                                // `plugAct(id, 'toggle')`: the workspace refuses enabling a
                                // plugin with ungranted permissions.
                                let mut on = plugin.enabled;
                                if form::switch(ui, &mut on, &format!("Enable {}", plugin.name))
                                    .changed()
                                {
                                    confirmed = Some(Intent::PluginAction {
                                        id: plugin.id.clone(),
                                        action: PluginAction::Toggle,
                                    });
                                }
                            }
                        });
                    });
                    text::text(ui, typography::T_SUB, p.text2, &plugin.description);
                    let badge_count = usize::from(true)
                        + usize::from(true)
                        + usize::from(true)
                        + usize::from(plugin.pinned)
                        + usize::from(!plugin.update.is_empty());
                    surface::wrap_row(ui, BADGE_GAP, badge_count, |i, ui| match i {
                        0 => {
                            badge::badge(ui, Tone::Neutral, None, plugin.runtime.label());
                        }
                        1 => {
                            let (tone, icon) = trust_badge(plugin.trust);
                            badge::badge(
                                ui,
                                tone,
                                Some(Lead::Icon(icon, 12.0)),
                                plugin.trust.label(),
                            );
                        }
                        2 => {
                            badge::badge(ui, Tone::Neutral, None, &plugin.channel);
                        }
                        3 if plugin.pinned => {
                            badge::badge(
                                ui,
                                Tone::Neutral,
                                Some(Lead::Icon(Icon::Pin, 11.0)),
                                "Version pinned",
                            );
                        }
                        _ => {
                            let label = format!("Update{BINDING}{}", plugin.update);
                            badge::badge(ui, Tone::Info, None, &label);
                        }
                    });
                    surface::row(ui, 28.0, SPACE_2, |ui| {
                        if Button::new("Details").small().show(ui).clicked() {
                            opened = Some(plugin.id.clone());
                        }
                        if plugin.installed
                            && !plugin.update.is_empty()
                            && Button::new("Review update")
                                .small()
                                .primary()
                                .show(ui)
                                .clicked()
                        {
                            confirmed = Some(Intent::Confirm(Confirmation::UpdatePlugin(
                                plugin.id.clone(),
                            )));
                        }
                        if !plugin.installed
                            && Button::new("Review and install")
                                .small()
                                .primary()
                                .show(ui)
                                .clicked()
                        {
                            confirmed = Some(Intent::Confirm(Confirmation::InstallPlugin(
                                plugin.id.clone(),
                            )));
                        }
                    });
                });
            });
        },
    );
    if let Some(id) = opened {
        view.open = Some(id);
    }
    if let Some(next) = confirmed {
        *intent = Some(next);
    }
}

/// The details drawer of `view.open` (`dr`): its facts, the permissions, the resource
/// limits, the version history, and the footer's Uninstall / pin / Close.
fn drawer(ui: &mut Ui, view: &mut PluginsView, ws: &WorkspaceState) -> Option<Intent> {
    let id = view.open.clone()?;
    let Some(plugin) = ws.plugins.iter().find(|p| p.id == id) else {
        view.open = None;
        return None;
    };
    let p = theme::palette(ui);
    let mut close = false;
    let mut confirmed: Option<Intent> = None;
    let mut action: Option<Intent> = None;
    let id = Id::unique("plugin-details");
    let response = overlay::drawer_sized(ui.ctx(), id, DRAWER_WIDTH, |ui| {
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            surface::ico(ui, Tone::Neutral, Icon::Plugins, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - DRAWER_CLOSE;
            ui.allocate_ui_with_layout(
                vec2(width, DRAWER_HEAD),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::rich(ui, typography::T_BODY, p.text, &[Run::bold(&plugin.name)]);
                    let caption = format!("v{} \u{b7} {}", plugin.version, plugin.runtime.label());
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                },
            );
            let x = button::icon_button(ui, Icon::X, DRAWER_ICON);
            button_name(&x, "Close");
            if x.clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            text::text(ui, typography::T_BODY, p.text, &plugin.description);
            if plugin.trust == PluginTrust::Unverified {
                surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
                    surface::callout_text(ui, &[Run::plain(UNVERIFIED_NOTE)]);
                });
            }
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Publisher", &plugin.publisher);
                let identity = match plugin.trust {
                    PluginTrust::Verified => "Verified signature",
                    PluginTrust::Unverified => "Unverified",
                };
                kv.text("Identity", identity);
                kv.text("Channel", &plugin.channel);
                kv.text("Status", status_label(plugin));
                kv.text("Dependencies", &plugin.dependencies);
            });
            // Permissions: a checkbox per permission with its risk caption and
            // badge, disabled while not installed.
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, GROUP_GAP);
                section_title(ui, "Permissions");
                for perm in &plugin.permissions {
                    perm_row(ui, plugin, perm, &mut confirmed);
                }
                text::text(
                    ui,
                    typography::T_CAP,
                    p.text3,
                    "Nothing is granted silently. Turning a permission off applies on \
                         the next run.",
                );
            });
            // Resource limits: the CPU and memory sliders, disabled while not
            // installed.
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, LIMIT_GAP);
                section_title(ui, "Resource limits");
                let cpu_value = format!("{}%", plugin.cpu_limit);
                let mut cpu = plugin.cpu_limit as f32;
                let label = [Run::plain("CPU limit: "), Run::bold(&cpu_value)];
                form::field(ui, &label, |ui| {
                    ui.add_enabled_ui(plugin.installed, |ui| {
                        form::range(
                            ui,
                            &format!("CPU limit: {cpu_value}"),
                            &mut cpu,
                            5.0,
                            100.0,
                            5.0,
                        );
                    });
                });
                if cpu as u32 != plugin.cpu_limit {
                    action = Some(Intent::PluginAction {
                        id: plugin.id.clone(),
                        action: PluginAction::Cpu(cpu as u32),
                    });
                }
                let ram_value = format!("{} MB", plugin.memory_limit_mb);
                let mut ram = plugin.memory_limit_mb as f32;
                let label = [Run::plain("Memory limit: "), Run::bold(&ram_value)];
                form::field(ui, &label, |ui| {
                    ui.add_enabled_ui(plugin.installed, |ui| {
                        form::range(
                            ui,
                            &format!("Memory limit: {ram_value}"),
                            &mut ram,
                            64.0,
                            2048.0,
                            64.0,
                        );
                    });
                });
                if ram as u32 != plugin.memory_limit_mb {
                    action = Some(Intent::PluginAction {
                        id: plugin.id.clone(),
                        action: PluginAction::Memory(ram as u32),
                    });
                }
            });
            // Version history: the current version marked, the rest offered a
            // rollback.
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, GROUP_GAP);
                section_title(ui, "Version history");
                for v in &plugin.history {
                    history_row(ui, plugin, v, &mut confirmed);
                }
            });
        });
        overlay::drawer_footer_split(ui, |ui, spare| {
            // Uninstall, `.sp`, Pin, Close.
            if plugin.installed
                && Button::new("Uninstall")
                    .kind(button::Kind::Danger)
                    .show(ui)
                    .clicked()
            {
                confirmed = Some(Intent::Confirm(Confirmation::UninstallPlugin(
                    plugin.id.clone(),
                )));
            }
            ui.add_space(spare);
            let pin_label = if plugin.pinned {
                "Unpin version"
            } else {
                "Pin version"
            };
            if Button::new(pin_label)
                .enabled(plugin.installed)
                .show(ui)
                .clicked()
            {
                action = Some(Intent::PluginAction {
                    id: plugin.id.clone(),
                    action: PluginAction::Pin,
                });
            }
            if Button::new("Close").primary().show(ui).clicked() {
                close = true;
            }
        });
    });
    if close || response.should_close() {
        view.open = None;
    }
    if let Some(next) = action {
        return Some(next);
    }
    confirmed
}

/// A `.row` `height` high whose items hang from its top (`align-items:flex-start`).
fn top_row(ui: &mut Ui, height: f32, gap: f32, add: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        add(ui);
    });
}

/// `<b style="font-size:13px">` heading a drawer section.
fn section_title(ui: &mut Ui, title: &str) {
    let p = theme::palette(ui);
    text::rich(ui, typography::T_BODY13, p.text, &[Run::bold(title)]);
}

/// One permission row: the checkbox, label with `Risk: …`, and the risk badge, in a
/// bordered box (`label.chk` with `padding:8px 10px`, radius 8).
fn perm_row(
    ui: &mut Ui,
    plugin: &PluginSummary,
    perm: &PluginPermission,
    confirmed: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    let mut toggled = false;
    let boxed = Frame::new()
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(PERM_RADIUS))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            top_row(ui, PERM_LINE, SPACE_2, |ui| {
                let mut checked = perm.granted;
                let check = form::checkbox(ui, &mut checked, plugin.installed);
                check.widget_info(|| {
                    eframe::egui::WidgetInfo::selected(
                        eframe::egui::Role::CheckBox,
                        plugin.installed,
                        perm.granted,
                        &perm.label,
                    )
                });
                toggled = check.clicked();
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::text(ui, PERM_TEXT, p.text, &perm.label);
                    let caption = format!("Risk: {}", perm.risk.label());
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    badge::badge(ui, risk_tone(perm.risk), None, perm.risk.label());
                });
            });
        });
    // A click anywhere else in the box counts too, as on a `<label>`. The checkbox sits
    // above this and keeps its own click, so one click asks once.
    if plugin.installed {
        let id = ui.scope_id().with(("permission", &perm.id));
        toggled |= ui.interact(boxed.response.rect, id, Sense::CLICK).clicked();
    }
    if toggled {
        *confirmed = Some(Intent::PluginAction {
            id: plugin.id.clone(),
            action: PluginAction::Permission(perm.id.clone()),
        });
    }
}

/// One history row (`hist`): the version in mono, Current when it is, Roll back and pin
/// otherwise, 8px above and below and a line under.
fn history_row(ui: &mut Ui, plugin: &PluginSummary, version: &str, confirmed: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let roll = plugin.installed && version != plugin.version;
    let height = if roll { 28.0 } else { 20.0 };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(HIST_PAD);
        surface::row(ui, height, 10.0, |ui| {
            text::text(ui, T_MONO, p.text, version);
            if version == plugin.version {
                badge::badge(ui, Tone::Ok, None, "Current");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if roll
                    && Button::new("Roll back and pin")
                        .icon(Icon::Undo, 13.0)
                        .small()
                        .show(ui)
                        .clicked()
                {
                    *confirmed = Some(Intent::Confirm(Confirmation::RollBackPlugin {
                        id: plugin.id.clone(),
                        version: version.to_owned(),
                    }));
                }
            });
        });
        ui.add_space(HIST_PAD);
        surface::hr(ui);
    });
}

/// The drawer's unverified callout (`dr.callout warn`).
const UNVERIFIED_NOTE: &str = "This plugin is not signed by MigrateX. Its output is \
     treated as untrusted and no permission is granted by default.";

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Context, Event, FullOutput, Modifiers, PointerButton, RawInput, Rect, ThemePreference,
        UiBuilder, pos2, vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (`Plugins.dc.html` `$preview`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut PluginsView,
        ws: &WorkspaceState,
        events: Vec<Event>,
    ) -> (FullOutput, Option<Intent>) {
        run_at(ctx, view, ws, PAGE, events)
    }

    fn run_at(
        ctx: &Context,
        view: &mut PluginsView,
        ws: &WorkspaceState,
        width: f32,
        events: Vec<Event>,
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

    fn texts_of(view: &mut PluginsView, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut PluginsView, ws: &WorkspaceState) -> Vec<Shape> {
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
        view: &mut PluginsView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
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

    /// The 28px small buttons of the page body, top to bottom then left to right.
    fn body_buttons(view: &mut PluginsView, ws: &WorkspaceState) -> Vec<Rect> {
        let mut rs: Vec<Rect> = rects(&shapes(view, ws))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 28.0).abs() <= 0.5 && r.width() > 40.0)
            .collect();
        rs.sort_by(|a, b| {
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        rs.dedup();
        rs
    }

    // ---- filtering ---------------------------------------------------------

    /// `list`: the tabs split installed from available; the search narrows both by
    /// name and description, case-insensitively.
    #[test]
    fn the_tabs_and_search_filter_the_plugins() {
        let w = ws();
        let state = w.state();
        let mut view = PluginsView::default();
        assert_eq!(rows(state, &view).len(), 4, "four installed");
        view.tab = 1;
        assert_eq!(rows(state, &view).len(), 3, "three available");
        view.query = "wsl".into();
        assert_eq!(rows(state, &view).len(), 1);
        assert_eq!(rows(state, &view)[0].name, "wsl-distro-export");
        view.query = "  WSL ".into();
        assert_eq!(
            rows(state, &view).len(),
            1,
            "the search is case-insensitive"
        );
        view.query = "pg_dump".into();
        assert!(
            rows(state, &view).is_empty(),
            "available has no postgres-dump"
        );
        view.tab = 0;
        view.query = "pg_dump".into();
        assert_eq!(rows(state, &view).len(), 1, "installed has postgres-dump");
        view.query = "nope".into();
        assert!(rows(state, &view).is_empty());
    }

    // ---- rendering ---------------------------------------------------------

    /// The default page: the header, the two tabs with their counts, the search and
    /// the updates badge, and the four installed plugins with their badges.
    #[test]
    fn the_installed_tab_draws_the_plugins() {
        let w = ws();
        let state = w.state();
        let view = &mut PluginsView::default();
        let t = texts_of(view, state);
        for label in [
            "Plugin Manager",
            "Native Rust \u{b7} WebAssembly \u{b7} External process",
            "Installed",
            "4",
            "Available",
            "3",
            "Search plugins",
            "1",
            "update available",
            "winget-installer",
            "MigrateX Core \u{b7} v1.4.2",
            "vscode-extension-sync",
            "postgres-dump",
            "docker-image-exporter",
            "Community \u{b7} harbor-labs \u{b7} v0.3.0-beta",
            "Verified",
            "Unverified",
            "Stable",
            "Beta",
            "Version pinned",
            "Update",
            "0.3.1-beta",
            "Details",
            "Review update",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
    }

    /// The Available tab lists the marketplace plugins and offers Review and install.
    #[test]
    fn the_available_tab_offers_installs() {
        let w = ws();
        let state = w.state();
        let view = &mut PluginsView {
            tab: 1,
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        for label in [
            "jetbrains-settings",
            "wsl-distro-export",
            "sql-server-backup",
            "Review and install",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        assert!(
            !t.iter().any(|s| s == "Review update"),
            "nothing available has an update"
        );
    }

    /// A search that matches nothing draws the mockup's empty state, worded per tab.
    #[test]
    fn an_empty_search_draws_the_empty_state() {
        let w = ws();
        let state = w.state();
        let view = &mut PluginsView {
            query: "nope".into(),
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "No plugins found"));
        assert!(
            t.iter()
                .any(|s| s == "No installed plugin matches. Browse Available to add one.")
        );
        let view = &mut PluginsView {
            tab: 1,
            query: "nope".into(),
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        assert!(
            t.iter()
                .any(|s| s == "No available plugin matches your search.")
        );
    }

    /// The drawer shows the facts, the permissions with their risks, the limits and
    /// the history; the unverified plugin raises the warn callout.
    #[test]
    fn the_drawer_shows_the_plugin_details() {
        let w = ws();
        let state = w.state();
        let view = &mut PluginsView {
            open: Some("pl1".into()),
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        for label in [
            "winget-installer",
            "v1.4.2 \u{b7} Native Rust",
            "Publisher",
            "MigrateX Core",
            "Identity",
            "Verified signature",
            "Channel",
            "Status",
            "Enabled",
            "Dependencies",
            "winget 1.8 (detected)",
            "Permissions",
            "Run installers with administrator approval per run",
            "Risk: high",
            "high",
            "low",
            "Nothing is granted silently. Turning a permission off applies on the next \
             run.",
            "Resource limits",
            "CPU limit: 25%",
            "Memory limit: 256 MB",
            "Version history",
            "1.4.2",
            "Current",
            "1.3.9",
            "Roll back and pin",
            "Uninstall",
            "Unpin version",
            "Close",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        // The unverified one raises the callout and shows Unverified as its identity.
        let view = &mut PluginsView {
            open: Some("pl4".into()),
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == UNVERIFIED_NOTE));
        assert!(t.iter().any(|s| s == "Unverified"));
        assert!(t.iter().any(|s| s == "Disabled"));
    }

    /// After an uninstall the plugin stays in the list, and the drawer shows its
    /// Not installed state (`dr.status`): no permission is granted by default.
    #[test]
    fn the_drawer_shows_an_uninstalled_plugin() {
        let mut w = ws();
        w.apply_plugin_action("pl3", &PluginAction::Uninstall);
        let state = w.state();
        let view = &mut PluginsView {
            open: Some("pl3".into()),
            ..PluginsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Not installed"));
        let pl3 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl3")
            .expect("pl3 is in the fixture");
        assert!(
            pl3.permissions.iter().all(|p| !p.granted),
            "uninstall revokes the permissions"
        );
        // pl3's switch is gone with the uninstall: the other three installed plugins
        // still carry theirs.
        let switches = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .count();
        assert_eq!(switches, 3, "pl3's switch is gone after the uninstall");
    }

    // ---- actions -----------------------------------------------------------

    /// A card's Details opens the drawer; the unverified card's Review and install
    /// asks the shell for the install confirmation.
    #[test]
    fn the_card_actions_reach_the_shell() {
        let w = ws();
        let state = w.state();
        // The Available tab: three cards, each with Details then Review and install.
        let view = &mut PluginsView {
            tab: 1,
            ..PluginsView::default()
        };
        let buttons = body_buttons(view, state);
        assert_eq!(buttons.len(), 6, "three cards, Details and install each");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, None, "Details opened the drawer");
        assert_eq!(view.open.as_deref(), Some("pl5"));
        view.open = None;
        let intent = click(view, state, buttons[1].center());
        assert_eq!(
            intent,
            Some(Intent::Confirm(Confirmation::InstallPlugin(
                "pl5".to_owned()
            )))
        );
    }

    /// The installed card's Review update asks for the update confirmation.
    #[test]
    fn the_review_update_reaches_the_shell() {
        let w = ws();
        let state = w.state();
        // The Installed tab: pl4 is its fourth card, with Details then Review update.
        let view = &mut PluginsView::default();
        let buttons = body_buttons(view, state);
        // pl1..pl3 have Details only; pl4 has Details and Review update.
        assert_eq!(buttons.len(), 5, "four Details, one Review update");
        let intent = click(view, state, buttons[4].center());
        assert_eq!(
            intent,
            Some(Intent::Confirm(Confirmation::UpdatePlugin(
                "pl4".to_owned()
            )))
        );
    }

    /// The switch toggles through the workspace: enabling pl4 is refused while its
    /// permissions are ungranted (SECURITY.md 9.2).
    #[test]
    fn the_workspace_refuses_enabling_ungranted_plugins() {
        let mut w = ws();
        let notice = w.apply_plugin_action("pl4", &PluginAction::Toggle);
        let notice = notice.expect("the refusal is loud");
        assert!(notice.text.contains("ungranted permissions"));
        let state = w.state();
        let pl4 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl4")
            .expect("pl4 is in the fixture");
        assert!(!pl4.enabled, "the refusal left it disabled");
    }

    /// The workspace applies the plugin actions: install starts disabled, update
    /// keeps the old version in the history, roll back pins, uninstall revokes every
    /// permission. Each raises the mockup's toast.
    #[test]
    fn the_workspace_applies_the_plugin_actions() {
        let mut w = ws();
        let notice = w
            .apply_plugin_action("pl5", &PluginAction::Install)
            .expect("toast");
        assert_eq!(
            notice.text,
            "jetbrains-settings installed with the permissions you reviewed."
        );
        assert_eq!(
            notice.kind,
            crate::application::services::workspace::EventKind::Ok
        );
        let state = w.state();
        let pl5 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl5")
            .expect("pl5 is in the fixture");
        assert!(pl5.installed);
        assert!(
            !pl5.enabled,
            "installed disabled, permissions to review first"
        );

        let notice = w
            .apply_plugin_action("pl4", &PluginAction::Update)
            .expect("toast");
        assert_eq!(
            notice.text,
            "docker-image-exporter updated. Roll back is available."
        );
        let state = w.state();
        let pl4 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl4")
            .expect("pl4 is in the fixture");
        assert_eq!(pl4.version, "0.3.1-beta");
        assert!(pl4.update.is_empty());
        assert!(pl4.history.contains(&"0.3.0-beta".to_owned()));

        let notice = w
            .apply_plugin_action("pl4", &PluginAction::RollBack("0.3.0-beta".into()))
            .expect("toast");
        assert_eq!(
            notice.text,
            "docker-image-exporter rolled back to v0.3.0-beta and pinned."
        );
        let state = w.state();
        let pl4 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl4")
            .expect("pl4 is in the fixture");
        assert_eq!(pl4.version, "0.3.0-beta");
        assert!(pl4.pinned, "the rollback pins");

        assert!(
            w.apply_plugin_action("pl5", &PluginAction::Uninstall)
                .is_none(),
            "uninstall is silent"
        );
        let state = w.state();
        let pl5 = state
            .plugins
            .iter()
            .find(|p| p.id == "pl5")
            .expect("pl5 is in the fixture");
        assert!(!pl5.installed);
        assert!(
            pl5.permissions.iter().all(|p| !p.granted),
            "uninstall revokes the permissions"
        );
    }

    // ---- edge boxes --------------------------------------------------------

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

    /// Edge (`board_probe.py Plugins.dc.html 1176`): boxes to 0.1.
    #[test]
    fn the_cards_match_edge() {
        let ws = ws();
        let s = shapes(&mut PluginsView::default(), ws.state());
        assert_boxes(
            "installed",
            &s,
            &[
                // The search, the updates badge beside it.
                [0.0, 166.0, 260.0, 32.0],
                [268.0, 172.0, 134.69, 20.0],
                // Three columns, a row's cards as tall as its tallest.
                [0.0, 218.0, 373.33, 210.0],
                [389.33, 218.0, 373.33, 210.0],
                [0.0, 444.0, 373.33, 210.0],
                [17.0, 235.0, 32.0, 32.0],
                [320.33, 235.0, 36.0, 20.0],
                [17.0, 327.0, 81.47, 20.0],
                [17.0, 353.0, 117.05, 20.0],
                [17.0, 579.0, 118.13, 20.0],
                [89.45, 609.0, 113.27, 28.0],
            ],
        );
    }

    /// Edge with a search nothing matches (`--replace "q: ''" "q: 'zzz'"`).
    #[test]
    fn the_empty_grid_matches_edge() {
        let ws = ws();
        let view = &mut PluginsView {
            query: "zzz".into(),
            ..PluginsView::default()
        };
        assert_boxes(
            "empty",
            &shapes(view, ws.state()),
            &[[0.0, 238.0, 1152.0, 176.0], [556.0, 279.0, 40.0, 40.0]],
        );
    }

    /// Edge with a drawer open (`--replace "open: ''" "open: 'pl1'"`): 480 wide,
    /// Uninstall at the left of the footer, the history newest first.
    #[test]
    fn the_drawer_matches_edge() {
        let ws = ws();
        let view = &mut PluginsView {
            open: Some(ws.state().plugins[0].id.clone()),
            ..PluginsView::default()
        };
        let s = shapes(view, ws.state());
        // The test window is 312 wider than the page.
        let left = PAGE + 312.0 - 480.0;
        assert_boxes(
            "drawer",
            &s,
            &[
                [left + 17.0, 16.0, 32.0, 32.0],
                // The permission boxes and their checkboxes.
                [left + 17.0, 317.0, 447.0, 52.0],
                [left + 17.0, 375.0, 447.0, 52.0],
                [left + 28.0, 326.0, 16.0, 16.0],
                [left + 17.0, 2956.0, 79.97, 32.0],
                [left + 282.8, 2956.0, 111.89, 32.0],
                [left + 402.69, 2956.0, 61.31, 32.0],
                // Below the permissions: the first Roll back button.
                [left + 317.28, 690.0, 146.72, 28.0],
            ],
        );
        let find = |label: &str| crate::ui::pages::test_support::text(&s, label);
        let value = find("MigrateX Core").min;
        assert!((value.x - (left + 193.0)).abs() <= 0.1, "{value:?}");
        assert!((value.y - 130.0).abs() <= 0.1, "{value:?}");
        // Version history: the current version first.
        assert!(find("1.4.2").min.y < find("1.3.9").min.y);
    }

    /// Edge with the unverified plugin's drawer (`--replace "open: ''"
    /// "open: 'pl4'"`): the callout pushes the facts down.
    #[test]
    fn the_unverified_drawer_matches_edge() {
        let ws = ws();
        let view = &mut PluginsView {
            open: Some(ws.state().plugins[3].id.clone()),
            ..PluginsView::default()
        };
        let s = shapes(view, ws.state());
        let left = PAGE + 312.0 - 480.0;
        assert_boxes(
            "unverified",
            &s,
            &[
                [left + 17.0, 117.0, 447.0, 62.0],
                [left + 299.94, 2956.0, 94.75, 32.0],
            ],
        );
        let at = crate::ui::pages::test_support::text(&s, "Publisher").min;
        assert!((at.y - 208.0).abs() <= 0.1, "{at:?}");
    }

    /// A permission box is a `<label>`: its words and its checkbox each ask once, and
    /// nothing asks while the plugin is not installed.
    #[test]
    fn a_permission_box_toggles_from_anywhere_in_it() {
        let ws = ws();
        let state = ws.state();
        let plugin = &state.plugins[0];
        let want = Some(Intent::PluginAction {
            id: plugin.id.clone(),
            action: PluginAction::Permission(plugin.permissions[0].id.clone()),
        });
        let view = &mut PluginsView {
            open: Some(plugin.id.clone()),
            ..PluginsView::default()
        };
        let s = shapes(view, state);
        let words = crate::ui::pages::test_support::text(&s, &plugin.permissions[0].label);
        assert_eq!(click(view, state, words.center()), want, "words");
        let left = PAGE + 312.0 - 480.0;
        let checkbox = pos2(left + 36.0, 334.0);
        assert_eq!(click(view, state, checkbox), want, "checkbox");
        let available = state.plugins.iter().find(|p| !p.installed).expect("one");
        let view = &mut PluginsView {
            tab: 1,
            open: Some(available.id.clone()),
            ..PluginsView::default()
        };
        let s = shapes(view, state);
        let words = crate::ui::pages::test_support::text(&s, &available.permissions[0].label);
        assert_eq!(click(view, state, words.center()), None, "not installed");
    }

    /// Edge at the 672px page: a caption too long for its column wraps short of the
    /// switch, and the card's rows move down (`.col.grow`).
    #[test]
    fn a_long_publisher_line_wraps_at_672() {
        let ctx = ctx();
        let ws = ws();
        let view = &mut PluginsView::default();
        run_at(&ctx, view, ws.state(), 672.0, vec![]);
        let (out, _) = run_at(&ctx, view, ws.state(), 672.0, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let painted = texts(&s);
        let caption = painted
            .iter()
            .find(|t| t.0.starts_with("Community"))
            .expect("the caption")
            .1;
        // Edge: two lines in a 206px column; `Review update` 28px high at y=643.
        assert!((caption.height() - 32.0).abs() <= 0.5, "{caption:?}");
        assert!(caption.width() <= 206.0, "{caption:?}");
        assert!(
            rects(&s)
                .iter()
                .any(|r| (r.rect.top() - 643.0).abs() <= 0.1 && r.rect.height() == 28.0),
            "no button row at 643"
        );
    }
}
