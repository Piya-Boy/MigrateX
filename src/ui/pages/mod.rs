//! One module per application page.

pub mod dashboard;
pub mod device_details;
pub mod devices;
pub mod discovery;
pub mod jobs;
pub mod migration;
pub mod notifications;
pub mod packages;
pub mod plugins;
pub mod reports;
pub mod settings;
#[cfg(test)]
pub mod test_support;

use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use crate::application::services::workspace::{
    ConflictResolution, Decision, DeviceKind, DeviceSummary, Method, NewDevice, PluginAction,
    Setting, SettingFlag, WorkspaceState,
};
use crate::ui::components::badge::Tone;
use crate::ui::components::{form, measure_size, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{SPACE_1, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

/// What a page asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Go(Route),
    /// Start the wizard over (`newMigration`).
    NewMigration,
    SetPaused {
        job: String,
        paused: bool,
    },
    /// Stop a running job as if its connection were lost (`jobAct(id, 'interrupt')`).
    InterruptJob(String),
    /// Cancel a running, paused, interrupted or failed job (`jobAct(id, 'cancel')`),
    /// once confirmed.
    CancelJob(String),
    /// Follow this job on Migration Progress (`focus`).
    FocusJob(String),
    /// Follow this job and open its wizard page, Migration Progress or Recovery (`focus`,
    /// then `go`).
    OpenJob {
        job: String,
        sub: &'static str,
    },
    /// Validate the last checkpoint of this recoverable job (`run('rec')`).
    ValidateCheckpoint(String),
    /// Start a queued job ahead of its turn (Job Center's Start now).
    StartQueued(String),
    /// Run a failed job again from its last checkpoint (Job Center's Retry).
    RetryJob(String),
    /// Move a queued job one place earlier or later.
    MoveQueued {
        job: String,
        later: bool,
    },
    /// Allow this many jobs to run at once (Parallel jobs).
    SetParallel(u8),
    /// Retry a failed item of a job from the local package cache (`retryItem`).
    RetryItem {
        job: String,
        item: String,
    },
    /// Verify this finished job on the destination (`run('verify')`).
    VerifyJob(String),
    /// Show this job on Recovery, its checkpoint not validated (`focus`, `resetSim`).
    PickRecovery(String),
    /// Resume this job from its validated checkpoint and follow it (`resumeFrom`).
    ResumeFrom(String),
    /// Run the simulation at 1× or 4× (`speed`).
    SetSpeed(u32),
    /// An info toast with this text (`toast(msg, 'info')`).
    Inform(&'static str),
    /// Ask before acting (`confirm`); the shell words the dialog from the state.
    Confirm(Confirmation),
    /// Run the read-only diagnostics of this device (`run('diag')`).
    StartDiagnostics(String),
    /// Connect or disconnect this device from Device Manager (`devAct(id, 'toggle')`).
    ToggleDevice(String),
    /// Remove this device's trust once confirmed (`devAct(id, 'untrust')`): it is gone
    /// until it is paired again.
    UntrustDevice(String),
    /// Add a device entered by hand in Add device (`addDevice`). It stays untrusted and
    /// offline until it is paired (`SECURITY.md` §5.2).
    AddDevice(NewDevice),
    /// Scan the local network for MigrateX devices (`run('disc')`, Scan network / Scan
    /// again). Discovery only lists hosts; it never connects or installs anything.
    StartDiscovery,
    /// Answer the waiting pairing request: whether both screens show the same code.
    AnswerPairing(bool),
    /// Turn "Allow this PC to be found" on or off.
    SetDiscoverable(bool),
    /// Drop this discovered host without pairing it (`unfound`, Ignore). Another scan
    /// finds it again.
    IgnoreFound(String),
    /// Start pairing with this discovered host (`pair`). The request with its code
    /// follows in the workspace.
    StartPairing(String),
    /// Select this device and open its details (`selDev`, then `openDev`).
    OpenDevice(String),
    /// Select this device and run its read-only diagnostics from Device Manager
    /// (`selDev`, `resetSim('diag')`, then `go('devices', 'diagnostics')`).
    OpenDiagnostics(String),
    /// Show this device on Details (the page's Device select, `selDev`).
    SelectDevice(String),
    /// Start a new migration from this device (Details' Use as source, `useSrc`).
    MigrateFrom(String),
    /// Start a new migration to this device (Use as destination, `useDst`).
    MigrateTo(String),
    /// Point the wizard at this device and open its Application Scanner (Snapshot's
    /// Open Application Scanner, `rescan`: `setSrc`, then `go('migration', 'scan')`).
    ScanSource(String),
    /// Validate the package for this destination (`run('val')`, Validate again).
    StartValidation(Option<String>, bool),
    /// Forget the validation run: what it checked changed.
    ResetValidation,
    /// The source changed (`setSrc`): forget its diagnostics and scan.
    SourceChanged,
    /// Scan this device from the start (`run('scan')`, Scan again).
    StartScan(String),
    /// Simulate a change on the source after the snapshot (`staleScan`).
    SimulateSourceChange,
    /// Re-read what changed since the snapshot (`revalidate`).
    RevalidateScan,
    /// Select an item, or deselect it (`selectItem`).
    ToggleItem(String),
    /// Select or deselect these items (`selectMany`).
    SetSelected(Vec<String>, bool),
    /// Select what the scan recommends (`selRec`).
    SelectRecommended,
    /// Deselect every item (Clear selection).
    ClearSelection,
    /// Set or clear a selected item's method (`setMethod`).
    SetMethod(String, Option<Method>),
    /// Give unset rows their recommended method (`applyRec`).
    ApplyRecommendedMethods,
    /// Install or skip a dependency on the destination (`setDep`).
    SetDependency(String, Decision),
    /// Approve installing these dependencies (`approveDeps`).
    ApproveDependencies(Vec<String>),
    /// Resolve a conflict (`setConf`).
    SetConflict(String, ConflictResolution),
    /// Give every unresolved conflict its safest resolution (`safest`).
    ResolveSafest,
    /// Start the migration the user confirmed (`startJob`).
    StartMigration,
    /// Fill the Package step's passphrase with a generated one (`gen`). The passphrase
    /// itself never travels in an intent.
    GeneratePassphrase,
    /// Grant administrator rights for the session (`elevate`).
    GrantElevation,
    /// Run the integrity check of this package again (`pkgAct(id, 'validate')`).
    ValidatePackage(String),
    /// Delete this package from the store once confirmed (`pkgAct(id, 'delete')`):
    /// its file is removed from the store only; the source PC and destinations are not
    /// touched.
    DeletePackage(String),
    /// Copy this drive file into the library (`addPackage`): it lands Unverified until
    /// it is validated.
    ImportPackage(String),
    /// Pick a package folder to import.
    ChooseImport,
    /// Copy this package to a destination (`ex.run`), optionally re-verifying the copy
    /// with SHA-256. The package stays encrypted; the passphrase is never exported.
    ExportPackage {
        id: String,
        to: String,
        verify: bool,
    },
    /// Turn Do not disturb on or off (`setting('dnd', …)`): toasts hide, notifications
    /// still arrive here, and important items stay pinned.
    SetDoNotDisturb(bool),
    /// Mark this notification read or unread (`notifAct(id, 'read' | 'unread')`).
    SetNotificationRead {
        id: String,
        unread: bool,
    },
    /// Mark every notification read (`notifAllRead`).
    MarkAllNotificationsRead,
    /// Pin or unpin this notification (`notifAct(id, 'pin')`).
    ToggleNotificationPin(String),
    /// Delete this notification (`notifAct(id, 'delete')`): it is gone from the list.
    DeleteNotification(String),
    /// Apply one plugin action (`plugAct`): install, toggle, one permission, the
    /// resource limits, pin, or uninstall. Installs and updates have already passed
    /// their review dialog.
    PluginAction {
        id: String,
        action: PluginAction,
    },
    /// Store one Settings dropdown's pick (`setting(k, v)`), refused silently when the
    /// label does not belong to the field.
    SetSetting(Setting, String),
    /// Flip one Settings switch (`setting(k, !v)`), the fields the mockup toggles
    /// directly.
    SetSettingFlag(SettingFlag, bool),
    /// Store what the package store path input holds (`on.storePath`). The page has
    /// already validated it.
    SetStorePath(String),
    /// Put every setting back to the fixture (`resetAll`), once confirmed; the shell
    /// also turns the theme back to light and raises the mockup's toast.
    ResetSettings,
    /// Clear scan cache (`clearCache`): the next scan reads every area again, and a
    /// toast says so.
    ClearScanCache,
    /// Show this Dashboard widget again or take it out (`dashVis`), from the Settings
    /// page's Dashboard card.
    SetWidgetVisibility {
        widget: crate::ui::pages::dashboard::layout::WidgetId,
        shown: bool,
    },
    /// Put the Dashboard's widgets back to their default (`dashReset`), from the same
    /// card.
    ResetDashboardLayout,
    /// Generate this job's report in this format (`ex.run`). Nothing is written to
    /// disk; the shell raises the mockup's toast.
    GenerateReport {
        job: String,
        format: &'static str,
    },
}

/// What a confirmation dialog asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmation {
    /// Start the MigrateX Agent on the wizard's destination (`approveAgent`).
    ApproveAgent,
    /// Put private keys and saved credentials into the package (`toggleSecrets`).
    IncludeSecrets,
    /// Stop backing up what the migration overwrites (`toggleOverwrite`).
    DisableBackups,
    /// Start the migration Final Confirmation approved (`start`).
    StartMigration,
    /// Cancel the job Migration Progress follows (`cancel`).
    CancelJob,
    /// Discard this job's partial data and cancel it (Recovery's `rollback`).
    DiscardJob(String),
    /// Cancel the job a Job Center row names.
    CancelListed(String),
    /// Roll back what the followed job changed on the destination (Results' `rollback`).
    RollBack,
    /// Forget this Device Manager row's trust (`untrust`).
    RemoveTrust(String),
    /// Delete this package from the store (`pkgAct(id, 'delete')`): its file is
    /// removed from the store only; the source PC and destinations are not touched.
    DeletePackage(String),
    /// Install this plugin with the permissions shown in the dialog (`plugAct(id,
    /// 'install')` after review).
    InstallPlugin(String),
    /// Update this plugin after review (`plugAct(id, 'update')`).
    UpdatePlugin(String),
    /// Roll this plugin back to a version in its history and pin it
    /// (`plugAct(id, 'rollback', v)` after review).
    RollBackPlugin { id: String, version: String },
    /// Uninstall this plugin after review (`plugAct(id, 'uninstall')`): its
    /// permissions are revoked and its isolated storage is removed.
    UninstallPlugin(String),
    /// Turn "Allow exporting secrets" on (`tgSecrets`).
    AllowExportingSecrets,
    /// Turn "Allow restoring unverified packages" on (`tgUnver`).
    AllowUnverifiedPackages,
    /// Turn "Allow installing unverified plugins" on (Plugin defaults' `toggleUnver`).
    AllowUnverifiedPlugins,
    /// Restore every setting to its default (`resetAll`).
    RestoreDefaultSettings,
}

/// The pages' view state, kept while the user moves between them.
#[derive(Default)]
pub struct Pages {
    pub dashboard: dashboard::DashboardPage,
    pub devices: devices::DevicesView,
    pub device_details: device_details::DetailsView,
    pub notifications: notifications::NotificationsView,
    pub packages: packages::PackagesView,
    pub plugins: plugins::PluginsView,
    pub reports: reports::ReportsView,
    pub settings: settings::SettingsView,
    pub migration: migration::MigrationPage,
    pub jobs: jobs::JobsView,
}

/// Draws the page for `route` in the shell's `.page` column.
pub fn show(ui: &mut Ui, route: Route, pages: &mut Pages, ws: &WorkspaceState) -> Option<Intent> {
    if route.page != Page::Jobs {
        pages.jobs.leave();
    }
    // The mockup remounts the Devices components on every visit: their views start over.
    if route.page != Page::Devices || route.sub != "manager" {
        pages.devices = devices::DevicesView::default();
    }
    if route.page != Page::Devices || route.sub != "details" {
        pages.device_details = device_details::DetailsView::default();
    }
    // The mockup remounts the Packages component on every visit: its view starts over.
    if route.page != Page::Packages {
        pages.packages = packages::PackagesView::default();
    }
    // Notifications too: the filter and the open drawer do not follow the user out.
    if route.page != Page::Notifications {
        pages.notifications = notifications::NotificationsView::default();
    }
    // The Plugin Manager remounts as well: the tab, the search and the drawer start
    // over on every visit.
    if route.page != Page::Plugins {
        pages.plugins = plugins::PluginsView::default();
    }
    // Settings too: the section nav starts over on General on every visit.
    if route.page != Page::Settings {
        pages.settings = settings::SettingsView::default();
    }
    // Reports remounts as well: the tab, the filter and the export choices start over.
    if route.page != Page::Reports {
        pages.reports = reports::ReportsView::default();
    }
    match route.page {
        Page::Dashboard => dashboard::show(ui, &mut pages.dashboard, ws),
        Page::Migration => migration::show(ui, route, &mut pages.migration, ws),
        Page::Jobs => jobs::show(ui, &mut pages.jobs, ws),
        Page::Packages => packages::show(ui, &mut pages.packages, ws),
        Page::Plugins => plugins::show(ui, &mut pages.plugins, ws),
        Page::Settings => {
            let layout = pages.dashboard.layout.clone();
            settings::show(ui, &mut pages.settings, ws, &layout)
        }
        Page::Reports => reports::show(ui, &mut pages.reports, ws),
        Page::Notifications => notifications::show(ui, &mut pages.notifications, ws),
        Page::Devices if route.sub == "manager" => devices::show(ui, &mut pages.devices, ws),
        Page::Devices if route.sub == "details" => {
            device_details::show(ui, &mut pages.device_details, ws)
        }
        Page::Devices if route.sub == "discovery" => discovery::show(ui, ws),
        Page::Devices if route.sub == "diagnostics" => {
            let selected = Some(ws.selected_device.as_str()).filter(|s| !s.is_empty());
            migration::diagnostics::show(ui, selected, ws, true)
        }
        _ => {
            placeholder(ui, route);
            None
        }
    }
}

/// PLACEHOLDER for the pages not ported yet (roadmap item 1, one slice per mockup): a
/// marked empty state.
fn placeholder(ui: &mut Ui, route: Route) {
    surface::card(ui, |ui| {
        surface::empty(
            ui,
            route.page.icon(),
            Tone::Neutral,
            route.title(),
            "Placeholder: this screen is not built yet.",
            |_| {},
        );
    });
}

/// `.ph`: the title block (`.ph-t`: `h1.t-page`, then `p.t-sub` 4 below), then the
/// actions (`.ph-a`, 8 apart, centered on their tallest) at the end of the row, 16 apart,
/// both at the top (`align-items:flex-start`). When both do not fit, the actions wrap to
/// a line of their own, 16 below, and the title block takes the whole width, wrapping the
/// subtitle (`flex-wrap:wrap`). `actions` runs once hidden to measure. A `.ph-a` that
/// is present but empty still wraps (Edge gives it its own line); a `.ph` without one
/// uses `page_title`.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &[Run<'_>], actions: impl FnMut(&mut Ui)) {
    header(ui, None, title, subtitle, Some(actions));
}

