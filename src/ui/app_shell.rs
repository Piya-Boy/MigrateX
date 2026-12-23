//! Application shell (`design/mockups/Main.dc.html`): the sidebar, the `.top` bar with
//! breadcrumbs, search and menus, the scrolling `.content` area with the active page,
//! and the shell's dialogs.

use eframe::egui::{
    self, Align, Id, Key, Layout, PointerButton, Popup, PopupCloseBehavior, Rect, RectAlign,
    Response, ScrollArea, Sense, ThemePreference, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2,
};

use crate::application::services::workspace::{
    EventKind, JobStatus, NewDeviceError, Notice, PluginAction, PluginSummary, PluginTrust,
    SettingFlag, Workspace, WorkspaceState, generate_passphrase,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::form::Input;
use crate::ui::components::overlay::{self, TipSide};
use crate::ui::components::{Lead, button_name, text};
use crate::ui::navigation::{self, NARROW_WIDTH, Page, Route};
use crate::ui::pages::{self, Confirmation, Intent, Pages, dashboard, discovery, migration};
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::{self, colors, typography};

/// `.top`: 56 high with its bottom border, padding 0 16, children 12 apart.
pub const TOP_HEIGHT: f32 = 56.0;
/// `.content{padding:24px}`; `.page{max-width:1440px}`.
const CONTENT_PADDING: f32 = 24.0;
const PAGE_MAX_WIDTH: f32 = 1440.0;
/// The search box: `flex:1`, 120 to 400 wide, 16px after the breadcrumbs.
const SEARCH_MIN: f32 = 120.0;
const SEARCH_MAX: f32 = 400.0;
/// Top bar menus open `top:38px` under 32px buttons.
const MENU_GAP: f32 = 6.0;

/// `approveAgent`'s body.
const APPROVE_AGENT_BODY: &str = "The agent runs on demand for this migration, listens only on your local network, and stops when the job ends. It can install applications and write files on the destination after your final confirmation.

Nothing is installed permanently.";

/// A shell dialog (`dlg`): About, the Quit confirmation, or a page's confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    About,
    Quit,
    Confirm(Confirmation),
}

/// What the shell shows and which of its transient surfaces are open.
pub struct Shell {
    route: Route,
    /// The wizard step the Migration page returns to (`st.step`).
    step: &'static str,
    /// The route the content area was last scrolled for: a new route starts at the top.
    scrolled_for: Option<Route>,
    collapsed: bool,
    query: String,
    search_open: bool,
    dialog: Option<Dialog>,
    pages: Pages,
    toasts: Vec<Toast>,
    /// The workspace's Do not disturb (`settings.dnd`), mirrored so `tick` can hide
    /// toasts: notifications still arrive on the page, only their popups stop.
    do_not_disturb: bool,
    /// Restore defaults asked for the light theme (`resetAll`'s `setTheme('light')`),
    /// applied on the next frame.
    theme_after_reset: bool,
    /// A press began on the top bar's free space: moving on drags the window.
    bar_press: bool,
}

/// A `.toast` and the seconds it has left (`ttl`).
struct Toast {
    notice: Notice,
    ttl: u64,
}

/// The window controls: three 32px buttons 4 apart.
const WINDOW_CONTROLS_GAP: f32 = 4.0;
const WINDOW_CONTROLS_WIDTH: f32 = 3.0 * 32.0 + 2.0 * WINDOW_CONTROLS_GAP;

/// `.ct-hide` applies at a container width of 980 or less.
const CONNECTION_MIN_BAR: f32 = 980.0;

/// Seconds a toast stays: 5 for one the data raised, 4 for one an action raised.
const TOAST_TICKS: u64 = 5;
const ACTION_TOAST_TICKS: u64 = 4;
/// `gen`'s toast, and the Include secrets confirmation (`toggleSecrets`).
const PASSPHRASE_GENERATED: &str =
    "Passphrase generated. Store it somewhere safe: MigrateX cannot recover it.";
/// Start was reached without Final Confirmation's approval.
/// `cancel`'s confirmation, word for word.
const CANCEL_JOB_BODY: &str = "The job stops at the current checkpoint. Items already written \
     to the destination stay there; MigrateX will not delete them. The source is not affected.";
/// Recovery's `rollback` confirmation, word for word.
const DISCARD_JOB_BODY: &str = "Partially written files in the staging folder are removed and \
     the job is cancelled. Items that completed before the interruption stay on the \
     destination. The source is not touched.";
/// Results' `rollback` confirmation, word for word.
const ROLL_BACK_BODY: &str = "MigrateX restores backed-up files and removes what this job \
     installed or created, using the restore point and backup copies. Files you changed after \
     the job are listed first and are not removed.\n\n(Simulated)";
/// Job Center's `cancel` confirmation, by the job's state, word for word.
const CANCEL_QUEUED_BODY: &str =
    "The job is removed from the queue. Nothing has been changed on either PC.";
const CANCEL_LISTED_BODY: &str = "The job stops at its current checkpoint. Data already written \
     to the destination stays there.";
const ROLLBACK_PLANNED: &str = "Rollback plan prepared (simulated). Review it in the Job Center.";
/// Device Manager's `untrust` confirmation, word for word.
const REMOVE_TRUST_BODY: &str = "The device can no longer take part in migrations until you \
     pair it again. Packages made from it stay in the library.";
/// The delete-package dialog's body, worded from the mockup's `confirm`.
const DELETE_PACKAGE_BODY: &str = "The package file is removed from the store. This cannot \
     be undone. Your source PC and any destination PC are not affected.";
const NOT_APPROVED: &str = "Tick all three statements and type the destination name first.";
const INCLUDE_SECRETS_TITLE: &str = "Include private keys and credentials?";
const LOCAL_INCLUDE_SECRETS_TITLE: &str = "Include detected secrets?";
const LOCAL_INCLUDE_SECRETS_BODY: &str = "Values and files MigrateX detects as secrets will be \
     written into the encrypted package. Anyone with the package and passphrase can use \
     them.\n\nOnly continue if you need them on the destination.";
const INCLUDE_SECRETS_BODY: &str = "Private keys and saved credentials will be written into \
     the encrypted package. Anyone with the package and passphrase can use them.\n\nOnly \
     continue if you need them on the destination.";

/// The Turn off backups confirmation (`toggleOverwrite`).
const DISABLE_BACKUPS_TITLE: &str = "Turn off backups?";
const DISABLE_BACKUPS_BODY: &str = "Files that are overwritten on the destination will not \
     be saved. This cannot be undone from MigrateX.";

/// The uninstall-plugin dialog's body (`Plugins.dc.html` `confirm`).
const UNINSTALL_PLUGIN_BODY: &str = "Its permissions are revoked and its isolated storage \
     is removed. Packages already created with it stay valid.";

/// The Settings page's confirmations (`Settings.dc.html`), word for word. Exporting
/// secrets is danger; unverified packages and plugins likewise; Restore defaults is
/// not.
const ALLOW_EXPORT_SECRETS_TITLE: &str = "Allow exporting secrets?";
const ALLOW_EXPORT_SECRETS_BODY: &str = "Private keys, tokens and saved passwords could \
     be written into packages. They stay encrypted, but anyone with the passphrase can \
     read them.\n\nMigrateX will still ask before each secret is included.";
const LOCAL_ALLOW_EXPORT_SECRETS_BODY: &str = "Values detected as secrets could be \
    written into packages. They stay encrypted, but anyone with the passphrase can read \
    them.\n\nMigrateX will still ask before a package includes them.";
const ALLOW_UNVERIFIED_TITLE: &str = "Allow unverified packages?";
const ALLOW_UNVERIFIED_BODY: &str = "Restoring a package whose integrity was never \
     checked can write corrupted or tampered data to a destination. Validation will no \
     longer be required before restore.";
const ALLOW_UNVERIFIED_PLUGINS_TITLE: &str = "Allow unverified plugins?";
const ALLOW_UNVERIFIED_PLUGINS_BODY: &str = "Unverified plugins are not signed by \
     MigrateX. They still need your approval for every permission, and their output is \
     treated as untrusted.";
const RESTORE_SETTINGS_TITLE: &str = "Restore default settings?";
const RESTORE_SETTINGS_BODY: &str = "All options on this screen return to their defaults. \
     Packages, jobs and devices are not affected.";
/// The mockup's toasts on the Settings page.
const SETTINGS_RESTORED: &str = "Settings restored to defaults.";
const LOCAL_SCAN_CACHE_CLEARED: &str = "The next scan will read everything again.";
const SCAN_CACHE_CLEARED: &str = "Scan cache cleared (simulated).";
/// The Dashboard card's Reset layout, as the Dashboard page words its own toast.
const DASHBOARD_LAYOUT_RESET: &str = "Dashboard layout reset to default.";

/// The install dialog's permission and limits text (`grantText`): what is requested,
/// at what risk, and under what limits.
fn grant_text(plugin: &PluginSummary) -> String {
    let mut text = String::from("Permissions requested:");
    for perm in &plugin.permissions {
        text.push_str(&format!(
            "\n\u{2022} {} (risk: {})",
            perm.label,
            perm.risk.label()
        ));
    }
    text.push_str(&format!(
        "\n\nResource limits: {}% CPU, {} MB memory. Runtime: {}.",
        plugin.cpu_limit,
        plugin.memory_limit_mb,
        plugin.runtime.label()
    ));
    if plugin.trust == PluginTrust::Unverified {
        text.push_str("\n\nThis plugin is unverified. Its output is untrusted.");
    }
    text
}

/// The update dialog's body: the roll-back note, then the same grant text, then the
/// simulation note (`update` in the mockup).
fn update_text(plugin: &PluginSummary) -> String {
    format!(
        "Current version {} stays in the version history, so you can roll back. \
         Permissions are re-checked after the update.\n\n{}\n\n(Simulated)",
        plugin.version,
        grant_text(plugin)
    )
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            route: Route::page(Page::Dashboard),
            step: "start",
            scrolled_for: None,
            collapsed: false,
            query: String::new(),
            search_open: false,
            dialog: None,
            pages: Pages::default(),
            toasts: Vec::new(),
            do_not_disturb: false,
            theme_after_reset: false,
            bar_press: false,
        }
    }
}

/// The version caption under the sidebar (`MigrateX 0.9.2 · UI prototype` in the mockup).
fn version_caption() -> String {
    format!(
        "{} {} · UI prototype",
        crate::app::APP_NAME,
        env!("CARGO_PKG_VERSION")
    )
}

impl Shell {
    /// Goes to `route` and closes the search (`nav`). A Migration route also sets the
    /// step the sidebar's Migration returns to.
    pub fn go(&mut self, route: Route) {
        self.route = route;
        if route.page == Page::Migration {
            self.step = route.sub;
        }
        self.query.clear();
        self.search_open = false;
    }

    /// The Dashboard's widget layout, to save and restore.
    pub fn dashboard_layout(&self) -> &pages::dashboard::layout::Layout {
        &self.pages.dashboard.layout
    }

    pub fn set_dashboard_layout(&mut self, layout: pages::dashboard::layout::Layout) {
        self.pages.dashboard.layout = layout;
    }

    /// `seconds` of data went by: toasts age, and `notices` arrive as new ones. Under
    /// Do not disturb the popups are hidden — the notifications page still receives
    /// every event, and failed or interrupted jobs stay pinned there.
    pub fn tick(&mut self, seconds: u64, notices: Vec<Notice>) {
        self.toasts.retain_mut(|t| {
            t.ttl = t.ttl.saturating_sub(seconds);
            t.ttl > 0
        });
        if !self.do_not_disturb {
            self.toasts.extend(notices.into_iter().map(|notice| Toast {
                notice,
                ttl: TOAST_TICKS,
            }));
        }
    }

    /// Starts the migration Final Confirmation approved; the workspace refuses one that
    /// may not start (`start_blocker`), whatever the page showed.
    fn start_migration(&mut self, ws: &mut dyn Workspace) -> Notice {
        let page = &self.pages.migration;
        let refused = |reason: &str| Notice {
            text: format!("The migration did not start. {reason}"),
            kind: EventKind::Err,
        };
        let (Some(source), Some(destination)) =
            (page.choice.source.clone(), page.choice.destination.clone())
        else {
            return refused("Choose the source and the destination first.");
        };
        if !migration::approved(page, ws.state()) {
            return refused(NOT_APPROVED);
        }
        // `tmap[w.transfer.method] || 'LAN'`.
        let transfer = page.transfer.method.map_or("LAN", |m| m.label());
        match ws.start_job(&source, &destination, transfer) {
            Ok(notice) => {
                let go = self.pages.migration.start();
                self.apply(go, ws);
                notice
            }
            Err(blocker) => refused(blocker.reason()),
        }
    }