/// A header's `Device` select (`.field` in a row): `devices` by name, `shown` picked.
/// Returns the id the user changed to.
pub(in crate::ui) fn device_picker(
    ui: &mut Ui,
    salt: &str,
    devices: &[&DeviceSummary],
    shown: &str,
) -> Option<String> {
    let p = theme::palette(ui);
    let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
    let mut picked = devices.iter().position(|d| d.id == shown).unwrap_or(0);
    // Edge sizes the select in whole pixels (174 for the fixture's names).
    let width = form::select_width(ui, &names).ceil();
    let label = typography::T_LABEL.galley(ui, "Device", p.text2, None);
    let mut changed = false;
    ui.allocate_ui_with_layout(
        vec2(label.size().x + 6.0 + width, 32.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            text::text(ui, typography::T_LABEL, p.text2, "Device");
            changed =
                form::select(ui, salt, "Device", &mut picked, &names, Some(width), true).changed();
        },
    );
    changed.then(|| devices[picked].id.clone())
}

/// `.ph` whose title block leads with a 40px device tile (Device Details): the tile
/// centers on the title and subtitle, 12px before them.
pub fn page_header_icon(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    subtitle: &[Run<'_>],
    actions: impl FnMut(&mut Ui),
) {
    header(ui, Some(icon), title, subtitle, Some(actions));
}

/// `.ph` with only the title block (no `.ph-a`): nothing wraps under the subtitle.
pub fn page_title(ui: &mut Ui, title: &str, subtitle: &[Run<'_>]) {
    header(ui, None, title, subtitle, None::<fn(&mut Ui)>);
}

fn header(
    ui: &mut Ui,
    icon: Option<Icon>,
    title: &str,
    subtitle: &[Run<'_>],
    actions: Option<impl FnMut(&mut Ui)>,
) {
    let has_actions = actions.is_some();
    let mut actions = actions;
    let p = theme::palette(ui);
    let width = ui.available_width();
    // The tile and its 12px gap (Device Details' `.row` style).
    let lead = icon.map_or(0.0, |_| 40.0 + 12.0);
    let natural = lead
        + typography::T_SUB
            .rich(ui, subtitle, p.text2, None)
            .size()
            .x
            .max(typography::T_PAGE.galley(ui, title, p.text, None).size().x);
    let mut actions = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_2, 0.0);
        if let Some(actions) = actions.as_mut() {
            actions(ui);
        }
    };
    let actions_size = measure_size(ui, ("ph-measure", title), &mut actions);
    // Without a `.ph-a` there is nothing to wrap onto a second line.
    let one_line = !has_actions || natural + SPACE_4 + actions_size.x <= width;
    let block_width = natural.min(width);
    let top = ui.cursor().top();
    let left = ui.cursor().left();
    let block = ui.allocate_ui_with_layout(
        vec2(block_width, 0.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(block_width);
            let wrap = (block_width < natural).then_some(block_width - lead);
            let sub = typography::T_SUB.rich(ui, subtitle, p.text2, wrap);
            // `.ph-t` puts the subtitle 4 under the title; beside a tile they are a
            // `.col` with no gap, and the tile centers on the two lines.
            let mut gap = SPACE_1;
            if let Some(icon) = icon {
                gap = 0.0;
                let title = typography::T_PAGE.galley(ui, title, p.text, None);
                ui.set_min_height(title.size().y + sub.size().y);
                ui.spacing_mut().item_spacing.x = 12.0;
                surface::ico(ui, Tone::Neutral, icon, 40.0, 20.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, gap);
                text::text(ui, typography::T_PAGE, p.text, title);
                let (rect, _) = ui.allocate_exact_size(sub.size(), Sense::hover());
                ui.painter().galley(rect.min, sub, p.text2);
            });
        },
    );
    let actions_rect = if one_line {
        Rect::from_min_size(pos2(left + width - actions_size.x, top), actions_size)
    } else {
        let y = block.response.rect.bottom() + SPACE_4;
        Rect::from_min_size(pos2(left, y), actions_size)
    };
    let mut row = ui.new_child(
        UiBuilder::new()
            .id_salt(("ph-actions", title))
            .max_rect(actions_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    actions(&mut row);
    let bottom = block.response.rect.bottom().max(actions_rect.bottom());
    ui.allocate_rect(
        Rect::from_min_max(pos2(left, top), pos2(left + width, bottom)),
        Sense::hover(),
    );
}

/// A device's tile icon (`d.icon`).
pub fn device_icon(kind: DeviceKind) -> Icon {
    match kind {
        DeviceKind::Desktop => Icon::Devices,
        DeviceKind::Laptop => Icon::Laptop,
        DeviceKind::Server => Icon::Server,
        DeviceKind::Drive => Icon::Drive,
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Align, Context, FullOutput, Layout, RawInput, Rect, ThemePreference, UiBuilder, pos2, vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::texts;

    /// The 1152px page at the 1440 window.
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        route: Route,
        pages: &mut Pages,
        ws: &WorkspaceState,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        run_at(ctx, route, pages, ws, PAGE, events)
    }

    fn run_at(
        ctx: &Context,
        route: Route,
        pages: &mut Pages,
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
            intent = show(&mut col, route, pages, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn texts_of(route: Route, pages: &mut Pages, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, route, pages, ws, vec![]);
        let (out, _) = run(&ctx, route, pages, ws, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    /// Clicks `at` on a settled page, and returns what the click asked for.
    fn click(
        route: Route,
        pages: &mut Pages,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let ctx = ctx();
        run(&ctx, route, pages, ws, vec![]);
        run(&ctx, route, pages, ws, vec![]);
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
            let (_, intent) = run(&ctx, route, pages, ws, events);
            if intent.is_some() {
                return intent;
            }
        }
        None
    }

    fn shapes(ctx: &Context, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let route = Route::new(Page::Devices, "diagnostics");
        let mut pages = Pages::default();
        run_at(ctx, route, &mut pages, ws, width, vec![]);
        let (out, _) = run_at(ctx, route, &mut pages, ws, width, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The Devices group's Diagnostics view shows the Read-only Diagnostics page for
    /// the selected device (the mockup's `selDevice`), under its own title, and its Run
    /// diagnostics starts that device's run. Without a device it names nobody.
    #[test]
    fn device_diagnostics_shows_the_selected_device() {
        let route = Route::new(Page::Devices, "diagnostics");
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        // A state without a selection names nobody; the fixture itself starts with
        // WORKSTATION-OLD selected, as the mockup's `selDevice` does.
        let mut none = state.clone();
        none.selected_device.clear();
        let t = texts_of(route, &mut Pages::default(), &none);
        assert!(t.iter().any(|s| s == "Device Diagnostics"));
        assert!(t.iter().any(|s| s.starts_with("Read-only checks on —")));
        let t = texts_of(route, &mut Pages::default(), state);
        assert!(
            t.iter()
                .any(|s| s.starts_with("Read-only checks on WORKSTATION-OLD"))
        );
        assert!(t.iter().any(|s| s == "Diagnostics have not run yet"));
        let s = shapes(&ctx(), state, PAGE);
        let at = crate::ui::pages::test_support::text(&s, "Run diagnostics").center();
        let intent = click(route, &mut Pages::default(), state, at);
        assert_eq!(intent, Some(Intent::StartDiagnostics("d1".to_owned())));
    }

    /// `pick`: choosing another device selects it and resets the run, as opening the
    /// page from Device Manager does. Offline devices are not offered.
    #[test]
    fn device_diagnostics_picks_among_the_online_devices() {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let route = Route::new(Page::Devices, "diagnostics");
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        let offline = state.devices.iter().find(|d| !d.online).expect("one is");
        let other = state
            .devices
            .iter()
            .find(|d| d.online && d.id != state.selected_device)
            .expect("another");

        let ctx = ctx();
        let pages = &mut Pages::default();
        run(&ctx, route, pages, state, vec![]);
        let click_on = |pages: &mut Pages, label: &str| {
            let (out, _) = run(&ctx, route, pages, state, vec![]);
            let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
            let all: Vec<String> = texts(&s).into_iter().map(|(t, _)| t).collect();
            let at = crate::ui::pages::test_support::text(&s, label).center();
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let mut intent = None;
            for events in [
                vec![Event::PointerMoved(at)],
                vec![button(true)],
                vec![button(false)],
            ] {
                intent = run(&ctx, route, pages, state, events).1.or(intent);
            }
            (intent, all)
        };
        click_on(pages, "WORKSTATION-OLD");
        run(&ctx, route, pages, state, vec![]);
        let (intent, open) = click_on(pages, &other.name);
        assert_eq!(intent, Some(Intent::OpenDiagnostics(other.id.clone())));
        assert!(!open.contains(&offline.name), "{open:?}");
    }

    /// Removing the shown device leaves the select and the page naming one and the
    /// same device that is still there.
    #[test]
    fn device_diagnostics_after_the_shown_device_is_removed() {
        let mut ws = SimulatedWorkspace::new(1);
        let shown = ws.state().selected_device.clone();
        ws.untrust_device(&shown);
        let state = ws.state();
        let next = &state.devices[0];
        assert_eq!(state.selected_device, next.id);
        let s = shapes(&ctx(), state, PAGE);
        let t: Vec<String> = texts(&s).into_iter().map(|(t, _)| t).collect();
        assert!(t.contains(&next.name), "{t:?}");
        let under = format!("Read-only checks on {}", next.name);
        assert!(t.iter().any(|s| s.starts_with(&under)), "{t:?}");
    }

    /// Edge on a finished run (`board_probe.py Diagnostics.dc.html` at 1176 and 696):
    /// the select, then Run again and Copy summary, on the line under the title.
    #[test]
    fn device_diagnostics_header_matches_edge() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.start_diagnostics("d1");
        ws.advance(60);
        // Diagnostics waits for administrator rights part way.
        ws.grant_elevation();
        ws.advance(60);
        for width in [PAGE, 672.0] {
            let s = shapes(&ctx(), ws.state(), width);
            let boxes = crate::ui::pages::test_support::rects(&s);
            for [x, y, w, h] in [
                [45.39, 70.0, 174.0, 32.0],
                [326.42, 70.0, 107.45, 32.0],
                [441.88, 70.0, 140.13, 32.0],
            ] {
                let want = Rect::from_min_size(pos2(x, y), vec2(w, h));
                assert!(
                    boxes.iter().any(|r| {
                        (r.rect.min - want.min).abs().max_elem() <= 0.1
                            && (r.rect.max - want.max).abs().max_elem() <= 0.1
                    }),
                    "{width}: no rect {want:?}"
                );
            }
        }
    }
}