    /// What a page asked for.
    fn apply(&mut self, intent: Intent, ws: &mut dyn Workspace) {
        match intent {
            Intent::Go(route) => self.go(route),
            // The wizard starts over at its first step (`newMigration`).
            Intent::NewMigration => {
                self.pages.migration.reset();
                ws.reset_diagnostics();
                ws.reset_scan();
                ws.clear_selection();
                ws.reset_dependencies();
                ws.reset_conflicts();
                self.go(Route::new(Page::Migration, "start"));
            }
            Intent::Confirm(what) => self.dialog = Some(Dialog::Confirm(what)),
            Intent::StartDiagnostics(device) => ws.start_diagnostics(&device),
            Intent::ToggleDevice(id) => {
                if let Some(notice) = ws.toggle_device(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::UntrustDevice(id) => {
                if let Some(notice) = ws.untrust_device(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::AddDevice(entry) => {
                let address = entry.address.clone();
                let notice = match ws.add_device(entry) {
                    Ok(notice) => notice,
                    Err(NewDeviceError::BlankName) => Notice {
                        text: "Enter a device name.".to_owned(),
                        kind: EventKind::Err,
                    },
                    Err(NewDeviceError::InvalidAddress) => Notice {
                        text: "Enter a valid IPv4 address.".to_owned(),
                        kind: EventKind::Err,
                    },
                    Err(NewDeviceError::DuplicateAddress) => Notice {
                        text: format!("Another device already uses {address}."),
                        kind: EventKind::Err,
                    },
                    Err(NewDeviceError::NotSaved(why)) => Notice {
                        text: format!("The device was not saved: {why}."),
                        kind: EventKind::Err,
                    },
                    Err(NewDeviceError::UnsupportedRole) => Notice {
                        text: "Storage is added with packages, not by hand.".to_owned(),
                        kind: EventKind::Err,
                    },
                };
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::OpenDevice(id) => {
                ws.select_device(&id);
                self.go(Route::new(Page::Devices, "details"));
            }
            Intent::StartDiscovery => ws.start_discovery(),
            Intent::AnswerPairing(matches) => {
                if let Some(notice) = ws.answer_pairing(matches) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::SetDiscoverable(on) => {
                if let Some(notice) = ws.set_discoverable(on) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::IgnoreFound(id) => ws.ignore_found(&id),
            Intent::StartPairing(id) => {
                if let Some(notice) = ws.start_pairing(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            // The mockup's `d.diag`: select, reset the shared run to idle, and open the
            // page, whose Run diagnostics starts it.
            Intent::OpenDiagnostics(id) => {
                ws.select_device(&id);
                ws.reset_diagnostics();
                self.go(Route::new(Page::Devices, "diagnostics"));
            }
            Intent::SelectDevice(id) => ws.select_device(&id),
            Intent::MigrateFrom(id) => {
                self.pages.migration.use_as_source(ws.state(), &id);
                ws.reset_diagnostics();
                ws.reset_scan();
                ws.clear_selection();
                ws.reset_dependencies();
                ws.reset_conflicts();
                self.go(Route::new(Page::Migration, "start"));
            }
            Intent::MigrateTo(id) => {
                self.pages.migration.use_as_destination(ws.state(), &id);
                ws.reset_diagnostics();
                ws.reset_scan();
                ws.clear_selection();
                ws.reset_dependencies();
                ws.reset_conflicts();
                self.go(Route::new(Page::Migration, "start"));
            }
            Intent::ScanSource(id) => {
                self.pages.migration.scan_from(ws.state(), &id);
                ws.reset_diagnostics();
                ws.reset_scan();
                self.go(Route::new(Page::Migration, "scan"));
            }
            Intent::StartValidation(destination, secrets) => {
                let package = &self.pages.migration.package;
                let backup = self.pages.migration.backup.policy(ws.state());
                let request = crate::application::services::workspace::PackageRequest {
                    include_secrets: secrets,
                    name: package.name.trim(),
                    passphrase: package.passphrase.as_str(),
                    backup: Some(&backup),
                };
                ws.start_validation(destination.as_deref(), request);
            }
            Intent::ResetValidation => ws.reset_validation(),
            Intent::SourceChanged => {
                ws.reset_diagnostics();
                ws.reset_scan();
            }
            Intent::GrantElevation => {
                let notice = ws.grant_elevation();
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::ValidatePackage(id) => {
                if let Some(notice) = ws.validate_package(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::DeletePackage(id) => {
                if let Some(notice) = ws.delete_package(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::ImportPackage(id) => {
                if let Some(notice) = ws.import_package(&id) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::ExportPackage { id, to, verify } => {
                if let Some(notice) = ws.export_package(&id, &to, verify) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::StartScan(device) => ws.start_scan(&device),
            Intent::SimulateSourceChange => ws.mark_source_changed(),
            Intent::ToggleItem(id) => ws.toggle_item(&id),
            Intent::SetSelected(ids, on) => ws.set_selected(&ids, on),
            Intent::SelectRecommended => {
                let notice = ws.select_recommended();
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::ClearSelection => ws.clear_selection(),
            Intent::SetMethod(id, method) => ws.set_method(&id, method),
            Intent::SetDependency(id, decision) => ws.set_dependency(&id, decision),
            Intent::ApproveDependencies(ids) => ws.approve_dependencies(&ids),
            // Resolutions hold for the wizard's destination only.
            Intent::SetConflict(id, choice) => {
                let destination = self.pages.migration.choice.destination.as_deref();
                ws.set_conflict(&id, choice, destination);
            }
            Intent::ResolveSafest => {
                ws.resolve_safest(self.pages.migration.choice.destination.as_deref());
            }
            Intent::StartMigration => {
                let notice = self.start_migration(ws);
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::GeneratePassphrase => {
                let notice = match generate_passphrase() {
                    Ok(passphrase) => {
                        self.pages.migration.package.passphrase.replace(&passphrase);
                        ws.reset_validation();
                        Notice {
                            text: PASSPHRASE_GENERATED.to_owned(),
                            kind: EventKind::Warn,
                        }
                    }
                    Err(e) => Notice {
                        text: format!("Could not generate a passphrase: {e}."),
                        kind: EventKind::Err,
                    },
                };
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::ApplyRecommendedMethods => {
                let notice = ws.apply_recommended_methods();
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::RevalidateScan => {
                let notice = ws.revalidate_scan();
                self.toasts.push(Toast {
                    notice,
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::Inform(text) => self.toasts.push(Toast {
                notice: Notice {
                    text: text.to_owned(),
                    kind: EventKind::Info,
                },
                ttl: ACTION_TOAST_TICKS,
            }),
            Intent::SetPaused { job, paused } => {
                if let Some(notice) = ws.set_paused(&job, paused) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::InterruptJob(job) => {
                if let Some(notice) = ws.interrupt_job(&job) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::CancelJob(job) => {
                if let Some(notice) = ws.cancel_job(&job) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::FocusJob(job) => ws.focus_job(&job),
            Intent::OpenJob { job, sub } => {
                ws.focus_job(&job);
                self.go(Route::new(Page::Migration, sub));
            }
            Intent::ValidateCheckpoint(job) => ws.validate_checkpoint(&job),
            Intent::VerifyJob(job) => ws.verify_job(&job),
            Intent::PickRecovery(job) => {
                ws.focus_job(&job);
                ws.reset_checkpoint_validation();
            }
            Intent::ResumeFrom(job) => {
                if let Some(notice) = ws.resume_from(&job) {
                    self.go(Route::new(Page::Migration, "progress"));
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::StartQueued(job) => {
                if let Some(notice) = ws.start_queued(&job) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::RetryJob(job) => {
                if let Some(notice) = ws.retry_job(&job) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::MoveQueued { job, later } => ws.move_queued(&job, later),
            Intent::SetParallel(jobs) => ws.set_parallel(jobs),
            Intent::RetryItem { job, item } => {
                if let Some(notice) = ws.retry_item(&job, &item) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
            }
            Intent::SetSpeed(speed) => ws.set_speed(speed),
            Intent::SetDoNotDisturb(on) => {
                ws.set_do_not_disturb(on);
                self.do_not_disturb = on;
            }
            Intent::SetNotificationRead { id, unread } => {
                ws.set_notification_read(&id, unread);
            }
            Intent::MarkAllNotificationsRead => ws.mark_all_notifications_read(),
            Intent::ToggleNotificationPin(id) => ws.toggle_notification_pin(&id),
            Intent::DeleteNotification(id) => ws.delete_notification(&id),
            Intent::PluginAction { id, action } => {
                if let Some(notice) = ws.apply_plugin_action(&id, &action) {
                    self.toasts.push(Toast {
                        notice,
                        ttl: ACTION_TOAST_TICKS,
                    });
                }
                // Uninstalling closes the drawer in the mockup; the view's open id
                // stays, and the drawer shows Not installed until it is closed.
                if matches!(action, PluginAction::Uninstall) {
                    self.pages.plugins.open = None;
                }
            }
            Intent::SetSetting(setting, label) => {
                ws.set_setting(setting, &label);
            }
            Intent::SetSettingFlag(flag, on) => ws.set_flag(flag, on),
            Intent::SetStorePath(path) => ws.set_store_path(path),
            Intent::ResetSettings => {
                ws.reset_settings();
                self.do_not_disturb = false;
                // The mockup's `resetAll` also turns the theme back to light; the
                // shell's next frame applies it like the top bar's theme menu.
                self.theme_after_reset = true;
                self.toasts.push(Toast {
                    notice: Notice {
                        text: SETTINGS_RESTORED.to_owned(),
                        kind: EventKind::Ok,
                    },
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::ClearScanCache => {
                ws.clear_scan_cache();
                self.toasts.push(Toast {
                    notice: Notice {
                        text: if ws.state().simulated {
                            SCAN_CACHE_CLEARED
                        } else {
                            LOCAL_SCAN_CACHE_CLEARED
                        }
                        .to_owned(),
                        kind: EventKind::Ok,
                    },
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::SetWidgetVisibility { widget, shown } => {
                let visibility = if shown {
                    dashboard::layout::Visibility::Shown
                } else {
                    dashboard::layout::Visibility::Hidden
                };
                self.pages
                    .dashboard
                    .layout
                    .set_visibility(widget, visibility);
            }
            Intent::ResetDashboardLayout => {
                self.pages.dashboard.layout = dashboard::layout::Layout::default();
                self.toasts.push(Toast {
                    notice: Notice {
                        text: DASHBOARD_LAYOUT_RESET.to_owned(),
                        kind: EventKind::Info,
                    },
                    ttl: ACTION_TOAST_TICKS,
                });
            }
            Intent::GenerateReport { job, format } => {
                self.toasts.push(Toast {
                    notice: Notice {
                        text: format!(
                            "{format} report for {job} generated (simulated). Nothing was \
                             written to disk in this prototype."
                        ),
                        kind: EventKind::Ok,
                    },
                    ttl: ACTION_TOAST_TICKS,
                });
            }
        }
    }

    /// The sidebar shows labels unless collapsed or the window is narrow (`exp`).
    pub fn expanded(&self, window_width: f32) -> bool {
        !self.collapsed && window_width >= NARROW_WIDTH
    }

    pub fn show(&mut self, ui: &mut Ui, ws: &mut dyn Workspace) {
        let p = theme::palette(ui);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0, p.bg);
        if self.theme_after_reset {
            self.theme_after_reset = false;
            ui.ctx().set_theme(ThemePreference::Light);
        }
        let expanded = self.expanded(full.width());
        let mut side = ui.new_child(UiBuilder::new().id_salt("sidebar").max_rect(full));
        if let Some(page) = navigation::sidebar(
            &mut side,
            self.route.page,
            expanded,
            &|page| nav_count(ws.state(), page),
            &version_caption(),
        ) {
            let route = match page {
                Page::Migration => Route::new(Page::Migration, self.step),
                _ => Route::page(page),
            };
            self.go(route);
        }
        let left = side.min_rect().right();
        let top = Rect::from_min_max(
            pos2(left, full.top()),
            pos2(full.right(), full.top() + TOP_HEIGHT),
        );
        if let Some(intent) = self.top_bar(ui, top, expanded, ws.state()) {
            self.apply(intent, ws);
        }
        let mut content = Rect::from_min_max(pos2(left, top.bottom()), full.max);
        // `footer.foot` follows `main.content`: the content area ends above it.
        if migration::has_footer(self.route) {
            let (height, intent) = migration::footer(
                ui,
                content,
                self.route,
                &mut self.pages.migration,
                ws.state(),
            );
            content.max.y -= height;
            if let Some(intent) = intent {
                self.apply(intent, ws);
            }
        }
        if let Some(intent) = self.content(ui, content, ws.state()) {
            self.apply(intent, ws);
        }
        // A pairing request waits for the shell's own dialog to close.
        let request = ws.state().pairing_request.clone();
        if self.dialog.is_none()
            && let Some(request) = request
            && let Some(matches) = discovery::pairing_dialog(ui, &request)
        {
            self.apply(Intent::AnswerPairing(matches), ws);
        }
        if let Some(intent) = self.dialog(ui, ws.state()) {
            self.apply(intent, ws);
        }
        self.show_toasts(ui);
    }

    /// Returns what the bar asks of the workspace: following the active job.
    fn top_bar(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        expanded: bool,
        state: &WorkspaceState,
    ) -> Option<Intent> {
        let p = theme::palette(ui);
        ui.painter().rect_filled(rect, 0, p.surface);
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.max),
            0,
            p.border,
        );
        // The window has no frame of its own: the bar's free space drags it, and a double
        // click maximizes or restores it. The handle is added before the children, so they
        // take the pointer first, and it is not focusable: it is no control. A press that
        // began on a control never drags.
        let handle = ui.interact(rect, ui.make_persistent_id("window-drag"), Sense::CLICK);
        let (pressed, down, dragging) = ui.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.primary_down(),
                i.pointer.is_decidedly_dragging(),
            )
        });
        if pressed {
            self.bar_press = handle.hovered();
        }
        if self.bar_press && down && dragging {
            self.bar_press = false;
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if !down {
            self.bar_press = false;
        }
        if handle.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        // The window controls take the bar's end; the rest of the bar keeps the mockup's
        // layout in what is left. Children are centered on the 55px above the border.
        let controls = Rect::from_min_max(
            pos2(rect.right() - 16.0 - WINDOW_CONTROLS_WIDTH, rect.top()),
            pos2(rect.right() - 16.0, rect.bottom() - 1.0),
        );
        self.window_controls(ui, controls);
        let row = Rect::from_min_max(
            rect.min + vec2(16.0, 0.0),
            pos2(controls.left() - 12.0, rect.bottom() - 1.0),
        );
        // The right-hand group sits at the end (`margin-left:auto`); a hidden pass
        // measures it so focus still follows the document order.
        let mut measure = ui.new_child(
            UiBuilder::new()
                .id_salt("top-measure")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center))
                .sizing_pass()
                .invisible(),
        );
        measure.spacing_mut().item_spacing = vec2(8.0, 0.0);
        self.top_actions(&mut measure, state, rect.width());
        let actions_width = measure.min_rect().width();

        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("top")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let toggle = button::icon_button(&mut bar, Icon::Panel, 18.0);
        button_name(&toggle, "Toggle sidebar");
        let tip = if expanded {
            "Collapse sidebar"
        } else {
            "Expand sidebar"
        };
        overlay::tip(&bar, &toggle, tip, TipSide::Below);
        if toggle.clicked() {
            self.collapsed = !self.collapsed;
        }
        // `.crumbs{min-width:0;overflow:hidden}` is the one item that shrinks: the search
        // keeps at least 120 and the right-hand group its width.
        let crumbs_max =
            (row.width() - 32.0 - 12.0 - 12.0 - 16.0 - SEARCH_MIN - 12.0 - actions_width).max(0.0);
        self.crumbs(&mut bar, crumbs_max);
        // `margin-left:16px`; egui puts no item gap around `add_space`.
        bar.add_space(16.0);
        let free = row.right() - bar.cursor().min.x - 12.0 - actions_width;
        let width = free.clamp(SEARCH_MIN, SEARCH_MAX);
        self.search(&mut bar, width);
        // `margin-left:auto`, but `.top` does not clip: when the row is too narrow the
        // group follows the search and runs past the end.
        // The cursor already stands one 12px item gap past the search.
        let start = (row.right() - actions_width).max(bar.cursor().min.x);
        let mut actions = bar.new_child(
            UiBuilder::new()
                .id_salt("top-actions")
                .max_rect(Rect::from_min_max(pos2(start, row.top()), row.max))
                .layout(Layout::left_to_right(Align::Center)),
        );
        actions.spacing_mut().item_spacing = vec2(8.0, 0.0);
        self.top_actions(&mut actions, state, rect.width())
    }

    /// Minimize, maximize or restore, and close: the window has no frame of its own. Close
    /// asks first, as the application menu's Quit does.
    fn window_controls(&mut self, ui: &mut Ui, area: Rect) {
        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("window-controls")
                .max_rect(area)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing = vec2(WINDOW_CONTROLS_GAP, 0.0);
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let minimize = button::icon_button(&mut bar, Icon::Minus, 16.0);
        button_name(&minimize, "Minimize");
        overlay::tip(&bar, &minimize, "Minimize", TipSide::Below);
        if minimize.clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        let (icon, label) = if maximized {
            (Icon::Copy, "Restore")
        } else {
            (Icon::Stop, "Maximize")
        };
        let resize = button::icon_button(&mut bar, icon, 16.0);
        button_name(&resize, label);
        overlay::tip(&bar, &resize, label, TipSide::Below);
        if resize.clicked() {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        let close = button::icon_button(&mut bar, Icon::X, 16.0);
        button_name(&close, "Close");
        overlay::tip(&bar, &close, "Close", TipSide::Below);
        if close.clicked() {
            self.dialog = Some(Dialog::Quit);
        }
    }

    /// `.crumbs`: 13px `text3`, parts 6 apart with 12px chevrons; links are `.lnk.faint`
    /// without underline, the current screen is 600 `text`. At most `max_width` wide:
    /// beyond it the current screen ends in `…` (`text-overflow:ellipsis`) and the rest
    /// is clipped (`overflow:hidden`).
    fn crumbs(&mut self, ui: &mut Ui, max_width: f32) {
        let crumbs = self.route.crumbs();
        if crumbs.is_empty() {
            // The empty `<nav>` is still a flex item: the 12px gaps around it remain.
            ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
            return;
        }
        let p = theme::palette(ui);
        let mut go = None;
        let height = ui.available_height();
        ui.allocate_ui_with_layout(
            vec2(max_width, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                let last = crumbs.len() - 1;
                for (i, (label, to)) in crumbs.iter().enumerate() {
                    if i == last {
                        let spec = typography::T_BODY13.with_weight(600.0);
                        let g = spec.truncated(ui, label, p.text, ui.available_width());
                        let cut = g.elided;
                        let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(rect.min, g, p.text);
                        if cut {
                            // The shrunk `.crumbs` box keeps all of its flex width.
                            ui.allocate_space(vec2(ui.available_width(), 0.0));
                        }
                    } else {
                        if button::link(ui, label, 13.0, p.text3, false).clicked() {
                            go = Some(*to);
                        }
                        let (at, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        icons::paint(ui.painter(), at, Icon::ChevR, p.text3);
                    }
                }
            },
        );
        if let Some(to) = go {
            self.go(to);
        }
    }

    /// The global search: a `.search` box whose results (`.menu`, `top:38px`, as wide as
    /// the box, at most 420 high) open on focus and while typing. Escape closes it;
    /// Enter opens the first result.
    fn search(&mut self, ui: &mut Ui, width: f32) {
        let response = Input::new(&mut self.query, "Global search")
            .placeholder("Search screens, devices, packages, jobs")
            .width(width)
            .search()
            .show(ui);
        if response.gained_focus() || response.changed() {
            self.search_open = true;
        }
        let results = navigation::search_screens(&self.query);
        if self.search_open && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.query.clear();
            self.search_open = false;
            response.surrender_focus();
        }
        if self.search_open
            && response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(first) = results.first()
        {
            self.go(first.2);
            return;
        }
        let p = theme::palette(ui);
        let query = self.query.clone();
        let mut picked = None;
        let popup = Popup::from_response(&response)
            .id(Id::unique("global-search"))
            .open(self.search_open)
            .width(width)
            .align(RectAlign::BOTTOM_START)
            .gap(MENU_GAP)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .frame(overlay::menu_frame(p))
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ScrollArea::vertical()
                    .max_height(420.0 - 10.0)
                    .show(ui, |ui| {
                        if results.is_empty() {
                            no_results(ui, &query);
                            return;
                        }
                        overlay::menu_heading(ui, "Screens");
                        for (label, icon, route) in &results {
                            let item = overlay::menu_item(ui, Some(*icon), label, false);
                            caption_at_end(ui, &item, "Screen");
                            if item.clicked() {
                                picked = Some(*route);
                            }
                        }
                    });
            });
        if let Some(route) = picked {
            self.go(route);
            return;
        }
        // A press outside the box and the results closes them (`closeMenus`).
        let popup_rect = popup.map(|r| r.response.rect);
        let inside =
            |pos| response.rect.contains(pos) || popup_rect.is_some_and(|r| r.contains(pos));
        if self.search_open
            && ui.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !inside(pos))
            })
        {
            self.search_open = false;
        }
    }

    /// The right-hand group, in document order: the Simulated badge, the connection and
    /// active job pills, notifications, theme, and the application menu. `bar_width` is
    /// the top bar's.
    fn top_actions(
        &mut self,
        ui: &mut Ui,
        state: &WorkspaceState,
        bar_width: f32,
    ) -> Option<Intent> {
        if state.simulated {
            let sim = badge::sim_badge(ui, Some(Lead::Icon(Icon::Shield, 12.0)), "Simulated");
            overlay::tip(
                ui,
                &sim,
                "Prototype: no real PC operations run",
                TipSide::Below,
            );
        }

        let mut go = None;
        let mut focus = None;
        // `.ct-hide`: `@container (max-width:980px){display:none}`. The mockup gives it no
        // container, so the browser never hides it and the bar overflows a narrow window;
        // the app hides it when the bar itself is that narrow (design/fidelity/main-shell.md).
        if bar_width > CONNECTION_MIN_BAR
            && let Some(device) = state.destination_device()
        {
            let (dot, label) = if device.online {
                (
                    colors::SUCCESS,
                    format!("{} · {}", device.connection, device.name),
                )
            } else {
                (colors::ERROR, format!("Offline · {}", device.name))
            };
            let pill = badge::pill(ui, &label, Some(Lead::Dot(dot)));
            button_name(&pill, &format!("Connection status: {label}"));
            if pill.clicked() {
                go = Some(Route::new(Page::Devices, "manager"));
            }
        }
        if let Some(job) = state.active_job() {
            let paused = job.status == JobStatus::Paused;
            let label = format!(
                "{} · {}%{}",
                job.id,
                job.pct.round(),
                if paused { " paused" } else { "" }
            );
            let icon = if paused { Icon::Pause } else { Icon::Loader };
            let pill = badge::pill(ui, &label, Some(Lead::Icon(icon, 13.0)));
            button_name(&pill, &format!("Active job {label}"));
            if pill.clicked() {
                // `goProgress`. The pill names this job, so Migration Progress follows it
                // (design/fidelity/progress.md).
                focus = Some(Intent::OpenJob {
                    job: job.id.clone(),
                    sub: "progress",
                });
            }
        }

        let unread = state.unread_notifications;
        let bell = button::icon_button(ui, Icon::Bell, 18.0);
        button_name(&bell, &format!("Notifications, {unread} unread"));
        if unread > 0 {
            badge::corner_count(ui, bell.rect, &unread.to_string());
        }
        overlay::menu_gap(&bell, 340.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Recent notifications");
            overlay::menu_sep(ui);
            if overlay::menu_item(ui, None, "View all notifications", false).clicked() {
                go = Some(Route::page(Page::Notifications));
            }
            // PLACEHOLDER: the notification list and Mark all as read come with the
            // Notifications page.
            overlay::menu_item(ui, None, "Mark all as read", false);
        });

        let preference = ui.ctx().options(|o| o.theme_preference);
        let theme_icon = match preference {
            ThemePreference::Light => Icon::Sun,
            ThemePreference::Dark => Icon::Moon,
            ThemePreference::System => Icon::Devices,
        };
        let theme_button = button::icon_button(ui, theme_icon, 18.0);
        button_name(
            &theme_button,
            &format!("Theme: {}", theme::preference_key(preference)),
        );
        overlay::tip(ui, &theme_button, "Theme", TipSide::Below);
        overlay::menu_gap(&theme_button, 0.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Theme");
            for (choice, label, icon) in [
                (ThemePreference::Light, "Light", Icon::Sun),
                (ThemePreference::Dark, "Dark", Icon::Moon),
                (ThemePreference::System, "System", Icon::Devices),
            ] {
                let item = overlay::menu_item(ui, Some(icon), label, false);
                if choice == preference {
                    trailing_check(ui, &item);
                }
                if item.clicked() {
                    ui.ctx().set_theme(choice);
                }
            }
        });

        let user = avatar_button(ui);
        button_name(&user, "Application menu");
        let mut dialog = None;
        overlay::menu_gap(&user, 230.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Local workspace");
            if overlay::menu_item(ui, Some(Icon::Settings), "Settings", false).clicked() {
                go = Some(Route::page(Page::Settings));
            }
            if overlay::menu_item(ui, Some(Icon::Activity), "System diagnostics", false).clicked() {
                go = Some(Route::new(Page::Devices, "diagnostics"));
            }
            if overlay::menu_item(ui, Some(Icon::Info), "About MigrateX", false).clicked() {
                dialog = Some(Dialog::About);
            }
            overlay::menu_sep(ui);
            if overlay::menu_item(ui, Some(Icon::Logout), "Quit MigrateX", false).clicked() {
                dialog = Some(Dialog::Quit);
            }
        });
        if let Some(to) = go {
            self.go(to);
        }
        if dialog.is_some() {
            self.dialog = dialog;
        }
        focus
    }

    /// `.content`: `bg`, scrolling, padding 24; the `.page` inside is at most 1440 wide
    /// and centered.
    fn content(&mut self, ui: &mut Ui, rect: Rect, state: &WorkspaceState) -> Option<Intent> {
        let mut area = ui.new_child(
            UiBuilder::new()
                .id_salt("content")
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let route = self.route;
        let mut scroll = ScrollArea::vertical()
            .id_salt("content")
            .auto_shrink([false, false]);
        // `nav()` sets `scrollTop = 0`.
        if self.scrolled_for != Some(route) {
            scroll = scroll.vertical_scroll_offset(0.0);
            self.scrolled_for = Some(route);
        }
        let pages = &mut self.pages;
        scroll
            .show(&mut area, |ui| {
                let inner = rect.width() - 2.0 * CONTENT_PADDING;
                let width = inner.min(PAGE_MAX_WIDTH);
                let left = (inner - width) / 2.0;
                let page = Rect::from_min_size(
                    ui.cursor().min + vec2(CONTENT_PADDING + left, CONTENT_PADDING),
                    vec2(width, 0.0),
                );
                let mut col = ui.new_child(
                    UiBuilder::new()
                        .max_rect(page)
                        .layout(Layout::top_down(Align::Min)),
                );
                col.set_width(width);
                let intent = pages::show(&mut col, route, pages, state);
                let used = col.min_rect().height();
                ui.allocate_space(vec2(rect.width(), used + 2.0 * CONTENT_PADDING));
                intent
            })
            .inner
    }

    /// `.toasts`: the newest at the bottom; each closes on its own or when dismissed.
    fn show_toasts(&mut self, ui: &mut Ui) {
        if self.toasts.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let mut dismissed = None;
        overlay::toasts(&ctx, |ui| {
            for (i, t) in self.toasts.iter().enumerate() {
                let (tone, icon) = match t.notice.kind {
                    EventKind::Ok => (Tone::Ok, Icon::Checkc),
                    EventKind::Warn => (Tone::Warn, Icon::Alert),
                    EventKind::Err => (Tone::Err, Icon::Xc),
                    EventKind::Info => (Tone::Info, Icon::Info),
                };
                if overlay::toast(ui, tone, icon, &t.notice.text) {
                    dismissed = Some(i);
                }
            }
        });
        if let Some(i) = dismissed {
            self.toasts.remove(i);
        }
    }

    /// The shell's `.modal` (`dlg`): About, or the Quit confirmation.
    fn dialog(&mut self, ui: &mut Ui, state: &WorkspaceState) -> Option<Intent> {
        let dialog = self.dialog.clone()?;
        let mut intent = None;
        let ctx = ui.ctx().clone();
        let mut close = false;
        let mut quit = false;
        let mut yes = false;
        let destination = self.pages.migration.choice.destination.clone();
        let destination_name = destination
            .as_deref()
            .and_then(|id| state.devices.iter().find(|d| d.id == id))
            .map_or_else(|| "the destination".to_owned(), |d| d.name.clone());
        let response = overlay::modal(
            &ctx,
            Id::unique("shell-dialog"),
            false,
            |ui| match &dialog {
                Dialog::About => {
                    overlay::modal_header(ui, Tone::Info, Icon::Info, "About MigrateX");
                    overlay::modal_body(ui, |ui| {
                        let does = if state.simulated {
                            "Every operation in this build is simulated. No files, apps or \
                             settings on this PC are read or changed."
                        } else {
                            "Scans and diagnostics only read this PC. Migrations cannot be \
                             started yet."
                        };
                        overlay::modal_text(
                            ui,
                            &format!(
                                "MigrateX {}\nRust + egui, Windows desktop, offline first.\n\n{does}",
                                env!("CARGO_PKG_VERSION")
                            ),
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Close").primary().show(ui).clicked() {
                            close = true;
                        }
                    });
                }
                Dialog::Quit => {
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, "Quit MigrateX?");
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(
                            ui,
                            "Running jobs keep their last checkpoint and can be resumed on next \
                         start.",
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Quit").kind(Kind::Danger).show(ui).clicked() {
                            quit = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::IncludeSecrets) => {
                    let title = if state.simulated {
                        INCLUDE_SECRETS_TITLE
                    } else {
                        LOCAL_INCLUDE_SECRETS_TITLE
                    };
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(
                            ui,
                            if state.simulated {
                                INCLUDE_SECRETS_BODY
                            } else {
                                LOCAL_INCLUDE_SECRETS_BODY
                            },
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Include secrets")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::DisableBackups) => {
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, DISABLE_BACKUPS_TITLE);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, DISABLE_BACKUPS_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Turn off backups")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::StartMigration) => {
                    overlay::modal_header(ui, Tone::Info, Icon::Info, "Start the migration?");
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(
                            ui,
                            &migration::start_question(&self.pages.migration, state),
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Start migration").primary().show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::CancelJob) => {
                    let title = format!("Cancel {}?", state.focus_job);
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, CANCEL_JOB_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Cancel job")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::CancelListed(job)) => {
                    let title = format!("Cancel {job}?");
                    let queued = state
                        .jobs
                        .iter()
                        .any(|j| &j.id == job && j.status == JobStatus::Queued);
                    let body = if queued {
                        CANCEL_QUEUED_BODY
                    } else {
                        CANCEL_LISTED_BODY
                    };
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, body);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Cancel job")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::DiscardJob(job)) => {
                    let title = format!("Discard partial data for {job}?");
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, DISCARD_JOB_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Discard and cancel")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::RollBack) => {
                    overlay::modal_header(
                        ui,
                        Tone::Err,
                        Icon::Alert,
                        "Roll back destination changes?",
                    );
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, ROLL_BACK_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Roll back")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::RemoveTrust(device)) => {
                    let name = state
                        .devices
                        .iter()
                        .find(|d| &d.id == device)
                        .map_or(device.as_str(), |d| d.name.as_str());
                    overlay::modal_header(
                        ui,
                        Tone::Err,
                        Icon::Alert,
                        &format!("Remove trust for {name}?"),
                    );
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, REMOVE_TRUST_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Remove trust")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::DeletePackage(id)) => {
                    let name = state
                        .packages
                        .iter()
                        .find(|p| &p.id == id)
                        .map_or(id.as_str(), |p| p.name.as_str());
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, &format!("Delete {name}?"));
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, DELETE_PACKAGE_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Delete package")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::InstallPlugin(id)) => {
                    let Some(plugin) = state.plugins.iter().find(|p| p.id == *id) else {
                        return;
                    };
                    let title = format!("Install {} v{}?", plugin.name, plugin.version);
                    overlay::modal_header(
                        ui,
                        match plugin.trust {
                            PluginTrust::Verified => Tone::Info,
                            PluginTrust::Unverified => Tone::Err,
                        },
                        match plugin.trust {
                            PluginTrust::Verified => Icon::Shieldcheck,
                            PluginTrust::Unverified => Icon::Alert,
                        },
                        &title,
                    );
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, &grant_text(plugin));
                        overlay::modal_text(ui, "(Simulated: nothing is downloaded.)");
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Grant and install")
                            .primary()
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::UpdatePlugin(id)) => {
                    let Some(plugin) = state.plugins.iter().find(|p| p.id == *id) else {
                        return;
                    };
                    let title = format!("Update {} to {}?", plugin.name, plugin.update);
                    overlay::modal_header(ui, Tone::Info, Icon::Shieldcheck, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, &update_text(plugin));
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Approve update").primary().show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::RollBackPlugin { id, version }) => {
                    let Some(plugin) = state.plugins.iter().find(|p| p.id == *id) else {
                        return;
                    };
                    let title = format!("Roll back to v{version}?");
                    overlay::modal_header(ui, Tone::Info, Icon::Undo, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(
                            ui,
                            &format!(
                                "{} returns to v{} and the version is pinned, so it will \
                                 not update on its own. Plugin data stays in its isolated \
                                 storage.",
                                plugin.name, version
                            ),
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Roll back and pin")
                            .primary()
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::UninstallPlugin(id)) => {
                    let Some(plugin) = state.plugins.iter().find(|p| p.id == *id) else {
                        return;
                    };
                    let title = format!("Uninstall {}?", plugin.name);
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, UNINSTALL_PLUGIN_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Uninstall")
                            .kind(Kind::Danger)
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::ApproveAgent) => {
                    let title = format!("Start the MigrateX Agent on {destination_name}?");
                    overlay::modal_header(ui, Tone::Info, Icon::Info, &title);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, APPROVE_AGENT_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Approve and start")
                            .primary()
                            .show(ui)
                            .clicked()
                        {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::AllowExportingSecrets) => {
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, ALLOW_EXPORT_SECRETS_TITLE);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(
                            ui,
                            if state.simulated {
                                ALLOW_EXPORT_SECRETS_BODY
                            } else {
                                LOCAL_ALLOW_EXPORT_SECRETS_BODY
                            },
                        );
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Allow").kind(Kind::Danger).show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::AllowUnverifiedPackages) => {
                    overlay::modal_header(ui, Tone::Err, Icon::Alert, ALLOW_UNVERIFIED_TITLE);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, ALLOW_UNVERIFIED_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Allow").kind(Kind::Danger).show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::AllowUnverifiedPlugins) => {
                    overlay::modal_header(
                        ui,
                        Tone::Err,
                        Icon::Alert,
                        ALLOW_UNVERIFIED_PLUGINS_TITLE,
                    );
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, ALLOW_UNVERIFIED_PLUGINS_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Allow").kind(Kind::Danger).show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
                Dialog::Confirm(Confirmation::RestoreDefaultSettings) => {
                    overlay::modal_header(ui, Tone::Info, Icon::Info, RESTORE_SETTINGS_TITLE);
                    overlay::modal_body(ui, |ui| {
                        overlay::modal_text(ui, RESTORE_SETTINGS_BODY);
                    });
                    overlay::modal_footer(ui, |ui| {
                        if Button::new("Cancel").show(ui).clicked() {
                            close = true;
                        }
                        if Button::new("Restore defaults").primary().show(ui).clicked() {
                            yes = true;
                        }
                    });
                }
            },
        );
        if yes {
            self.dialog = None;
            match &dialog {
                // The approval holds for this destination only.
                Dialog::Confirm(Confirmation::ApproveAgent) => {
                    self.pages.migration.choice.agent_approved_for = destination;
                }
                Dialog::Confirm(Confirmation::IncludeSecrets) => {
                    self.pages.migration.package.secrets = true;
                    intent = Some(Intent::ResetValidation);
                }
                Dialog::Confirm(Confirmation::DisableBackups) => {
                    self.pages.migration.backup.overwrite = false;
                    intent = Some(Intent::ResetValidation);
                }
                Dialog::Confirm(Confirmation::StartMigration) => {
                    intent = Some(Intent::StartMigration);
                }
                Dialog::Confirm(Confirmation::CancelJob) => {
                    intent = Some(Intent::CancelJob(state.focus_job.clone()));
                }
                Dialog::Confirm(Confirmation::DiscardJob(job)) => {
                    intent = Some(Intent::CancelJob(job.clone()));
                }
                Dialog::Confirm(Confirmation::CancelListed(job)) => {
                    intent = Some(Intent::CancelJob(job.clone()));
                }
                Dialog::Confirm(Confirmation::RollBack) => {
                    intent = Some(Intent::Inform(ROLLBACK_PLANNED));
                }
                Dialog::Confirm(Confirmation::RemoveTrust(device)) => {
                    intent = Some(Intent::UntrustDevice(device.clone()));
                }
                Dialog::Confirm(Confirmation::DeletePackage(id)) => {
                    intent = Some(Intent::DeletePackage(id.clone()));
                }
                Dialog::Confirm(Confirmation::InstallPlugin(id)) => {
                    intent = Some(Intent::PluginAction {
                        id: id.clone(),
                        action: PluginAction::Install,
                    });
                }
                Dialog::Confirm(Confirmation::UpdatePlugin(id)) => {
                    intent = Some(Intent::PluginAction {
                        id: id.clone(),
                        action: PluginAction::Update,
                    });
                }
                Dialog::Confirm(Confirmation::RollBackPlugin { id, version }) => {
                    intent = Some(Intent::PluginAction {
                        id: id.clone(),
                        action: PluginAction::RollBack(version.clone()),
                    });
                }
                Dialog::Confirm(Confirmation::UninstallPlugin(id)) => {
                    intent = Some(Intent::PluginAction {
                        id: id.clone(),
                        action: PluginAction::Uninstall,
                    });
                }
                Dialog::Confirm(Confirmation::AllowExportingSecrets) => {
                    intent = Some(Intent::SetSettingFlag(SettingFlag::ExportSecrets, true));
                }
                Dialog::Confirm(Confirmation::AllowUnverifiedPackages) => {
                    intent = Some(Intent::SetSettingFlag(SettingFlag::AllowUnverified, true));
                }
                Dialog::Confirm(Confirmation::AllowUnverifiedPlugins) => {
                    intent = Some(Intent::SetSettingFlag(SettingFlag::PluginUnverified, true));
                }
                Dialog::Confirm(Confirmation::RestoreDefaultSettings) => {
                    intent = Some(Intent::ResetSettings);
                }
                Dialog::About | Dialog::Quit => {}
            }
        }
        if close || response.should_close() {
            self.dialog = None;
        }
        if quit {
            self.dialog = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        intent
    }
}

/// The application menu button: a 32px `.icon-btn` holding a 26px round `.logo` with
/// the workspace initials (11px 600, `surface` on `text`).
fn avatar_button(ui: &mut Ui) -> Response {
    let response = button::icon_button(ui, Icon::User, 0.0);
    let p = theme::palette(ui);
    let center = response.rect.center();
    ui.painter().circle_filled(center, 13.0, p.text);
    let g = typography::control(11.0, 600.0).galley(ui, "AC", p.surface, None);
    ui.painter().galley(center - g.size() / 2.0, g, p.surface);
    response
}

/// A sidebar `.count`: running jobs on the Job Center, unread notifications.
fn nav_count(state: &WorkspaceState, page: Page) -> usize {
    match page {
        Page::Jobs => state.job_counts().running,
        Page::Notifications => state.unread_notifications,
        _ => 0,
    }
}

/// A theme option's trailing 14px check in the item's `text` color.
fn trailing_check(ui: &Ui, item: &Response) {
    let p = theme::palette(ui);
    let at = Rect::from_center_size(
        pos2(item.rect.right() - 10.0 - 7.0, item.rect.center().y),
        Vec2::splat(14.0),
    );
    icons::paint(ui.painter(), at, Icon::Check, p.text);
}

/// A search result's `.t-cap` kind at the item's end.
fn caption_at_end(ui: &Ui, item: &Response, caption: &str) {
    let p = theme::palette(ui);
    let g = typography::T_CAP.galley(ui, caption, p.text3, None);
    let at = pos2(
        item.rect.right() - 10.0 - g.size().x,
        item.rect.center().y - g.size().y / 2.0,
    );
    ui.painter().galley(at, g, p.text3);
}

/// `.mi.faint` with `padding:12px 10px`: the empty search.
fn no_results(ui: &mut Ui, query: &str) {
    let p = theme::palette(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            text::text(
                ui,
                typography::T_BODY13,
                p.text3,
                &format!("No results for “{}”. Try a screen name.", query.trim()),
            );
        });
}

#[cfg(test)]
mod tests {
    use eframe::egui::{
        Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Shape,
    };

    use super::*;
    use crate::application::services::device_store::DeviceStore;
    use crate::application::services::local_workspace::LocalWorkspace;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::RunStatus;
    use crate::application::services::workspace::{DeviceRole, NewDevice};
    use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
    use crate::domain::entities::inventory::{ApplicationInfo, Freshness};
    use crate::domain::entities::scan_snapshot::Findings;
    use crate::platform::abstraction::fixture::FixtureAdapter;
    use crate::ui::theme::colors::LIGHT;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn ctx() -> Context {
        let ctx = Context::default();
        theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    /// One frame of the shell in a `size` window (the probe's viewport is 1416×808).
    fn frame(ctx: &Context, shell: &mut Shell, size: Vec2, events: Vec<Event>) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        // The fixture at tick 0: test frames do not advance the data.
        let mut ws = SimulatedWorkspace::new(1);
        let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
        output.textures_delta.clear();
        output
    }

    const PROBE: Vec2 = vec2(1416.0, 808.0);

    /// The window the mockup's top bar was probed in, plus the window controls the app
    /// adds at the bar's end: everything left of them lands where Edge has it.
    const BAR: Vec2 = vec2(PROBE.x + WINDOW_CONTROLS_WIDTH + 12.0, PROBE.y);

    fn settle(ctx: &Context, shell: &mut Shell) -> Vec<Shape> {
        settle_in(ctx, shell, PROBE)
    }

    fn settle_in(ctx: &Context, shell: &mut Shell, size: Vec2) -> Vec<Shape> {
        frame(ctx, shell, size, vec![]);
        frame(ctx, shell, size, vec![])
            .shapes
            .into_iter()
            .map(|c| c.shape)
            .collect()
    }

    fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
        fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                Shape::Text(t) => out.push((
                    crate::ui::pages::test_support::unwrapped(t.galley.text()),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(s, &mut out));
        out
    }

    fn text_rect(shapes: &[Shape], label: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .find(|t| t.0 == label)
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("no {label}"))
    }

    /// A validation run is about one name and one passphrase (Q-023).
    #[test]
    fn changing_the_package_ends_its_validation_run() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::new(Page::Migration, "package"));
        let mut ws = SimulatedWorkspace::new(1);
        let frame = |shell: &mut Shell, ws: &mut SimulatedWorkspace, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, ws));
            output.textures_delta.clear();
            let shapes: Vec<Shape> = output.shapes.into_iter().map(|c| c.shape).collect();
            shapes
        };
        let name = shell.pages.migration.package.name.clone();
        for target in [
            name.as_str(),
            "Choose a passphrase you can recover",
            "Generate",
        ] {
            frame(&mut shell, &mut ws, vec![]);
            let shapes = frame(&mut shell, &mut ws, vec![]);
            let at = text_rect(&shapes, target).center();
            ws.start_validation(None, Default::default());
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&mut shell, &mut ws, vec![Event::PointerMoved(at)]);
            frame(&mut shell, &mut ws, vec![button(true)]);
            frame(&mut shell, &mut ws, vec![button(false)]);
            if target != "Generate" {
                assert_eq!(ws.state().validation.status, RunStatus::Running, "{target}");
                frame(&mut shell, &mut ws, vec![Event::Text("x".to_owned())]);
            }
            assert_eq!(ws.state().validation.status, RunStatus::Idle, "{target}");
        }
    }

    /// The request is shown with its code on whatever page is open, once the shell's own
    /// dialog is out of the way; either button answers it.
    #[test]
    fn a_pairing_request_is_shown_and_answered() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let frame = |shell: &mut Shell, ws: &mut SimulatedWorkspace, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, ws));
            output.textures_delta.clear();
            let shapes: Vec<Shape> = output.shapes.into_iter().map(|c| c.shape).collect();
            shapes
        };
        let shown = |shapes: &[Shape], label: &str| texts(shapes).iter().any(|t| t.0 == label);
        for label in ["Codes match, pair", "Codes differ, cancel"] {
            ws.ask_pairing(crate::application::services::workspace::PairingRequest {
                name: "Laptop".to_owned(),
                address: "192.168.1.30".to_owned(),
                code: "ABCD-1234".to_owned(),
                incoming: true,
            });
            shell.dialog = Some(Dialog::About);
            frame(&mut shell, &mut ws, vec![]);
            let shapes = frame(&mut shell, &mut ws, vec![]);
            assert!(!shown(&shapes, "Laptop wants to pair"), "behind About");

            shell.dialog = None;
            frame(&mut shell, &mut ws, vec![]);
            let shapes = frame(&mut shell, &mut ws, vec![]);
            assert!(shown(&shapes, "Laptop wants to pair"));
            assert!(shown(&shapes, "ABCD-1234"));
            let at = text_rect(&shapes, label).center();
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&mut shell, &mut ws, vec![Event::PointerMoved(at)]);
            frame(&mut shell, &mut ws, vec![button(true)]);
            frame(&mut shell, &mut ws, vec![button(false)]);
            assert_eq!(ws.state().pairing_request, None, "{label}");
            assert_eq!(
                ws.answered,
                Some(label.starts_with("Codes match")),
                "{label}"
            );
        }
    }

    /// The brand image: the one textured mesh in the frame.
    fn logo_rect(shapes: &[Shape]) -> Rect {
        fn walk(shape: &Shape, out: &mut Vec<Rect>) {
            match shape {
                Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => out.push(
                    Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>()),
                ),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(s, &mut out));
        assert_eq!(out.len(), 1, "{out:?}");
        out[0]
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 0.1
    }

    fn click(ctx: &Context, shell: &mut Shell, at: Pos2) {
        click_in(ctx, shell, PROBE, at);
    }

    fn click_in(ctx: &Context, shell: &mut Shell, size: Vec2, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, shell, size, vec![Event::PointerMoved(at)]);
        frame(ctx, shell, size, vec![button(true)]);
        frame(ctx, shell, size, vec![button(false)]);
    }

    /// Edge, `frag_shell` on Devices: nav labels at x 46 centered on their 36px rows from
    /// y 58, 2 apart; the brand name at 54; crumbs at 300, 380.23 and 453.91 centered on
    /// the bar's 55px; the 400px search at 584.17; the menu buttons end 16 from the right.
    #[test]
    fn the_shell_matches_the_probe() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::page(Page::Devices));
        let shapes = settle_in(&ctx, &mut shell, BAR);
        for (i, label) in ["Dashboard", "Migration", "Devices", "Settings"]
            .iter()
            .zip([0.0, 1.0, 2.0, 8.0])
            .map(|(l, i)| (i, *l))
        {
            let r = text_rect(&shapes, label);
            assert_eq!(r.left(), 46.0, "{label}");
            assert!(near(r.center().y, 58.0 + 38.0 * i + 18.0), "{label} {r:?}");
        }
        // Every `.nav` label is `text` (`button{color:inherit}`, Q-007).
        let label_color = |label: &str| {
            shapes
                .iter()
                .find_map(|s| match s {
                    Shape::Text(t) if t.galley.text() == label && t.pos.x == 46.0 => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .expect(label)
        };
        assert_eq!(label_color("Migration"), LIGHT.text);
        assert_eq!(label_color("Devices"), LIGHT.text);
        // `.nav.on::before`: 3×20 at the sidebar's edge, 8 inside the 36px row.
        assert!(shapes.iter().any(|s| matches!(s, Shape::Rect(r)
            if r.rect == Rect::from_min_size(pos2(0.0, 134.0 + 8.0), vec2(3.0, 20.0))
                && r.fill == LIGHT.text)));
        let brand = text_rect(&shapes, "MigrateX");
        assert_eq!(brand.left(), 54.0);
        assert!(near(brand.center().y, 28.0));
        let crumb = |label: &str| {
            texts(&shapes)
                .into_iter()
                .filter(|t| t.0 == label && t.1.top() < 56.0)
                .map(|t| t.1)
                .next_back()
                .expect(label)
        };
        assert_eq!(crumb("MigrateX").left(), 300.0);
        assert!(
            near(crumb("Devices").left(), 380.23),
            "{:?}",
            crumb("Devices")
        );
        assert!(near(crumb("Device Manager").left(), 453.91));
        assert!(near(crumb("Device Manager").center().y, 27.5));
        // The search fills what the pills leave: Edge's board (`board_probe.py`, Devices)
        // has it at 584.17, 12 before the Simulated badge, then the 205.77px connection
        // pill 8 after the badge.
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 32.0
                        && r.rect.top() == 11.5
                        && r.rect.width() > 100.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("search box");
        assert!(near(search.left(), 584.17), "{search:?}");
        // The Simulated badge: 20 high, centered on the bar, past the search.
        let badge_left = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 20.0 && r.rect.top() == 17.5 && r.rect.left() > 800.0 =>
                {
                    Some(r.rect.left())
                }
                _ => None,
            })
            .expect("Simulated badge");
        assert!(near(search.right() + 12.0, badge_left), "{search:?}");
        let connection = text_rect(&shapes, "LAN · WORKSTATION-NEW");
        let pill = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 28.0 && r.rect.contains(connection.center()) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("connection pill");
        assert!((pill.width() - 205.77).abs() < 0.1, "{pill:?}");
        assert!(near(pill.left(), badge_left + 90.94 + 8.0), "{pill:?}");
        let avatar = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Circle(c) if c.radius == 13.0 => Some(c.center),
                _ => None,
            })
            .expect("avatar");
        assert_eq!(avatar, pos2(1384.0, 27.5));
        // The version caption: `padding:8px` at the sidebar's bottom.
        let caption = text_rect(&shapes, &version_caption());
        assert_eq!(caption.min, pos2(16.0, 808.0 - 12.0 - 8.0 - 16.0));
    }

    #[test]
    fn the_toggle_and_a_narrow_window_collapse_the_sidebar() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        assert!(shell.expanded(PROBE.x));
        // The toggle: 32px at 16 past the sidebar, centered on the bar.
        click(&ctx, &mut shell, pos2(240.0 + 16.0 + 16.0, 27.5));
        assert!(!shell.expanded(PROBE.x));
        let shapes = settle(&ctx, &mut shell);
        assert!(
            !texts(&shapes)
                .iter()
                .any(|t| t.0 == "Dashboard" && t.1.left() < 64.0),
            "collapsed: icons only"
        );
        // The 28px logo stays 8 into the 12-padded rail.
        let logo = logo_rect(&shapes);
        assert_eq!(
            logo,
            Rect::from_min_size(pos2(16.0, 12.0 + 2.0), vec2(28.0, 28.0))
        );
        // The Dashboard's empty crumbs keep their flex slot: the search starts at
        // 64 + 16 + 32 + 12 + 0 + 12 + 16 (328 expanded).
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.rect.size() == vec2(400.0, 32.0) => Some(r.rect),
                _ => None,
            })
            .expect("search box");
        assert_eq!(search.left(), 152.0);
        click(&ctx, &mut shell, pos2(64.0 + 16.0 + 16.0, 27.5));
        assert!(shell.expanded(PROBE.x));
        assert!(!shell.expanded(NARROW_WIDTH - 1.0));
    }

    #[test]
    fn nav_crumbs_and_menus_navigate() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle_in(&ctx, &mut shell, BAR);
        // Packages, the fourth `.nav`.
        click_in(&ctx, &mut shell, BAR, pos2(100.0, 58.0 + 38.0 * 3.0 + 18.0));
        assert_eq!(shell.route, Route::page(Page::Packages));
        // The `MigrateX` crumb leads home.
        click_in(&ctx, &mut shell, BAR, pos2(310.0, 27.5));
        assert_eq!(shell.route, Route::page(Page::Dashboard));
        // The application menu: Settings is its first item.
        click_in(&ctx, &mut shell, BAR, pos2(1384.0, 27.5));
        settle_in(&ctx, &mut shell, BAR);
        let shapes = settle_in(&ctx, &mut shell, BAR);
        let settings = texts(&shapes)
            .into_iter()
            .filter(|t| t.0 == "Settings" && t.1.left() > 1000.0)
            .map(|t| t.1)
            .next()
            .expect("menu item");
        click_in(&ctx, &mut shell, BAR, settings.center());
        assert_eq!(shell.route, Route::page(Page::Settings));
    }

    fn type_in_search(ctx: &Context, shell: &mut Shell, text: &str) {
        click(ctx, shell, pos2(700.0, 27.5));
        frame(ctx, shell, PROBE, vec![Event::Text(text.to_owned())]);
        settle(ctx, shell);
    }

    #[test]
    fn search_lists_screens_and_opens_the_pick() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        type_in_search(&ctx, &mut shell, "backup");
        assert!(shell.search_open);
        let shapes = settle(&ctx, &mut shell);
        let item = text_rect(&shapes, "Backup Configuration");
        assert!(item.top() > 56.0, "under the box");
        click(&ctx, &mut shell, item.center());
        assert_eq!(shell.route, Route::new(Page::Migration, "backup"));
        assert!(!shell.search_open && shell.query.is_empty());
    }

    #[test]
    fn search_keys_and_outside_clicks() {
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        type_in_search(&ctx, &mut shell, "plug");
        frame(&ctx, &mut shell, PROBE, vec![key(Key::Enter)]);
        assert_eq!(
            shell.route,
            Route::page(Page::Plugins),
            "Enter opens the first"
        );

        type_in_search(&ctx, &mut shell, "zzz");
        let shapes = settle(&ctx, &mut shell);
        assert!(
            texts(&shapes)
                .iter()
                .any(|t| t.0 == "No results for “zzz”. Try a screen name.")
        );
        frame(&ctx, &mut shell, PROBE, vec![key(Key::Escape)]);
        assert!(
            !shell.search_open && shell.query.is_empty(),
            "Escape clears"
        );

        type_in_search(&ctx, &mut shell, "rep");
        click(&ctx, &mut shell, pos2(800.0, 600.0));
        assert!(!shell.search_open, "a click outside closes");
        assert_eq!(shell.route, Route::page(Page::Plugins));
    }

    #[test]
    fn the_theme_menu_sets_the_preference() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle_in(&ctx, &mut shell, BAR);
        click_in(&ctx, &mut shell, BAR, pos2(1344.0, 27.5));
        settle_in(&ctx, &mut shell, BAR);
        let shapes = settle_in(&ctx, &mut shell, BAR);
        // `.menu` at `right:0;top:38px` under the button (right edge 1360), 200 wide:
        // the heading sits 1 + 4 + 10 in and 1 + 4 + 6 down.
        let heading = text_rect(&shapes, "THEME");
        // egui places popups on whole pixels: 61 for CSS's 60.5.
        assert_eq!(heading.left(), 1360.0 - 200.0 + 15.0);
        assert!(
            (heading.top() - (11.5 + 38.0 + 11.0)).abs() <= 0.5,
            "{heading:?}"
        );
        click_in(&ctx, &mut shell, BAR, text_rect(&shapes, "Dark").center());
        assert_eq!(ctx.options(|o| o.theme_preference), ThemePreference::Dark);
    }

    #[test]
    fn quit_asks_first_then_closes_the_window() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        shell.dialog = Some(Dialog::Quit);
        let shapes = settle(&ctx, &mut shell);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None, "Cancel keeps the app open");

        shell.dialog = Some(Dialog::Quit);
        let shapes = settle(&ctx, &mut shell);
        let at = text_rect(&shapes, "Quit").center();
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, &mut shell, PROBE, vec![Event::PointerMoved(at)]);
        frame(&ctx, &mut shell, PROBE, vec![button(true)]);
        let out = frame(&ctx, &mut shell, PROBE, vec![button(false)]);
        let closes = out
            .viewport_output
            .values()
            .any(|v| v.commands.contains(&ViewportCommand::Close));
        assert!(closes);
    }

    /// The window has no frame: dragging the top bar's free space moves it, and a double
    /// click there maximizes it. A control on the bar keeps its own click.
    #[test]
    fn the_top_bar_moves_the_frameless_window() {
        let commands = |events: Vec<Vec<Event>>| {
            let ctx = ctx();
            let mut shell = Shell::default();
            settle(&ctx, &mut shell);
            let mut all = vec![];
            for e in events {
                let out = frame(&ctx, &mut shell, PROBE, e);
                all.extend(
                    out.viewport_output
                        .values()
                        .flat_map(|v| v.commands.clone()),
                );
            }
            all
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Between the search box and the right-hand group: nothing sits there.
        let free = {
            let ctx = ctx();
            let mut shell = Shell::default();
            let shapes = settle(&ctx, &mut shell);
            let search = shapes
                .iter()
                .find_map(|s| match s {
                    Shape::Rect(r)
                        if r.rect.height() == 32.0
                            && r.rect.top() == 11.5
                            && r.rect.width() >= 100.0 =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .expect("search box");
            let group = text_rect(&shapes, "Simulated").left() - 12.0;
            pos2((search.right() + group) / 2.0, 28.0)
        };
        let moved = commands(vec![
            vec![Event::PointerMoved(free)],
            vec![button(free, true)],
            vec![Event::PointerMoved(free + vec2(30.0, 4.0))],
        ]);
        assert!(moved.contains(&ViewportCommand::StartDrag), "{moved:?}");

        let twice = commands(vec![
            vec![Event::PointerMoved(free)],
            vec![button(free, true)],
            vec![button(free, false)],
            vec![button(free, true)],
            vec![button(free, false)],
        ]);
        assert!(
            twice.contains(&ViewportCommand::Maximized(true)),
            "{twice:?}"
        );

        // The sidebar toggle (a button) and the search box (a text field): a press on a
        // control starts no drag.
        for control in [pos2(284.0, 28.0), pos2(528.0, 28.0)] {
            let on_control = commands(vec![
                vec![Event::PointerMoved(control)],
                vec![button(control, true)],
                vec![Event::PointerMoved(control + vec2(30.0, 4.0))],
            ]);
            assert!(
                !on_control.contains(&ViewportCommand::StartDrag),
                "{control:?} {on_control:?}"
            );
        }
    }

    /// The three window controls end the bar, 16 from its right edge: Minimize, Maximize
    /// (Restore when maximized) and Close, which asks before quitting.
    #[test]
    fn the_window_controls_minimize_maximize_and_close() {
        // The first button's left edge, the second's middle, the last's right edge.
        let centres = [1297.0, 1348.0, 1399.0];
        let press = |index: usize, maximized: bool| {
            let ctx = ctx();
            let mut shell = Shell::default();
            let at = pos2(centres[index], 27.5);
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let mut commands = vec![];
            for events in [
                vec![],
                vec![],
                vec![Event::PointerMoved(at)],
                vec![button(true)],
                vec![button(false)],
            ] {
                let mut input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                    events,
                    ..Default::default()
                };
                input.viewports.insert(
                    egui::ViewportId::ROOT,
                    egui::ViewportInfo {
                        maximized: Some(maximized),
                        ..Default::default()
                    },
                );
                let mut ws = SimulatedWorkspace::new(1);
                let mut out = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                out.textures_delta.clear();
                // The theme command each frame is not a window command.
                commands.extend(
                    out.viewport_output
                        .values()
                        .flat_map(|v| v.commands.clone())
                        .filter(|c| !matches!(c, ViewportCommand::SetTheme(_))),
                );
            }
            (commands, shell.dialog)
        };
        let (commands, dialog) = press(0, false);
        assert_eq!(commands, [ViewportCommand::Minimized(true)]);
        assert_eq!(dialog, None);
        let (commands, _) = press(1, false);
        assert_eq!(commands, [ViewportCommand::Maximized(true)]);
        let (commands, _) = press(1, true);
        assert_eq!(commands, [ViewportCommand::Maximized(false)], "Restore");
        let (commands, dialog) = press(2, false);
        assert!(commands.is_empty(), "Close asks first: {commands:?}");
        assert_eq!(dialog, Some(Dialog::Quit));

        // Resting on the middle button names what it does now.
        let tip = |maximized: bool| {
            let ctx = ctx();
            let mut shell = Shell::default();
            let mut shown = vec![];
            for i in 0..20 {
                let mut input = RawInput {
                    time: Some(f64::from(i) * 0.25),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                    events: if i == 0 {
                        vec![Event::PointerMoved(pos2(1348.0, 27.5))]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                };
                input.viewports.insert(
                    egui::ViewportId::ROOT,
                    egui::ViewportInfo {
                        maximized: Some(maximized),
                        ..Default::default()
                    },
                );
                let mut ws = SimulatedWorkspace::new(1);
                let mut out = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                out.textures_delta.clear();
                let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
                shown = texts(&shapes).into_iter().map(|t| t.0).collect();
            }
            shown
        };
        assert!(tip(false).iter().any(|t| t == "Maximize"));
        assert!(tip(true).iter().any(|t| t == "Restore"));
    }

    /// At the minimum window (960×640, sidebar expanded) a long breadcrumb shrinks, as
    /// `.crumbs{min-width:0;overflow:hidden}` does: the search keeps 120 and stays clear
    /// of the right-hand group, and the current screen ends in `…`.
    #[test]
    fn a_long_breadcrumb_shrinks_at_the_minimum_window() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::new(Page::Migration, "transfer"));
        let size = vec2(960.0, 640.0);
        frame(&ctx, &mut shell, size, vec![]);
        let shapes: Vec<Shape> = frame(&ctx, &mut shell, size, vec![])
            .shapes
            .into_iter()
            .map(|c| c.shape)
            .collect();
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 32.0
                        && r.rect.top() == 11.5
                        && r.rect.width() >= 100.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("search box");
        assert_eq!(search.width(), SEARCH_MIN);
        // The Simulated badge (20 high on the bar) follows the search, 12 apart.
        let badge = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 20.0
                        && r.rect.top() == 17.5
                        && r.rect.left() > search.left() =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("Simulated badge");
        assert!(
            (search.right() + 12.0 - badge.left()).abs() < 0.01,
            "{search:?} {badge:?}"
        );
        let last = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Text(t) if t.galley.text().starts_with("Transfer") && t.pos.y < 56.0 => {
                    Some(t.clone())
                }
                _ => None,
            })
            .expect("current crumb");
        assert!(last.galley.elided, "ends in …");
        let right = last.pos.x + last.galley.size().x;
        assert!(
            right + 12.0 + 16.0 <= search.left() + 0.01,
            "{right} {search:?}"
        );
    }

    /// The sidebar's Migration returns to the step last shown (`nav('migration',
    /// st.step)`); other pages open at their default.
    #[test]
    fn migration_remembers_its_step() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        shell.go(Route::new(Page::Migration, "methods"));
        shell.go(Route::page(Page::Dashboard));
        click(&ctx, &mut shell, pos2(100.0, 58.0 + 38.0 + 18.0));
        assert_eq!(shell.route, Route::new(Page::Migration, "methods"));
        shell.go(Route::new(Page::Devices, "details"));
        shell.go(Route::page(Page::Dashboard));
        click(&ctx, &mut shell, pos2(100.0, 58.0 + 38.0 * 2.0 + 18.0));
        assert_eq!(shell.route, Route::page(Page::Devices));
    }

    /// A new route starts scrolled to the top (`scrollTop = 0`).
    #[test]
    fn a_new_route_scrolls_to_the_top() {
        let ctx = ctx();
        let mut shell = Shell::default();
        // The Settings page is long enough to scroll; its title sits at the page's top.
        shell.go(Route::page(Page::Settings));
        let size = vec2(1416.0, 200.0);
        let title_y = |shapes: &[Shape], label: &str| {
            texts(shapes)
                .into_iter()
                // The page title, not the breadcrumb in the top bar.
                .find(|t| t.0 == label && t.1.top() > 56.0)
                .map(|t| t.1.top())
                .unwrap_or(f32::NAN)
        };
        let run = |shell: &mut Shell, events| -> Vec<Shape> {
            frame(&ctx, shell, size, events)
                .shapes
                .into_iter()
                .map(|c| c.shape)
                .collect()
        };
        run(&mut shell, vec![]);
        let top = title_y(&run(&mut shell, vec![]), "Settings");
        assert!(!top.is_nan(), "the page title is on screen");
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        };
        run(
            &mut shell,
            vec![Event::PointerMoved(pos2(800.0, 150.0)), wheel],
        );
        for _ in 0..30 {
            run(&mut shell, vec![]);
        }
        let scrolled = title_y(&run(&mut shell, vec![]), "Settings");
        assert!(
            scrolled.is_nan() || scrolled < top,
            "the page scrolled: {scrolled:?} < {top}"
        );
        shell.go(Route::page(Page::Reports));
        run(&mut shell, vec![]);
        shell.go(Route::page(Page::Settings));
        run(&mut shell, vec![]);
        assert_eq!(title_y(&run(&mut shell, vec![]), "Settings"), top);
    }

    /// A toast closes on its own: 5 ticks for one the data raised, 4 for one an action
    /// raised (`ttl`), counted down before new ones arrive.
    #[test]
    fn toasts_close_on_their_own() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let done = Notice {
            text: "MX-2041 completed with warnings.".to_owned(),
            kind: EventKind::Warn,
        };
        shell.tick(1, vec![done]);
        shell.apply(
            Intent::SetPaused {
                job: "MX-2041".to_owned(),
                paused: true,
            },
            &mut ws,
        );
        let ttls = |shell: &Shell| shell.toasts.iter().map(|t| t.ttl).collect::<Vec<_>>();
        assert_eq!(ttls(&shell), vec![5, 4]);
        shell.tick(3, vec![]);
        assert_eq!(ttls(&shell), vec![2, 1]);
        shell.tick(1, vec![]);
        assert_eq!(ttls(&shell), vec![1]);
        shell.tick(1, vec![]);
        assert!(shell.toasts.is_empty());
    }

    /// A toast shows its message until dismissed.
    #[test]
    fn a_toast_shows_until_dismissed() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let text = "MX-2041 completed with warnings.";
        shell.tick(
            1,
            vec![Notice {
                text: text.to_owned(),
                kind: EventKind::Warn,
            }],
        );
        let shapes = settle(&ctx, &mut shell);
        let message = text_rect(&shapes, text);
        // Dismiss: 24px square at the end of the row the message starts 3px into, inside
        // the 12px padding of a toast 16 from the window's right edge.
        let close = pos2(PROBE.x - 16.0 - 12.0 - 12.0, message.top() - 3.0 + 12.0);
        click(&ctx, &mut shell, close);
        assert!(shell.toasts.is_empty());
    }

    /// Page intents: the wizard starts over; pausing a job pauses it and says so.
    #[test]
    fn intents_change_the_route_and_the_data() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::NewMigration, &mut ws);
        assert_eq!(shell.route, Route::new(Page::Migration, "start"));
        shell.apply(Intent::Go(Route::page(Page::Packages)), &mut ws);
        assert_eq!(shell.route, Route::page(Page::Packages));
        shell.apply(
            Intent::SetPaused {
                job: "MX-2041".to_owned(),
                paused: true,
            },
            &mut ws,
        );
        let job = ws.state().active_job().expect("job");
        assert_eq!(job.status, JobStatus::Paused);
        assert_eq!(shell.toasts.len(), 1);
        shell.apply(
            Intent::Inform("Dashboard layout reset to default."),
            &mut ws,
        );
        assert_eq!(
            shell.toasts[1].notice,
            Notice {
                text: "Dashboard layout reset to default.".into(),
                kind: EventKind::Info,
            }
        );
        assert_eq!(shell.toasts[1].ttl, ACTION_TOAST_TICKS);
    }

    /// `approveAgent`: the page asks, the dialog names the destination, and only
    /// "Approve and start" approves; starting over drops the approval.
    #[test]
    fn the_agent_is_approved_in_a_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::NewMigration, &mut ws);
        shell.apply(Intent::Confirm(Confirmation::ApproveAgent), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Start the MigrateX Agent on WORKSTATION-NEW?");
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(!shell.pages.migration.choice.agent_approved());

        shell.apply(Intent::Confirm(Confirmation::ApproveAgent), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        click(
            &ctx,
            &mut shell,
            text_rect(&shapes, "Approve and start").center(),
        );
        assert_eq!(shell.dialog, None);
        assert_eq!(
            shell.pages.migration.choice.agent_approved_for.as_deref(),
            Some("d3")
        );
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Ready. Next: Read-only Diagnostics");

        shell.apply(Intent::NewMigration, &mut ws);
        assert!(!shell.pages.migration.choice.agent_approved());
    }

    /// Generate fills the passphrase with a strong one and warns, without the passphrase
    /// in the toast; a new migration drops it.
    #[test]
    fn a_generated_passphrase_fills_the_form() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::GeneratePassphrase, &mut ws);
        let generated = shell.pages.migration.package.passphrase.as_str().to_owned();
        assert_eq!(generated.chars().count(), 29);
        let toast = shell.toasts.last().expect("toast");
        assert_eq!(toast.notice.text, PASSPHRASE_GENERATED);
        assert_eq!(toast.notice.kind, EventKind::Warn);
        shell.apply(Intent::GeneratePassphrase, &mut ws);
        let again = shell.pages.migration.package.passphrase.as_str();
        assert_ne!(again, generated);
        assert_eq!(again.chars().count(), 29, "replaced, not appended");
        shell.apply(Intent::NewMigration, &mut ws);
        assert_eq!(shell.pages.migration.package.passphrase.as_str(), "");
    }

    /// `toggleOverwrite`: only "Turn off backups" in the danger dialog turns backups
    /// off; a new migration turns them back on.
    #[test]
    fn backups_are_turned_off_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        ws.start_validation(Some("d3"), Default::default());
        shell.apply(Intent::Confirm(Confirmation::DisableBackups), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, DISABLE_BACKUPS_TITLE);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(shell.pages.migration.backup.overwrite);
        shell.apply(Intent::Confirm(Confirmation::DisableBackups), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        // Clicked with this workspace, not the frame helper's, to see it told.
        let at = text_rect(&shapes, "Turn off backups").center();
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                events: vec![Event::PointerMoved(at), button],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
            output.textures_delta.clear();
        }
        assert_eq!(shell.dialog, None);
        assert!(!shell.pages.migration.backup.overwrite);
        assert!(!shell.pages.migration.package.secrets, "not the secrets");
        assert_eq!(
            ws.state().validation.status,
            RunStatus::Idle,
            "checked again"
        );
        shell.apply(Intent::NewMigration, &mut ws);
        assert!(shell.pages.migration.backup.overwrite);
    }

    /// `toggleSecrets`: only "Include secrets" in the danger dialog turns secrets on.
    #[test]
    fn secrets_are_included_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        ws.start_validation(Some("d3"), Default::default());
        shell.apply(Intent::Confirm(Confirmation::IncludeSecrets), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, INCLUDE_SECRETS_TITLE);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(!shell.pages.migration.package.secrets);
        assert_ne!(
            ws.state().validation.status,
            RunStatus::Idle,
            "Cancel kept it"
        );
        shell.apply(Intent::Confirm(Confirmation::IncludeSecrets), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        // Clicked with this workspace, not the frame helper's, to see it told.
        let at = text_rect(&shapes, "Include secrets").center();
        for pressed in [true, false] {
            let events = vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ];
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
            output.textures_delta.clear();
        }
        assert_eq!(shell.dialog, None);
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
        assert!(shell.pages.migration.package.secrets);
        assert!(
            !shell.pages.migration.choice.agent_approved(),
            "not the agent"
        );
    }

    /// The shell validates on the workspace for the destination given; a new migration
    /// forgets the run.
    #[test]
    fn validation_runs_on_the_workspace() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::StartValidation(Some("d3".into()), false), &mut ws);
        assert_eq!(ws.state().validation.status, RunStatus::Running);
        let space = &ws.state().validation.checks[4].detail;
        assert!(space.contains("free on WORKSTATION-NEW"), "{space}");
        ws.advance(8);
        assert_eq!(ws.state().validation.status, RunStatus::Done);
        shell.apply(Intent::NewMigration, &mut ws);
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
        assert_eq!(ws.state().validation.completed, 0);
    }

    /// The shell runs the diagnostics on the workspace, toasts the elevation, and a new
    /// migration forgets the run.
    #[test]
    fn diagnostics_run_on_the_workspace() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::StartDiagnostics("d1".into()), &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        ws.advance(5);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Blocked);
        shell.apply(Intent::GrantElevation, &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        assert_eq!(
            shell.toasts.last().map(|t| t.notice.text.as_str()),
            Some("Elevation granted for this session (simulated UAC prompt).")
        );
        shell.apply(Intent::SourceChanged, &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        shell.apply(Intent::StartDiagnostics("d1".into()), &mut ws);
        shell.apply(Intent::StartScan("d1".into()), &mut ws);
        shell.apply(Intent::SimulateSourceChange, &mut ws);
        assert_eq!(ws.state().scan.status, RunStatus::Running);
        assert!(ws.state().scan.stale);
        shell.apply(Intent::NewMigration, &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
        assert!(!ws.state().scan.stale);

        shell.apply(Intent::StartScan("d1".into()), &mut ws);
        ws.advance(10);
        shell.apply(Intent::SimulateSourceChange, &mut ws);
        shell.apply(Intent::RevalidateScan, &mut ws);
        assert_eq!(
            shell.toasts.last().map(|t| t.notice.text.as_str()),
            Some("Re-validating snapshot SNAP-0412…")
        );
        assert!(!ws.state().scan.stale);
        shell.apply(Intent::SourceChanged, &mut ws);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
    }

    /// Opening a device's diagnostics from Device Manager selects it, resets the shared
    /// run to idle, and opens the Devices group's Diagnostics (the mockup's `d.diag`:
    /// `selDev`, `resetSim('diag')`, `go`).
    #[test]
    fn opening_device_diagnostics_selects_resets_and_routes() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::StartDiagnostics("d1".into()), &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        shell.apply(Intent::OpenDiagnostics("d2".into()), &mut ws);
        assert_eq!(ws.state().selected_device, "d2");
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        assert_eq!(shell.route, Route::new(Page::Devices, "diagnostics"));
        // The page's Run diagnostics starts the selected device's run.
        shell.apply(Intent::StartDiagnostics("d2".into()), &mut ws);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
    }

    /// The selection lives in the workspace: a new source keeps it (`setSrc`), a new
    /// migration clears it (`freshW`).
    #[test]
    fn dependency_decisions_run_on_the_workspace() {
        use crate::application::services::workspace::Decision;
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let decision = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .dependencies
                .iter()
                .find(|d| d.id == id)
                .and_then(|d| d.decision)
        };
        shell.apply(
            Intent::SetDependency("wsl2".into(), Decision::Skip),
            &mut ws,
        );
        shell.apply(
            Intent::ApproveDependencies(vec!["vsbuild".into(), "pgext".into()]),
            &mut ws,
        );
        assert_eq!(decision(&ws, "wsl2"), Some(Decision::Skip));
        assert_eq!(decision(&ws, "vsbuild"), Some(Decision::Install));
        assert_eq!(decision(&ws, "pgext"), Some(Decision::Install));
        assert_eq!(decision(&ws, "vcredist"), None);
        shell.apply(Intent::NewMigration, &mut ws);
        assert!(ws.state().dependencies.iter().all(|d| d.decision.is_none()));
    }

    #[test]
    fn conflict_resolutions_run_on_the_workspace() {
        use crate::application::services::workspace::{ConflictResolution, Method};
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let choice = |ws: &SimulatedWorkspace, i: usize| ws.state().conflicts[i].choice;
        shell.apply(
            Intent::SetConflict("c1".into(), ConflictResolution::Overwrite),
            &mut ws,
        );
        assert_eq!(choice(&ws, 0), Some(ConflictResolution::Overwrite));
        // Nothing is selected: Choose the safest leaves the conflicts of no item alone.
        shell.apply(Intent::ResolveSafest, &mut ws);
        assert_eq!(choice(&ws, 1), None);
        shell.apply(Intent::ToggleItem("vscode".into()), &mut ws);
        shell.apply(
            Intent::SetMethod("vscode".into(), Some(Method::Reinstall)),
            &mut ws,
        );
        shell.apply(Intent::ResolveSafest, &mut ws);
        assert_eq!(choice(&ws, 1), Some(ConflictResolution::Merge));
        shell.apply(Intent::NewMigration, &mut ws);
        assert!(ws.state().conflicts.iter().all(|c| c.choice.is_none()));
    }

    /// Start asks once more; only its "Start migration" asks the workspace, which still
    /// refuses a migration the wizard did not approve.
    #[test]
    fn the_migration_starts_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::Confirm(Confirmation::StartMigration), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Start the migration?");
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(shell.toasts.is_empty(), "Cancel starts nothing");
        shell.apply(Intent::Confirm(Confirmation::StartMigration), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        let yes = texts(&shapes)
            .into_iter()
            .rfind(|(t, _)| t == "Start migration")
            .expect("the dialog's button")
            .1;
        click(&ctx, &mut shell, yes.center());
        assert_eq!(shell.dialog, None);
        // The test frames' workspace is the fixture: nothing approved, nothing started.
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.kind, EventKind::Err);
        assert!(toast.text.starts_with("The migration did not start."));
    }

    /// Text split across lines in the source keeps one space at the break.
    #[test]
    fn long_texts_have_single_spaces() {
        use crate::application::services::workspace::StartBlocker::*;
        let reasons = [
            NothingSelected,
            MethodsUnset,
            DependenciesPending,
            NotValidated,
            ValidationFailed,
            ConflictsUnresolved,
            AlreadyRunning,
            NeedsRecovery,
        ]
        .map(|b| b.reason());
        let texts = [
            CANCEL_JOB_BODY,
            CANCEL_QUEUED_BODY,
            CANCEL_LISTED_BODY,
            DISCARD_JOB_BODY,
            INCLUDE_SECRETS_BODY,
            DISABLE_BACKUPS_BODY,
            ROLL_BACK_BODY,
        ];
        for text in reasons.iter().chain(&texts) {
            assert!(!text.contains("  "), "{text:?}");
        }
        // BackupCfg.dc.html's `toggleOverwrite` body, word for word.
        assert_eq!(
            DISABLE_BACKUPS_BODY,
            "Files that are overwritten on the destination will not be saved. This cannot be \
             undone from MigrateX."
        );
    }

    /// Cancel job asks first, names the job the page follows, and cancels only on the
    /// dialog's own button.
    #[test]
    fn a_job_is_cancelled_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::Confirm(Confirmation::CancelJob), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Cancel MX-2041?");
        // Progress.dc.html's `cancel` body, word for word.
        assert_eq!(
            CANCEL_JOB_BODY,
            "The job stops at the current checkpoint. Items already written to the destination \
             stay there; MigrateX will not delete them. The source is not affected."
        );
        text_rect(&shapes, CANCEL_JOB_BODY);
        let cancel = texts(&shapes)
            .into_iter()
            .find(|(t, _)| t == "Cancel")
            .expect("Cancel")
            .1;
        click(&ctx, &mut shell, cancel.center());
        assert_eq!(shell.dialog, None);
        assert!(shell.toasts.is_empty(), "Cancel keeps the job");
        shell.apply(Intent::Confirm(Confirmation::CancelJob), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel job").center());
        assert_eq!(shell.dialog, None);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "MX-2041 cancelled (simulated).");
        // Applied to a workspace, the intent cancels that job only.
        shell.apply(Intent::CancelJob("MX-2041".into()), &mut ws);
        let status = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .jobs
                .iter()
                .find(|j| j.id == id)
                .expect("job")
                .status
        };
        assert_eq!(status(&ws, "MX-2041"), JobStatus::Cancelled);
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::InterruptJob("MX-2041".into()), &mut ws);
        assert_eq!(status(&ws, "MX-2041"), JobStatus::Interrupted);
        assert_eq!(
            shell.toasts.last().expect("a toast").notice.text,
            "MX-2041 interrupted (simulated)."
        );
        shell.apply(Intent::SetSpeed(4), &mut ws);
        assert_eq!(ws.state().speed, 4);
        shell.apply(Intent::FocusJob("MX-2038".into()), &mut ws);
        assert_eq!(ws.state().focus_job, "MX-2038");
        shell.apply(
            Intent::OpenJob {
                job: "MX-2041".into(),
                sub: "progress",
            },
            &mut ws,
        );
        assert_eq!(ws.state().focus_job, "MX-2041");
        assert_eq!(shell.route, Route::new(Page::Migration, "progress"));
    }

    /// Discard asks first, names the job Recovery shows, and cancels that job only on
    /// the dialog's own button (`rollback`).
    #[test]
    fn partial_data_is_discarded_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let discard = || Intent::Confirm(Confirmation::DiscardJob("MX-2038".into()));
        shell.apply(discard(), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Discard partial data for MX-2038?");
        // Recovery.dc.html's `rollback` body, word for word.
        assert_eq!(
            DISCARD_JOB_BODY,
            "Partially written files in the staging folder are removed and the job is \
             cancelled. Items that completed before the interruption stay on the destination. \
             The source is not touched."
        );
        text_rect(&shapes, DISCARD_JOB_BODY);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(shell.toasts.is_empty(), "Cancel keeps the job");
        shell.apply(discard(), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        click(
            &ctx,
            &mut shell,
            text_rect(&shapes, "Discard and cancel").center(),
        );
        assert_eq!(shell.dialog, None);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "MX-2038 cancelled (simulated).");
    }

    /// Results' Roll back asks first and only plans the rollback from the dialog's own
    /// button (`rollback`).
    #[test]
    fn a_rollback_is_planned_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let roll_back = || Intent::Confirm(Confirmation::RollBack);
        shell.apply(roll_back(), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Roll back destination changes?");
        // Results.dc.html's `rollback` body, word for word.
        assert_eq!(
            ROLL_BACK_BODY,
            "MigrateX restores backed-up files and removes what this job installed or \
             created, using the restore point and backup copies. Files you changed after the \
             job are listed first and are not removed.\n\n(Simulated)"
        );
        text_rect(&shapes, &ROLL_BACK_BODY.replace('\n', " "));
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None);
        assert!(shell.toasts.is_empty(), "Cancel changes nothing");
        shell.apply(roll_back(), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        click(&ctx, &mut shell, text_rect(&shapes, "Roll back").center());
        assert_eq!(shell.dialog, None);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(
            toast.text,
            "Rollback plan prepared (simulated). Review it in the Job Center."
        );
        assert_eq!(toast.kind, EventKind::Info);
    }

    /// Retry fixes the failed item it names, toasts once, and ignores an item that did
    /// not fail.
    #[test]
    fn a_failed_item_is_retried_from_its_row() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::with_failing_job();
        let retry = |item: &str| Intent::RetryItem {
            job: "MX-2040".into(),
            item: item.into(),
        };
        shell.apply(retry("docs"), &mut ws);
        assert!(shell.toasts.is_empty(), "docs did not fail");
        assert!(ws.state().retried.is_empty());
        shell.apply(retry("node"), &mut ws);
        assert!(ws.state().is_retried("MX-2040", "node"));
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "Retry succeeded (simulated). Item re-verified.");
        assert_eq!(toast.kind, EventKind::Ok);
        shell.apply(retry("node"), &mut ws);
        assert_eq!(shell.toasts.len(), 1, "once");
    }

    /// Recovery's intents: a chip forgets the validation, Resume opens Migration
    /// Progress only once the checkpoint is validated, and Recover opens Recovery on
    /// its job.
    #[test]
    fn a_job_is_resumed_from_recovery() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let recovery = Route::new(Page::Migration, "recovery");
        shell.apply(
            Intent::OpenJob {
                job: "MX-2036".into(),
                sub: "recovery",
            },
            &mut ws,
        );
        assert_eq!(
            (ws.state().focus_job.as_str(), shell.route),
            ("MX-2036", recovery)
        );
        shell.apply(Intent::ValidateCheckpoint("MX-2038".into()), &mut ws);
        assert_eq!(ws.state().checkpoint_validation.job, "MX-2038");
        shell.apply(Intent::PickRecovery("MX-2038".into()), &mut ws);
        assert_eq!(ws.state().focus_job, "MX-2038");
        assert_eq!(ws.state().checkpoint_validation.status, RunStatus::Idle);
        shell.apply(Intent::ResumeFrom("MX-2038".into()), &mut ws);
        assert_eq!(shell.route, recovery, "not validated");
        assert!(shell.toasts.is_empty());
        shell.apply(Intent::ValidateCheckpoint("MX-2038".into()), &mut ws);
        ws.advance(5);
        shell.apply(Intent::ResumeFrom("MX-2038".into()), &mut ws);
        assert_eq!(shell.route, Route::new(Page::Migration, "progress"));
        assert_eq!(
            shell.toasts.last().expect("a toast").notice.text,
            "Resumed MX-2038 from its validated checkpoint."
        );
    }

    /// Verification runs on a finished job and not on one still running.
    #[test]
    fn a_job_is_verified_from_its_page() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        shell.apply(Intent::VerifyJob("MX-2041".into()), &mut ws);
        assert_eq!(ws.state().verification.status, RunStatus::Idle);
        shell.apply(Intent::VerifyJob("MX-2039".into()), &mut ws);
        assert_eq!(
            ws.state().verification.of("MX-2039"),
            (RunStatus::Running, 0)
        );
    }

    /// The active-job pill opens Migration Progress on the job it names.
    #[test]
    fn the_job_pill_follows_its_job() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        ws.focus_job("MX-2038");
        let run = |shell: &mut Shell, ws: &mut SimulatedWorkspace, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PROBE)),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| shell.show(ui, ws));
            out.textures_delta.clear();
            out.shapes.into_iter().map(|c| c.shape).collect::<Vec<_>>()
        };
        run(&mut shell, &mut ws, vec![]);
        let shapes = run(&mut shell, &mut ws, vec![]);
        let at = text_rect(&shapes, "MX-2041 · 43%").center();
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(&mut shell, &mut ws, vec![Event::PointerMoved(at)]);
        run(&mut shell, &mut ws, vec![button(true)]);
        run(&mut shell, &mut ws, vec![button(false)]);
        assert_eq!(shell.route, Route::new(Page::Migration, "progress"));
        assert_eq!(ws.state().focus_job, "MX-2041");
    }

    #[test]
    fn start_migration_needs_the_approval_and_the_workspace() {
        use crate::application::services::workspace::needed_dependencies;
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let page = &mut shell.pages.migration;
        page.choice.source = Some("d1".into());
        page.choice.destination = Some("d3".into());
        ws.select_recommended();
        ws.apply_recommended_methods();
        let needed: Vec<String> = needed_dependencies(ws.state())
            .iter()
            .map(|(d, _)| d.id.clone())
            .collect();
        ws.approve_dependencies(&needed);
        ws.start_validation(Some("d3"), Default::default());
        ws.advance(8);
        shell.apply(Intent::ResolveSafest, &mut ws);
        let jobs = ws.state().jobs.len();
        let last = |shell: &Shell| shell.toasts.last().expect("a toast").notice.clone();
        shell.apply(Intent::StartMigration, &mut ws);
        assert_eq!(
            last(&shell).text,
            format!("The migration did not start. {NOT_APPROVED}")
        );
        assert_eq!(ws.state().jobs.len(), jobs);
        let page = &mut shell.pages.migration;
        page.confirm.ack = [true; 3];
        page.confirm.typed = "WORKSTATION-NEW".into();
        ws.reset_conflicts();
        shell.apply(Intent::StartMigration, &mut ws);
        assert_eq!(
            last(&shell),
            Notice {
                text: "The migration did not start. Resolve every conflict first.".into(),
                kind: EventKind::Err,
            }
        );
        assert_eq!(ws.state().jobs.len(), jobs);
        assert!(!shell.pages.migration.started);
        shell.apply(Intent::ResolveSafest, &mut ws);
        shell.apply(Intent::StartMigration, &mut ws);
        assert_eq!(last(&shell).kind, EventKind::Info);
        assert_eq!(ws.state().jobs.len(), jobs + 1);
        assert_eq!(ws.state().jobs[0].id, "MX-2044");
        assert!(shell.pages.migration.started);
        assert_eq!(shell.route, Route::new(Page::Migration, "progress"));
        let started = ws.state().jobs.clone();
        shell.apply(Intent::StartMigration, &mut ws);
        assert_eq!(last(&shell).kind, EventKind::Err, "not started over");
        assert_eq!(ws.state().jobs, started);
        shell.apply(Intent::NewMigration, &mut ws);
        assert!(!shell.pages.migration.started);
        assert_eq!(shell.pages.migration.confirm.ack, [false; 3]);
    }

    #[test]
    fn item_selection_runs_on_the_workspace() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let selected =
            |ws: &SimulatedWorkspace| ws.state().items.iter().filter(|i| i.selected).count();
        shell.apply(Intent::ToggleItem("git".into()), &mut ws);
        assert_eq!(selected(&ws), 1);
        shell.apply(
            Intent::SetSelected(vec!["vscode".into(), "pg".into()], true),
            &mut ws,
        );
        assert_eq!(selected(&ws), 3);
        shell.apply(Intent::SourceChanged, &mut ws);
        assert_eq!(selected(&ws), 3);
        shell.apply(Intent::ClearSelection, &mut ws);
        assert_eq!(selected(&ws), 0);
        shell.apply(Intent::SelectRecommended, &mut ws);
        assert_eq!(selected(&ws), 14);
        assert_eq!(
            shell.toasts.last().map(|t| t.notice.text.as_str()),
            Some("Recommended items selected. Secrets stay unselected on purpose.")
        );
        shell.apply(
            Intent::SetMethod(
                "git".into(),
                Some(crate::application::services::workspace::Method::Export),
            ),
            &mut ws,
        );
        shell.apply(Intent::ApplyRecommendedMethods, &mut ws);
        assert_eq!(
            shell.toasts.last().map(|t| t.notice.text.as_str()),
            Some("Recommended methods applied to unset items. Review each row before continuing.")
        );
        let method = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .items
                .iter()
                .find(|i| i.id == id)
                .and_then(|i| i.method)
        };
        assert_eq!(
            method(&ws, "git"),
            Some(crate::application::services::workspace::Method::Export)
        );
        assert_eq!(
            method(&ws, "pg"),
            Some(crate::application::services::workspace::Method::Dump)
        );
        shell.apply(Intent::NewMigration, &mut ws);
        assert_eq!(selected(&ws), 0);
    }

    /// The wizard's footer sits along the bottom of the content, which ends above it;
    /// steps with their own actions have none.
    #[test]
    fn the_wizard_footer_ends_the_content() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::new(Page::Migration, "start"));
        let shapes = settle(&ctx, &mut shell);
        let back = text_rect(&shapes, "Back");
        assert!(
            near(back.center().y, PROBE.y - 57.0 / 2.0 + 0.5),
            "{back:?}"
        );
        let continue_ = text_rect(&shapes, "Continue to Diagnostics");
        assert!(
            near(continue_.right(), PROBE.x - 24.0 - 13.0 - 14.0 - 6.0),
            "{continue_:?}"
        );
        // Scrolled to the end, the page's last line stays above the footer.
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -2000.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        };
        frame(
            &ctx,
            &mut shell,
            PROBE,
            vec![Event::PointerMoved(pos2(800.0, 400.0)), wheel],
        );
        for _ in 0..30 {
            frame(&ctx, &mut shell, PROBE, vec![]);
        }
        let shapes = settle(&ctx, &mut shell);
        let note = texts(&shapes)
            .into_iter()
            .find(|t| t.0.starts_with("Your choices"))
            .expect("note");
        let foot_top = PROBE.y - 57.0;
        assert!(
            near(note.1.bottom(), foot_top - 24.0 - 13.0),
            "{:?}",
            note.1
        );
        shell.go(Route::new(Page::Migration, "confirm"));
        let shapes = settle(&ctx, &mut shell);
        assert!(texts(&shapes).iter().all(|t| t.0 != "Back"));
    }

    /// The sidebar counts: running jobs on the Job Center, unread notifications.
    #[test]
    fn sidebar_counts_follow_the_workspace() {
        let ws = SimulatedWorkspace::new(1);
        assert_eq!(nav_count(ws.state(), Page::Jobs), 1);
        assert_eq!(nav_count(ws.state(), Page::Notifications), 4);
        assert_eq!(nav_count(ws.state(), Page::Devices), 0);
    }

    /// The connection pill (`.ct-hide`) shows the destination's link while the top bar
    /// is wider than 980, and hides at the minimum window; it opens Device Manager.
    #[test]
    fn the_connection_pill_hides_on_a_narrow_bar() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let label = "LAN · WORKSTATION-NEW";
        let wide = settle(&ctx, &mut shell);
        let pill = text_rect(&wide, label);
        click(&ctx, &mut shell, pill.center());
        assert_eq!(shell.route, Route::new(Page::Devices, "manager"));
        let size = vec2(960.0, 640.0);
        frame(&ctx, &mut shell, size, vec![]);
        let narrow = frame(&ctx, &mut shell, size, vec![]);
        let shapes: Vec<Shape> = narrow.shapes.into_iter().map(|c| c.shape).collect();
        assert!(!texts(&shapes).iter().any(|t| t.0 == label));
    }

    /// At the minimum window the Dashboard's device count runs past its card into the
    /// page padding; `.content` clips at its padding box, so it stays visible.
    #[test]
    fn the_content_clips_at_its_padding_box() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let size = vec2(960.0, 2400.0);
        frame(&ctx, &mut shell, size, vec![]);
        let out = frame(&ctx, &mut shell, size, vec![]);
        let count = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Text(t)
                    if crate::ui::pages::test_support::unwrapped(t.galley.text())
                        == "5 online · 1 offline" =>
                {
                    Some((t.galley.rect.translate(t.pos.to_vec2()), c.clip_rect))
                }
                _ => None,
            })
            .expect("device count");
        let (text, clip) = count;
        assert!(
            text.right() > 240.0 + 24.0 + 672.0,
            "overflows the page: {text:?}"
        );
        assert!(clip.right() >= text.right(), "{clip:?} cuts {text:?}");
    }

    /// Icon-only controls carry the mockup's `aria-label`s.
    #[test]
    fn icon_controls_have_accessible_names() {
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, PROBE, vec![]);
        let out = frame(&ctx, &mut shell, PROBE, vec![]);
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        for name in [
            "Toggle sidebar",
            // The fixture's four unread notifications and its running job.
            "Notifications, 4 unread",
            "Active job MX-2041 · 43%",
            "Connection status: LAN · WORKSTATION-NEW",
            "Theme: light",
            "Application menu",
            "Job Center",
        ] {
            assert!(labels.iter().any(|l| l == name), "{name} in {labels:?}");
        }
    }

    /// Job Center's cancel asks first, words the body by whether the job ever ran, and
    /// cancels the row's own job only from the dialog's button.
    #[test]
    fn a_listed_job_is_cancelled_only_from_the_dialog() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(
            CANCEL_QUEUED_BODY,
            "The job is removed from the queue. Nothing has been changed on either PC."
        );
        assert_eq!(
            CANCEL_LISTED_BODY,
            "The job stops at its current checkpoint. Data already written to the destination \
             stays there."
        );
        let ask = |job: &str| Intent::Confirm(Confirmation::CancelListed(job.into()));
        shell.apply(ask("MX-2042"), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Cancel MX-2042?");
        text_rect(&shapes, CANCEL_QUEUED_BODY);
        let keep = text_rect(&shapes, "Cancel").center();
        click(&ctx, &mut shell, keep);
        assert_eq!(shell.dialog, None);
        assert!(shell.toasts.is_empty(), "Cancel keeps the job");
        shell.apply(ask("MX-2042"), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel job").center());
        assert_eq!(shell.dialog, None);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "MX-2042 cancelled (simulated).");
        // A job that ran stops at its checkpoint.
        shell.apply(ask("MX-2041"), &mut ws);
        let shapes = settle(&ctx, &mut shell);
        text_rect(&shapes, "Cancel MX-2041?");
        text_rect(&shapes, CANCEL_LISTED_BODY);
    }

    /// Job Center's intents reach the workspace, and a toast reports the two that start
    /// a job.
    #[test]
    fn job_center_intents_change_the_queue() {
        let mut shell = Shell::default();
        let mut ws = SimulatedWorkspace::new(1);
        let queue = |ws: &SimulatedWorkspace| -> Vec<String> {
            ws.state()
                .jobs
                .iter()
                .filter(|j| j.status == JobStatus::Queued)
                .map(|j| j.id.clone())
                .collect()
        };
        shell.apply(
            Intent::MoveQueued {
                job: "MX-2042".into(),
                later: true,
            },
            &mut ws,
        );
        assert_eq!(queue(&ws), ["MX-2043", "MX-2042"]);
        assert!(shell.toasts.is_empty(), "moving is silent");
        shell.apply(Intent::SetParallel(3), &mut ws);
        assert_eq!(ws.state().parallel_jobs, 3);
        shell.apply(Intent::StartQueued("MX-2043".into()), &mut ws);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "MX-2043 started (simulated).");
        shell.apply(Intent::RetryJob("MX-2036".into()), &mut ws);
        let toast = &shell.toasts.last().expect("a toast").notice;
        assert_eq!(toast.text, "MX-2036 retry (simulated).");
        assert_eq!(shell.toasts.len(), 2);
        shell.apply(Intent::RetryJob("MX-2036".into()), &mut ws);
        assert_eq!(shell.toasts.len(), 2, "a running job does not retry again");
    }

    /// Job Center forgets its filter, order and open job when left; its tab stays.
    #[test]
    fn job_center_keeps_its_tab_when_left() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::page(Page::Jobs));
        settle(&ctx, &mut shell);
        shell.pages.jobs = crate::ui::pages::jobs::JobsView::for_test(2, 3, false, Some("MX-2040"));
        shell.go(Route::page(Page::Dashboard));
        settle(&ctx, &mut shell);
        assert_eq!(
            shell.pages.jobs,
            crate::ui::pages::jobs::JobsView::for_test(2, 0, true, None)
        );
    }

    /// Every screen's painted texts and boxes with their colors, in both themes, for
    /// `scripts/fidelity/colors.py`. Writes to the file `MIGRATEX_COLOR_DUMP` names.
    /// The workspace of real data draws every screen, and shows what it has not read as
    /// unknown rather than as zero.
    #[test]
    fn every_screen_draws_the_local_workspace() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(FixtureAdapter::default()),
        );
        for (_, _, route) in crate::ui::navigation::SCREENS {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.go(route);
            let mut shapes = vec![];
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            let drawn: Vec<String> = texts(&shapes).into_iter().map(|(t, _)| t).collect();
            let has = |needle: &str| drawn.iter().any(|t| t.contains(needle));
            match (route.page, route.sub) {
                (Page::Dashboard, _) => {
                    // CPU, RAM, disk activity and network.
                    let unread = drawn.iter().filter(|t| *t == "Unavailable").count();
                    assert_eq!(unread, 4, "{drawn:?}");
                    assert!(has("Not installed"), "{drawn:?}");
                    assert!(!has("Simulated metrics") && !has("0 of 0 GB"), "{drawn:?}");
                }
                (Page::Devices, "details") => assert!(!has("0 detected"), "{drawn:?}"),
                _ => {}
            }
        }
    }

    /// The local workspace looks for no conflicts and no dependencies: no screen may
    /// report that as "none found".
    #[test]
    fn what_was_not_checked_does_not_read_as_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut adapter = read_computer();
        adapter.applications = Some(Findings::complete(vec![ApplicationInfo {
            key: "tool".to_owned(),
            name: "Tool".to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }]));
        let mut ws =
            LocalWorkspace::new("THIS-PC", DeviceStore::new(dir.path()), Arc::new(adapter));
        ws.start_scan("local");
        let deadline = Instant::now() + Duration::from_secs(10);
        while ws.state().scan.status != RunStatus::Done {
            assert!(Instant::now() < deadline, "the scan never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        let ids: Vec<String> = ws.state().items.iter().map(|i| i.id.clone()).collect();
        ws.set_selected(&ids, true);
        assert!(ws.state().items.iter().any(|i| i.selected));
        let mut failures = vec![];
        for sub in ["deps", "preview", "conflicts", "backup", "confirm"] {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.go(Route::new(Page::Migration, sub));
            let mut shapes = vec![];
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            let drawn: Vec<String> = texts(&shapes).into_iter().map(|(t, _)| t).collect();
            let has = |needle: &str| drawn.iter().any(|t| t.contains(needle));
            // Preview also shows it in the Conflicts column: the restart line is its own.
            if sub == "preview" && !has("Not checked whether a restart is needed") {
                failures.push(format!("{sub}: restart line"));
            }
            if sub == "preview" && !has("at least 1") {
                failures.push(format!("{sub}: changes not a lower bound"));
            }
            if !has("Not checked") {
                failures.push(format!("{sub}: no \"Not checked\""));
            }
            for claim in [
                "No conflicts for your selection",
                "clashes",
                "already exist on",
                "0 resolved",
                "items may overwrite",
                "No dependencies detected",
                "Approve all required",
                "No restart is planned",
                "0 approved",
            ] {
                if has(claim) {
                    failures.push(format!("{sub} claims {claim:?}"));
                }
            }
        }
        assert_eq!(failures, Vec::<String>::new());
    }

    /// The sample's made-up facts and "simulated" marks belong to the sample alone.
    #[test]
    fn the_local_workspace_shows_none_of_the_sample_text() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(read_computer()),
        );
        ws.start_scan("local");
        let deadline = Instant::now() + Duration::from_secs(10);
        while ws.state().scan.status != RunStatus::Done {
            assert!(Instant::now() < deadline, "the scan never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        ws.start_diagnostics("local");
        while ws.state().diagnostics.status != RunStatus::Done {
            assert!(Instant::now() < deadline, "the diagnostics never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        assert_eq!(ws.state().settings.store_path, "", "no folder was chosen");
        let saved = crate::application::services::workspace::Settings::decode(
            &ws.state().settings.encode(),
        )
        .expect("saved");
        assert_eq!(saved.store_path, "", "a restart brings no folder back");
        let screens = crate::ui::navigation::SCREENS
            .iter()
            .map(|(_, _, route)| (*route, 0))
            .chain((0..7).map(|tab| (Route::new(Page::Devices, "details"), tab)))
            .chain((0..4).map(|tab| (Route::new(Page::Packages, ""), tab)));
        let mut failures = vec![];
        for (route, tab) in screens {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.pages.migration.use_as_source(ws.state(), "local");
            shell.go(route);
            let mut shapes = vec![];
            for i in 0..3 {
                if i == 1 {
                    shell.pages.device_details.tab = tab;
                    shell.pages.packages.tab = tab;
                }
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            let drawn: Vec<String> = texts(&shapes).into_iter().map(|(t, _)| t).collect();
            for claim in [
                "imulate",
                "192.168.1.0/24",
                "Secure Boot",
                "2.0 present",
                "14 Mar 2022",
                "English (US)",
                "Bangkok",
                "1 Gbps",
                "2 ms",
                "3F:A2:11",
                "inbound allowed",
                // MigrateX installs nothing: an application is the user's to install.
                "Applications are installed",
                // Backup places and a restore point nothing provides.
                "SAMSUNG-T7",
                "NAS-DS920",
                "D:\\MigrateX",
                "USB 3.2",
                "Will be created",
                "+ restore point",
                "File picking is simulated",
                // Nothing is judged, only these are scanned, and no SSH key or
                // browser login is looked for.
                "No blocking issues",
                "settings and user data",
                "this prototype",
                "browser-saved",
                "dev-workstation-2026-12",
            ] {
                if drawn.iter().any(|t| t.contains(claim)) {
                    failures.push(format!("{:?} {} {tab}: {claim}", route.page, route.sub));
                }
            }
            // What is said instead, so an empty screen does not pass.
            for (page, sub, said) in [
                (Page::Migration, "diagnostics", "do not decide"),
                (
                    Page::Migration,
                    "scan",
                    "environment variables and Git settings",
                ),
                (Page::Migration, "package", "detects as secrets"),
                (Page::Migration, "package", "migratex-package"),
            ] {
                if (route.page, route.sub) == (page, sub) && !drawn.iter().any(|t| t.contains(said))
                {
                    failures.push(format!("{page:?} {sub} {tab}: missing {said}"));
                }
            }
        }
        assert_eq!(failures, Vec::<String>::new());
    }

    /// The Backup page's choices reach the plan: one this version cannot honour fails
    /// the validation instead of being dropped for the default.
    #[test]
    fn a_backup_place_that_cannot_be_used_fails_validation() {
        use crate::application::services::workspace::ValidationOutcome;
        use crate::ui::pages::migration::backup::Location;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut adapter = read_computer();
        adapter.applications = Some(Findings::complete(vec![ApplicationInfo {
            key: "tool".to_owned(),
            name: "Tool".to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }]));
        let mut ws =
            LocalWorkspace::new("THIS-PC", DeviceStore::new(dir.path()), Arc::new(adapter));
        ws.add_device(NewDevice {
            name: "REMOTE-PC".to_owned(),
            address: "192.168.1.30".to_owned(),
            connection: "LAN".to_owned(),
            role: DeviceRole::Destination,
        })
        .expect("added");
        let remote = ws.state().devices[1].id.clone();
        ws.start_scan("local");
        let deadline = Instant::now() + Duration::from_secs(10);
        while ws.state().scan.status != RunStatus::Done {
            assert!(Instant::now() < deadline, "the scan never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        let ids: Vec<String> = ws.state().items.iter().map(|i| i.id.clone()).collect();
        ws.set_selected(&ids, true);
        let methods: Vec<_> = ws
            .state()
            .items
            .iter()
            .filter_map(|item| Some((item.id.clone(), *item.methods.first()?)))
            .collect();
        for (id, method) in methods {
            ws.set_method(&id, Some(method));
        }
        let mut shell = Shell::default();
        shell.pages.migration.backup.location = Location::Ssd;
        shell.apply(Intent::StartValidation(Some(remote), false), &mut ws);
        while ws.state().validation.status == RunStatus::Running {
            assert!(Instant::now() < deadline, "the validation never ended");
            ws.advance(1);
        }
        let first = &ws.state().validation.checks[0];
        assert_eq!(first.outcome, ValidationOutcome::Failed, "{}", first.detail);
        assert!(first.detail.contains("destination PC"), "{}", first.detail);
    }

    /// The dialog, the toasts and the clipboard text of real data claim no simulation,
    /// and the Backup page's unusable choices stay unused.
    #[test]
    fn the_local_workspace_says_nothing_is_simulated_when_asked() {
        use crate::ui::pages::migration::backup::BackupForm;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(read_computer()),
        );
        assert!(!BackupForm::default().policy(ws.state()).restore_point);
        let ctx = ctx();
        let mut shell = Shell::default();
        let draw = |shell: &mut Shell, ws: &mut LocalWorkspace, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, ws));
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .map(|c| c.shape)
                .collect::<Vec<_>>()
        };
        shell.dialog = Some(Dialog::About);
        let mut drawn = vec![];
        for _ in 0..2 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        assert!(
            drawn.iter().any(|t| t.0.contains("MigrateX 0.")),
            "{drawn:?}"
        );
        assert!(drawn.iter().all(|t| !t.0.contains("imulated")), "{drawn:?}");
        // Before anything has run, too.
        for (sub, said) in [
            ("scan", "environment variables and Git settings"),
            ("scan", "Start the scan to list what can be migrated."),
            ("diagnostics", "read this device's facts"),
        ] {
            shell.dialog = None;
            shell.go(Route::new(Page::Migration, sub));
            for _ in 0..3 {
                drawn = texts(&draw(&mut shell, &mut ws, vec![]));
            }
            assert!(
                drawn.iter().any(|t| t.0.contains(said)),
                "{said}: {drawn:?}"
            );
            assert!(
                drawn.iter().all(|t| !t.0.contains("this prototype")),
                "{drawn:?}"
            );
        }
        // A saved cloud switch offers no cloud: nothing uploads.
        shell.dialog = None;
        ws.set_flag(SettingFlag::Cloud, true);
        shell.go(Route::new(Page::Migration, "transfer"));
        for _ in 0..3 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        assert!(
            drawn.iter().all(|t| !t.0.contains("Provider configured")),
            "{drawn:?}"
        );
        shell.go(Route::new(Page::Migration, "package"));
        for _ in 0..3 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        let secrets = "Include detected secrets";
        assert!(drawn.iter().any(|t| t.0 == secrets), "{drawn:?}");
        // Nothing is compressed, so the item list does not speak of it.
        shell.go(Route::new(Page::Migration, "items"));
        for _ in 0..3 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        assert!(
            drawn.iter().all(|t| !t.0.contains("compression")),
            "{drawn:?}"
        );
        shell.go(Route::new(Page::Migration, "package"));
        for _ in 0..3 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        // The package is one uncompressed folder, whatever the sample offers.
        for said in ["One package folder", "None (fastest)", "Splitting is not"] {
            assert!(
                drawn.iter().any(|t| t.0.contains(said)),
                "{said}: {drawn:?}"
            );
        }
        let not_yet = drawn.iter().any(|t| t.0.contains("Compression is not"));
        assert!(not_yet, "{drawn:?}");
        // Settings > Diagnostics says what the scan cache button really does.
        shell.go(Route::page(Page::Settings));
        for i in 0..3 {
            if i == 1 {
                shell.pages.settings.section = 9;
            }
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        let caption = "The next scan reads everything again.";
        assert!(drawn.iter().any(|t| t.0.contains(caption)), "{drawn:?}");
        assert!(
            drawn.iter().all(|t| !t.0.contains("Removes cached")),
            "{drawn:?}"
        );
        // Turning secrets on says what a real package would take.
        shell.dialog = None;
        shell.apply(Intent::Confirm(Confirmation::IncludeSecrets), &mut ws);
        for _ in 0..2 {
            drawn = texts(&draw(&mut shell, &mut ws, vec![]));
        }
        let title = "Include detected secrets?";
        assert!(drawn.iter().any(|t| t.0 == title), "{drawn:?}");
        let asks = "detects as secrets will be written";
        assert!(drawn.iter().any(|t| t.0.contains(asks)), "{drawn:?}");
        shell.dialog = None;
        shell.go(Route::new(Page::Migration, "items"));
        let mut shapes = vec![];
        for _ in 0..2 {
            shapes = draw(&mut shell, &mut ws, vec![]);
        }
        let at = text_rect(&shapes, "Save draft").center();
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
            shapes = draw(&mut shell, &mut ws, events);
        }
        // After the click: its toast would cover the button.
        shell.apply(Intent::ClearScanCache, &mut ws);
        // A new toast takes a sizing frame before it paints.
        for _ in 0..2 {
            shapes.extend(draw(&mut shell, &mut ws, vec![]));
        }
        let said: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
        for toast in ["Drafts are not saved", "The next scan will read everything"] {
            assert!(said.iter().any(|t| t.contains(toast)), "{toast}: {said:?}");
        }
        assert!(
            said.iter().all(|t| !t.contains("imulated")
                && !t.contains("Draft saved")
                && !t.contains("Scan cache cleared")),
            "{said:?}"
        );
        ws.set_store_path("D:\\Store".to_owned());
        for (route, dialog) in [
            (
                Route::page(Page::Settings),
                Some(Confirmation::AllowExportingSecrets),
            ),
            (Route::page(Page::Packages), None),
        ] {
            shell.go(route);
            shell.pages.settings.section = 5;
            shell.pages.packages.tab = 3;
            shell.dialog = dialog.map(Dialog::Confirm);
            for _ in 0..3 {
                drawn = texts(&draw(&mut shell, &mut ws, vec![]));
            }
            for sample in ["private keys", "saved passwords", "E:\\MigrateX"] {
                assert!(
                    drawn.iter().all(|t| !t.0.contains(sample)),
                    "{sample:?}: {drawn:?}"
                );
            }
        }
        assert!(drawn.iter().any(|t| t.0.contains("D:\\Store")), "{drawn:?}");
    }

    /// Every tab that shows a device or the store: nothing unread reads as a fact.
    #[test]
    fn the_local_workspace_claims_nothing_it_has_not_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(FixtureAdapter::default()),
        );
        ws.add_device(NewDevice {
            name: "REMOTE-PC".to_owned(),
            address: "192.168.1.30".to_owned(),
            connection: "LAN".to_owned(),
            role: DeviceRole::Destination,
        })
        .expect("added");
        let remote = ws.state().devices[1].id.clone();
        ws.select_device(&remote);
        let mut draw = |page, sub, tab| {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.go(Route::new(page, sub));
            let mut shapes = vec![];
            for i in 0..3 {
                // The first frame resets the views of the pages not shown.
                if i == 1 {
                    shell.pages.device_details.tab = tab;
                    shell.pages.packages.tab = tab;
                }
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            texts(&shapes)
                .into_iter()
                .map(|(t, _)| t)
                .collect::<Vec<_>>()
        };
        let mut all = vec![];
        for tab in 0..7 {
            all.push((
                format!("details {tab}"),
                draw(Page::Devices, "details", tab),
            ));
        }
        for tab in 0..4 {
            all.push((format!("packages {tab}"), draw(Page::Packages, "", tab)));
        }
        all.push(("dashboard".to_owned(), draw(Page::Dashboard, "", 0)));
        let of = |screen: &str| &all.iter().find(|(s, _)| s == screen).expect("drawn").1;
        let after = |screen: &str, label: &str| {
            let drawn = of(screen);
            let at = drawn.iter().position(|t| t == label).expect(label);
            drawn[at + 1].clone()
        };
        assert_eq!(after("details 0", "Agent"), "\u{2014}");
        assert_eq!(after("details 2", "Pending restart"), "\u{2014}");
        assert_eq!(after("dashboard", "Available"), "\u{2014}");
        for (screen, drawn) in &all {
            assert!(
                !drawn
                    .iter()
                    .any(|t| t.contains("Available 0") || t == "Capacity 0 MB"),
                "{screen}: {drawn:?}"
            );
        }
        assert!(of("packages 3").iter().any(|t| t == "Capacity \u{2014}"));
    }

    /// A computer as an adapter reports it, with a volume too small to count in GB.
    fn read_computer() -> FixtureAdapter {
        let disk = |name: &str, capacity_bytes: u64, system| Disk {
            name: name.to_owned(),
            kind: DiskKind::Unknown,
            capacity_bytes,
            used_bytes: capacity_bytes / 2,
            system,
        };
        FixtureAdapter {
            diagnostics: Some(Findings::complete(DeviceCapabilities {
                os: "Windows".to_owned(),
                os_build: None,
                cpu: Some("Test CPU".to_owned()),
                memory_bytes: Some(16 << 30),
                gpu: None,
                disks: vec![disk("C:", 500 << 30, true), disk("E:", 512 << 20, false)],
                agent_version: None,
            })),
            applications: Some(Findings::complete(Vec::new())),
            ..FixtureAdapter::default()
        }
    }

    /// What this computer is made of draws on every tab, and a run that read it does not
    /// show under another device.
    #[test]
    fn a_diagnostics_run_counts_only_for_the_device_it_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(read_computer()),
        );
        ws.add_device(NewDevice {
            name: "REMOTE-PC".to_owned(),
            address: "192.168.1.30".to_owned(),
            connection: "LAN".to_owned(),
            role: DeviceRole::Destination,
        })
        .expect("added");
        ws.start_diagnostics("local");
        let deadline = Instant::now() + Duration::from_secs(10);
        while ws.state().diagnostics.status != RunStatus::Done || ws.state().details.is_empty() {
            assert!(Instant::now() < deadline, "the read never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        let draw = |ws: &mut LocalWorkspace, sub, tab| {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.go(Route::new(Page::Devices, sub));
            let mut shapes = vec![];
            for i in 0..3 {
                if i == 1 {
                    shell.pages.device_details.tab = tab;
                }
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            texts(&shapes)
                .into_iter()
                .map(|(t, _)| t)
                .collect::<Vec<_>>()
        };
        let has = |drawn: &[String], text: &str| drawn.iter().any(|t| t == text);
        for tab in 0..7 {
            draw(&mut ws, "details", tab);
        }
        assert!(
            has(&draw(&mut ws, "details", 3), "0 GB"),
            "the small volume"
        );
        assert_eq!(ws.state().details[0].volumes[1].used_pct(), 0.0);
        let own = draw(&mut ws, "diagnostics", 0);
        assert!(has(&own, "Test CPU"), "{own:?}");

        let remote = ws.state().devices[1].id.clone();
        ws.select_device(&remote);
        let other = draw(&mut ws, "diagnostics", 0);
        assert!(!has(&other, "Test CPU"), "{other:?}");
        assert!(has(&other, "Diagnostics have not run yet"), "{other:?}");
    }

    /// The Scanner page shows a scan only under the source it read.
    #[test]
    fn the_scanner_shows_a_scan_only_under_its_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            "THIS-PC",
            DeviceStore::new(dir.path()),
            Arc::new(read_computer()),
        );
        ws.add_device(NewDevice {
            name: "REMOTE-PC".to_owned(),
            address: "192.168.1.30".to_owned(),
            connection: "LAN".to_owned(),
            role: DeviceRole::Source,
        })
        .expect("added");
        ws.start_scan("local");
        let deadline = Instant::now() + Duration::from_secs(10);
        while ws.state().scan.status != RunStatus::Done {
            assert!(Instant::now() < deadline, "the scan never ended");
            std::thread::yield_now();
            ws.advance(1);
        }
        let remote = ws.state().devices[1].id.clone();
        let mut draw = |source: &str| {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.pages.migration.use_as_source(ws.state(), source);
            shell.go(Route::new(Page::Migration, "scan"));
            let mut shapes = vec![];
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            texts(&shapes)
                .into_iter()
                .map(|(t, _)| t)
                .collect::<Vec<_>>()
        };
        let has = |drawn: &[String], text: &str| drawn.iter().any(|t| t == text);
        let own = draw("local");
        assert!(has(&own, "Installed applications"), "{own:?}");
        assert!(has(&own, "SNAP-1"), "{own:?}");
        let other = draw(&remote);
        assert!(!has(&other, "Installed applications"), "{other:?}");
        assert!(has(&other, "No snapshot yet"), "{other:?}");
    }

    /// A new installation has nothing in it: every screen must still draw, and one that
    /// shows a job must say there is none rather than stay blank.
    #[test]
    fn every_screen_draws_an_empty_workspace() {
        for (_, _, route) in crate::ui::navigation::SCREENS {
            let ctx = ctx();
            let mut shell = Shell::default();
            shell.go(route);
            let mut ws = SimulatedWorkspace::emptied();
            let mut shapes = vec![];
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                output.textures_delta.clear();
                shapes = output.shapes.into_iter().map(|c| c.shape).collect();
            }
            let drawn: Vec<String> = texts(&shapes).into_iter().map(|(t, _)| t).collect();
            let expected = match (route.page, route.sub) {
                (Page::Reports, _) => Some("No report yet"),
                (Page::Migration, "results") => Some("No results yet"),
                _ => None,
            };
            if let Some(title) = expected {
                assert!(
                    drawn.iter().any(|t| t == title),
                    "{:?}/{}: {title}",
                    route.page,
                    route.sub
                );
            }
        }
    }

    /// Dark changes colors only: every screen lays out its boxes and texts as in
    /// Light, so what was measured against the mockups holds in both. Card shadows,
    /// which only Light paints, aside.
    #[test]
    fn every_screen_is_laid_out_in_dark_as_in_light() {
        use eframe::egui::{Color32, ThemePreference};
        // One context a theme: loading the fonts is most of the time.
        let [light_ctx, dark_ctx] = [ThemePreference::Light, ThemePreference::Dark].map(|theme| {
            let ctx = Context::default();
            crate::ui::theme::install(&ctx, theme);
            ctx
        });
        for (_, _, route) in crate::ui::navigation::SCREENS {
            for width in [1440.0, 960.0] {
                let layout = |ctx: &Context| {
                    let mut shell = Shell::default();
                    shell.go(route);
                    let mut ws = SimulatedWorkspace::new(1);
                    let mut shapes = vec![];
                    for _ in 0..3 {
                        let input = RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 4000.0))),
                            ..Default::default()
                        };
                        let mut output = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                        output.textures_delta.clear();
                        shapes = output.shapes.into_iter().map(|c| c.shape).collect();
                    }
                    let (boxes, fills): (Vec<Rect>, Vec<Color32>) =
                        crate::ui::pages::test_support::rects(&shapes)
                            .into_iter()
                            .filter(|r| r.blur_width == 0.0)
                            .map(|r| (r.rect, r.fill))
                            .unzip();
                    (boxes, texts(&shapes), fills)
                };
                let (light, dark) = (layout(&light_ctx), layout(&dark_ctx));
                let screen = format!("{:?}/{} at {width}", route.page, route.sub);
                assert!(!light.1.is_empty(), "{screen} drew nothing");
                let differ = |i: usize| light.0.get(i) != dark.0.get(i);
                if let Some(i) = (0..light.0.len().max(dark.0.len())).find(|&i| differ(i)) {
                    panic!(
                        "{screen}, box {i}: Light {:?}, Dark {:?}",
                        light.0.get(i),
                        dark.0.get(i)
                    );
                }
                assert_eq!(light.1, dark.1, "{screen}");
                assert_ne!(light.2, dark.2, "{screen}: both drawn in one theme");
            }
        }
    }

    /// The state the screen's mockup board is drawn in: the wizard's picks made and
    /// the runs finished. The boards' jobs have not moved (MX-2041 at 43%), and
    /// Verify, Results and Reports follow the finished MX-2039.
    fn as_the_mockups(shell: &mut Shell, ws: &mut SimulatedWorkspace, route: Route) {
        use crate::application::services::workspace::Method::{
            Copy, Dump, Export, Reinstall, Skip,
        };
        let picks = [
            ("vscode", Reinstall),
            ("git", Reinstall),
            ("docker", Reinstall),
            ("pg", Dump),
            ("docs", Copy),
            ("node", Reinstall),
            ("ssh", Skip),
            ("rust", Reinstall),
            ("chrome", Export),
        ];
        for (id, method) in picks {
            ws.set_selected(&[id.to_owned()], true);
            ws.set_method(id, Some(method));
        }
        let choice = &mut shell.pages.migration.choice;
        choice.source = Some("d1".into());
        choice.destination = Some("d3".into());
        ws.start_discovery();
        ws.start_diagnostics("d1");
        ws.start_scan("d1");
        ws.start_validation(Some("d3"), Default::default());
        ws.validate_checkpoint("MX-2038");
        let followed = matches!(
            (route.page, route.sub),
            (Page::Migration, "verify" | "results") | (Page::Reports, _)
        );
        if followed {
            ws.focus_job("MX-2039");
            ws.verify_job("MX-2039");
        }
        shell.pages.migration.transfer.method =
            Some(crate::ui::pages::migration::TransferMethod::Lan);
        // Where the boards show the running job, no time passes.
        let jobs_at_rest = matches!(
            (route.page, route.sub),
            (Page::Jobs | Page::Dashboard, _) | (Page::Migration, "progress")
        );
        if jobs_at_rest {
            return;
        }
        ws.advance(60);
        // Diagnostics waits for administrator rights part way.
        ws.grant_elevation();
        ws.advance(60);
        if followed {
            let verified = ws.state().verification.of("MX-2039").0;
            assert_eq!(verified, RunStatus::Done, "{route:?}");
        }
    }

    /// A control a screen reader meets says what it is: the mockup's text or
    /// `aria-label`. Every screen's opening tab, before and after the runs, and the
    /// item drawer. Not covered: other tabs, dialogs and the other drawers.
    #[test]
    fn every_control_has_a_name() {
        use eframe::egui::accesskit::{Action, Role};
        let ctx = Context::default();
        theme::install(&ctx, eframe::egui::ThemePreference::Light);
        ctx.enable_accesskit();
        let mut unnamed = vec![];
        for (_, _, route) in crate::ui::navigation::SCREENS {
            for (finished, drawer) in [(false, false), (true, false), (true, true)] {
                if drawer && route.sub != "items" {
                    continue;
                }
                let mut shell = Shell::default();
                shell.go(route);
                let mut ws = SimulatedWorkspace::new(1);
                if finished {
                    as_the_mockups(&mut shell, &mut ws, route);
                    // The screens whose boards show a job under way, once it ends too.
                    ws.advance(120);
                }
                if drawer {
                    shell.pages.migration.items.open = Some("vscode".into());
                }
                let mut update = None;
                for _ in 0..3 {
                    let input = RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 4000.0))),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(input, |ui| shell.show(ui, &mut ws));
                    out.textures_delta.clear();
                    update = out.platform_output.accesskit_update;
                }
                for (_, n) in update.expect("accesskit").nodes {
                    if n.supports_action(Action::Click)
                        && n.role() != Role::ScrollBar
                        && n.label().is_none_or(str::is_empty)
                    {
                        let state = (finished, drawer, n.role(), n.bounds());
                        unnamed.push(format!("{:?}/{} {state:?}", route.page, route.sub));
                    }
                }
            }
        }
        assert!(unnamed.is_empty(), "{unnamed:#?}");
    }

    #[test]
    #[ignore = "a fidelity tool: set MIGRATEX_COLOR_DUMP"]
    fn dump_colors() {
        use std::fmt::Write as _;
        fn hex(c: eframe::egui::Color32) -> String {
            let [r, g, b, a] = c.to_srgba_unmultiplied();
            format!("{r},{g},{b},{a}")
        }
        fn walk(shape: &Shape, out: &mut String) {
            match shape {
                Shape::Text(t) => {
                    let color = crate::ui::pages::test_support::painted(t);
                    let r = Rect::from_min_size(t.pos, t.galley.size());
                    let text = crate::ui::pages::test_support::unwrapped(t.galley.text());
                    let _ = writeln!(
                        out,
                        "T {:.2} {:.2} {:.2} {:.2} {} {text}",
                        r.min.x,
                        r.min.y,
                        r.width(),
                        r.height(),
                        hex(color)
                    );
                }
                Shape::Rect(r) => {
                    let _ = writeln!(
                        out,
                        "R {:.2} {:.2} {:.2} {:.2} {} {} {}",
                        r.rect.min.x,
                        r.rect.min.y,
                        r.rect.width(),
                        r.rect.height(),
                        hex(r.fill),
                        r.stroke.width,
                        hex(r.stroke.color)
                    );
                }
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let Ok(path) = std::env::var("MIGRATEX_COLOR_DUMP") else {
            return;
        };
        let mockup_state = std::env::var_os("MIGRATEX_COLOR_STATE").is_some();
        // A 1152px page (or `MIGRATEX_PAGE_WIDTH`), as probed, in a window wider by the
        // sidebar and margins, and tall enough to paint all of it.
        let page = std::env::var("MIGRATEX_PAGE_WIDTH")
            .map_or(1152.0, |w| w.parse::<f32>().expect("a width"));
        let size = vec2(page + 288.0, 4000.0);
        let mut out = String::new();
        for (name, preference) in [
            ("light", ThemePreference::Light),
            ("dark", ThemePreference::Dark),
        ] {
            for (_, _, route) in crate::ui::navigation::SCREENS {
                let ctx = Context::default();
                theme::install(&ctx, preference);
                let mut shell = Shell::default();
                shell.go(route);
                let _ = writeln!(out, "== {:?}/{} {name}", route.page, route.sub);
                let shapes = if mockup_state {
                    let mut ws = SimulatedWorkspace::new(1);
                    as_the_mockups(&mut shell, &mut ws, route);
                    let mut draw = || {
                        let input = RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            ..Default::default()
                        };
                        ctx.run_ui(input, |ui| shell.show(ui, &mut ws))
                    };
                    let mut first = draw();
                    first.textures_delta.clear();
                    let mut second = draw();
                    second.textures_delta.clear();
                    second.shapes.into_iter().map(|c| c.shape).collect()
                } else {
                    settle_in(&ctx, &mut shell, size)
                };
                for shape in shapes {
                    walk(&shape, &mut out);
                }
            }
        }
        std::fs::write(path, out).expect("the dump is written");
    }
}
