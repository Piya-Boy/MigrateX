//! What the UI shell shows about the workspace: jobs, devices, packages, activity, plugin
//! updates, notifications, and local system metrics (ADR 0001: the UI reads view DTOs
//! through an application-layer trait; fixtures back it until the engine does).
//!
//! The DTOs carry only what the screens built so far render. Later pages extend them.

/// A migration job's status as the Job Center shows it (the mockup's `stMap`).
///
/// The domain `JobState` has no Queued or Interrupted state yet; the mapping is made
/// when real jobs replace the fixture (ADR 0001, step 16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Paused,
    Queued,
    Completed,
    CompletedWithWarnings,
    Failed,
    Interrupted,
    Cancelled,
}

impl JobStatus {
    pub fn label(self) -> &'static str {
        match self {
            JobStatus::Running => "Running",
            JobStatus::Paused => "Paused",
            JobStatus::Queued => "Queued",
            JobStatus::Completed => "Completed",
            JobStatus::CompletedWithWarnings => "Completed with warnings",
            JobStatus::Failed => "Failed",
            JobStatus::Interrupted => "Interrupted",
            JobStatus::Cancelled => "Cancelled",
        }
    }

    /// Running or paused: the job holds a slot (`jobsC.running`).
    pub fn is_active(self) -> bool {
        matches!(self, JobStatus::Running | JobStatus::Paused)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobSummary {
    pub id: String,
    pub title: String,
    /// Device ids it moves between (`src`, `dst`).
    pub source: String,
    pub destination: String,
    /// When it started, or was queued, as the mockup words it (`started`).
    pub started: String,
    pub status: JobStatus,
    /// Progress, 0 to 100.
    pub pct: f32,
    /// The last checkpoint, in percent (a multiple of 5).
    pub checkpoint: u32,
    /// The items it migrates, by catalog id, with their methods (`ids`, `methods`).
    pub items: Vec<(String, Method)>,
    /// How the package travels (`transfer`).
    pub transfer: String,
    /// Seconds it has run (`elapsed`).
    pub elapsed: u64,
    /// Why it stopped, when it was interrupted or failed (`reason`).
    pub reason: Option<String>,
}

/// Where an item of a job stands (`jobItems` `state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemState {
    Pending,
    Running,
    Paused,
    Interrupted,
    Failed,
    /// Part done when the job was cancelled.
    Stopped,
    Done,
}

/// One item of a job, as Migration Progress shows it (`jobItems`).
#[derive(Clone, Debug, PartialEq)]
pub struct JobItem {
    pub id: String,
    pub name: String,
    pub method: Method,
    pub size_mb: Option<u64>,
    /// Its share of the job done, 0 to 100, unrounded.
    pub pct: f32,
    pub state: ItemState,
}

/// The checks of a checkpoint validation (`total.rec`).
pub const CHECKPOINT_CHECKS: usize = 5;

/// A run on one job: Recovery's checkpoint validation (`sims.rec`) and the destination
/// verification (`sims.verify`). The mockup keeps one run for whichever job is followed;
/// here it belongs to the job it was started on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobRun {
    pub job: String,
    pub status: RunStatus,
    /// Checks finished so far; while running, the index of the current one.
    pub completed: usize,
}

impl JobRun {
    /// The run as a page shows it for `job`: one started on another job does not count.
    pub fn of(&self, job: &str) -> (RunStatus, usize) {
        if self.job == job {
            (self.status, self.completed)
        } else {
            (RunStatus::Idle, 0)
        }
    }
}

/// Verification needs a finished job: completed, with warnings, or failed.
pub fn is_finished(job: &JobSummary) -> bool {
    matches!(
        job.status,
        JobStatus::Completed | JobStatus::CompletedWithWarnings | JobStatus::Failed
    )
}

/// How an item's restore ends in the simulation (`outcome`): Skip changes nothing, a
/// guided install waits for the user, and some catalog items end with a warning or
/// fail on one method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemOutcome {
    Ok,
    Warn,
    Fail,
    Skip,
}

/// Items that end with a warning whatever the method (`out: 'warn'`, `warnMsg`).
const WARN_ITEMS: [(&str, &str); 4] = [
    (
        "python",
        "2 virtualenvs have no requirements.txt and were not recreated.",
    ),
    (
        "docker",
        "WSL kernel update is pending on the destination. Restart required.",
    ),
    (
        "pg",
        "PostGIS extension missing on destination. 1 database restored without spatial indexes.",
    ),
    ("chrome", "9 extensions need you to sign in again."),
];
/// Items that fail on one method (`out: 'fail'`, `failOn`, `failMsg`).
const FAIL_ITEMS: [(&str, Method, &str); 1] = [(
    "node",
    Method::Reinstall,
    "winget source unreachable and the installer is not in the local package cache.",
)];

/// How `id` ends when restored with `method`, and what the result says (`outcome`).
pub fn item_outcome(id: &str, method: Method) -> (ItemOutcome, &'static str) {
    if method == Method::Skip {
        return (
            ItemOutcome::Skip,
            "Skipped by your choice. Nothing was changed on the destination.",
        );
    }
    if method == Method::Guided {
        return (
            ItemOutcome::Warn,
            "Manual step pending. Follow the guided checklist to finish installation.",
        );
    }
    if let Some((_, _, msg)) = FAIL_ITEMS.iter().find(|(i, m, _)| *i == id && *m == method) {
        return (ItemOutcome::Fail, msg);
    }
    match WARN_ITEMS.iter().find(|(i, _)| *i == id) {
        Some((_, msg)) => (ItemOutcome::Warn, msg),
        None => (ItemOutcome::Ok, "Applied and checked."),
    }
}

/// One item of a job as Verification and Results show it (`jobResults`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobResult {
    pub id: String,
    pub name: String,
    pub category: String,
    pub size_mb: Option<u64>,
    pub method: Method,
    pub outcome: ItemOutcome,
    pub message: &'static str,
}

/// What a failed item says once its retry succeeded (`outcome`, `retried`).
const RETRIED_NOTE: &str = "Succeeded on retry using the local package cache.";

/// Every item of `job`, skipped ones too, with how its restore ended. A failed item
/// whose retry succeeded (`WorkspaceState::retried`) reads Succeeded.
pub fn job_results(state: &WorkspaceState, job: &JobSummary) -> Vec<JobResult> {
    job.items
        .iter()
        .filter_map(|(id, method)| {
            let item = state.items.iter().find(|i| &i.id == id)?;
            let (outcome, message) = match item_outcome(id, *method) {
                (ItemOutcome::Fail, _) if state.is_retried(&job.id, id) => {
                    (ItemOutcome::Ok, RETRIED_NOTE)
                }
                other => other,
            };
            Some(JobResult {
                id: id.clone(),
                name: item.name.clone(),
                category: item.category.clone(),
                size_mb: item.size_mb,
                method: *method,
                outcome,
                message,
            })
        })
        .collect()
}

/// How many results ended each way (`counts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultCounts {
    pub ok: usize,
    pub warn: usize,
    pub fail: usize,
    pub skip: usize,
}

impl ResultCounts {
    pub fn of(results: &[JobResult]) -> Self {
        let count = |o| results.iter().filter(|r| r.outcome == o).count();
        Self {
            ok: count(ItemOutcome::Ok),
            warn: count(ItemOutcome::Warn),
            fail: count(ItemOutcome::Fail),
            skip: count(ItemOutcome::Skip),
        }
    }
}

/// Recovery lists a job that stopped short, interrupted or failed, once it wrote a
/// checkpoint to resume from (`rec`).
pub fn is_recoverable(job: &JobSummary) -> bool {
    matches!(job.status, JobStatus::Interrupted | JobStatus::Failed) && job.checkpoint > 0
}

/// The job Recovery shows: the one followed if it is recoverable, else the first.
pub fn recovery_job(state: &WorkspaceState) -> Option<&JobSummary> {
    let mut jobs = state.jobs.iter().filter(|j| is_recoverable(j));
    let first = jobs.clone().next();
    jobs.find(|j| j.id == state.focus_job).or(first)
}

/// The items of `job` it restores, with their progress (`jobItems`). Each item takes a
/// share of the job by its weight, `20 + sqrt(size)` (`weight`). An item set to Skip
/// is not restored: it takes no share and is not listed (Q-014).
pub fn job_items(state: &WorkspaceState, job: &JobSummary) -> Vec<JobItem> {
    let items: Vec<(&CatalogItem, Method)> = job
        .items
        .iter()
        .filter(|(_, m)| *m != Method::Skip)
        .filter_map(|(id, m)| state.items.iter().find(|i| &i.id == id).map(|i| (i, *m)))
        .collect();
    let weight = |i: &CatalogItem| 20.0 + (i.size_mb.unwrap_or(0) as f64).sqrt();
    let total: f64 = items.iter().map(|(i, _)| weight(i)).sum();
    let mut acc = 0.0;
    items
        .into_iter()
        .map(|(i, method)| {
            let w = weight(i);
            let pct = ((f64::from(job.pct) / 100.0 * total - acc) / w * 100.0).clamp(0.0, 100.0);
            acc += w;
            let state = if job.pct >= 100.0 || pct >= 100.0 {
                ItemState::Done
            } else if pct > 0.0 {
                match job.status {
                    JobStatus::Running => ItemState::Running,
                    JobStatus::Paused => ItemState::Paused,
                    JobStatus::Interrupted => ItemState::Interrupted,
                    JobStatus::Failed => ItemState::Failed,
                    _ => ItemState::Stopped,
                }
            } else {
                ItemState::Pending
            };
            JobItem {
                id: i.id.clone(),
                name: i.name.clone(),
                method,
                size_mb: i.size_mb,
                pct: pct as f32,
                state,
            }
        })
        .collect()
}

/// Job totals for the Migration Overview (`jobsC`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobCounts {
    pub total: usize,
    /// Running or paused.
    pub running: usize,
    /// Completed, with or without warnings.
    pub done: usize,
    pub warnings: usize,
    pub failed: usize,
    pub interrupted: usize,
    pub queued: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Desktop,
    Laptop,
    Server,
    Drive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceRole {
    Source,
    Destination,
    Storage,
}

impl DeviceRole {
    pub fn label(self) -> &'static str {
        match self {
            DeviceRole::Source => "Source",
            DeviceRole::Destination => "Destination",
            DeviceRole::Storage => "Storage",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSummary {
    /// Stable within the workspace; the wizard keeps its picks by it.
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub role: DeviceRole,
    /// An IP address, or the bus for a local drive (`USB 3.2`).
    pub address: String,
    /// How it is reached, as the Devices page names it (`LAN`, `Network Drive`).
    pub connection: String,
    pub online: bool,
    /// Operating system and edition, as last reported (`Windows 11 Pro 23H2`).
    pub os: String,
    /// The operating system's build (`19045.4780`), or `—`.
    pub build: String,
    /// The MigrateX Agent's state on it (`Running · v0.9.2`, `On demand`).
    pub agent: String,
    /// The last snapshot of its software (`SNAP-0412 · today 13:48`), or `—`.
    pub snapshot: String,
    /// Free space on its first disk, in GB.
    /// `None` when it has not been read.
    pub free_gb: Option<u64>,
    /// When it was last reachable: `Now`, `Just now`, `Yesterday 18:40`.
    pub seen: String,
    /// Paired with this computer. Only a trusted device can take part in a migration
    /// (`SECURITY.md` §5.2): a device added by hand is not until it is paired.
    pub trusted: bool,
}

/// A device the user enters by hand in Add device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewDevice {
    pub name: String,
    /// An IPv4 address as typed.
    pub address: String,
    /// `LAN`, `Wi-Fi`, `Direct` or `Network Drive`.
    pub connection: String,
    /// Source or Destination: a storage location is added with packages.
    pub role: DeviceRole,
}

/// One volume of a device's Details (`disks`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// The drive letter or share path (`C:`, `\\NAS-DS920\migratex`).
    pub label: String,
    /// The medium as the device reports it (`SSD`, `NVMe`, `RAID 5`, `USB SSD`); the
    /// disk-kind research is deferred (roadmap item 5).
    pub kind: String,
    /// Capacity in GB.
    pub size_gb: u64,
    /// Used in GB.
    pub used_gb: u64,
}

impl Volume {
    /// How full it is. A volume under 1 GB reads as size 0, and as empty here.
    pub fn used_pct(&self) -> f32 {
        self.used_gb as f32 / self.size_gb.max(1) as f32 * 100.0
    }

    /// Free space in GB.
    pub fn free_gb(&self) -> u64 {
        self.size_gb.saturating_sub(self.used_gb)
    }
}

/// What Details shows about a device beyond its summary row (`selDevice`). A device
/// with no entry has none: nothing is guessed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceDetails {
    pub id: String,
    /// Processor, memory and graphics as last reported (`—` when not detected).
    pub cpu: String,
    pub ram: String,
    pub gpu: String,
    /// Its volumes, primary first.
    pub volumes: Vec<Volume>,
    /// Applications the last snapshot found; 0 for storage and unscanned devices,
    /// `None` when that has not been read.
    pub apps: Option<u32>,
    /// The catalog ids of those applications, for the Software tab.
    pub software: Vec<String>,
    /// An update waiting for a restart (`Yes (KB5034441)`), `No` when none.
    pub pending_restart: String,
}

/// The details of device `id`, or `None` when it has none (`selDevice`).
pub fn device_details<'a>(ws: &'a WorkspaceState, id: &str) -> Option<&'a DeviceDetails> {
    ws.details.iter().find(|d| d.id == id)
}

/// How many one-second steps a discovery scan runs (`sims.disc` reaches 6).
pub const DISCOVERY_STEPS: usize = 6;

/// A host discovery found (`found`). It is not paired: it cannot take part in a
/// migration until a pairing succeeds (`SECURITY.md` §5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundDevice {
    pub id: String,
    pub name: String,
    /// Operating system as it announced itself, `Unknown` when it did not say.
    pub os: String,
    pub connection: String,
    pub address: String,
    /// The MigrateX Agent it runs (`Not installed`, or `—` when unknown).
    pub agent: String,
    /// Whether it answered the MigrateX handshake: only such a host can be paired.
    /// `None` when that has not been tried, so all there is, is its announcement.
    pub compatible: Option<bool>,
}

/// The hosts the cards show while a discovery runs: all of them once it is done, half
/// of what it has found so far while running, none before it starts (`shown`).
pub fn shown_found(ws: &WorkspaceState) -> Vec<&FoundDevice> {
    match ws.discovery.status {
        RunStatus::Done => ws.found.iter().collect(),
        RunStatus::Running => ws.found.iter().take(ws.discovery.completed / 2).collect(),
        // Idle, or a run that cannot start: nothing to show.
        _ => Vec::new(),
    }
}

/// Why Add device refused an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewDeviceError {
    BlankName,
    InvalidAddress,
    /// Another device already has this address.
    DuplicateAddress,
    /// Storage cannot be added by hand.
    UnsupportedRole,
    /// The entry was valid but could not be stored; the reason, for the user.
    NotSaved(String),
}

/// A package's last integrity check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validation {
    Valid,
    Unverified,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageSummary {
    pub id: String,
    pub name: String,
    /// The PC the package was made from (`src`); "Imported" for one read from a drive.
    pub source: String,
    pub size_mb: u64,
    /// `29 Nov 2026 22:14`.
    pub created: String,
    /// How many catalog items the package carries.
    pub items: u32,
    pub validation: Validation,
    /// Which destinations the package fits (`compat`).
    pub compatibility: String,
    /// Where the package file lives (`where`).
    pub location: String,
    /// What the last integrity check says (`sha`): the hash for a checked package, the
    /// mismatch for a failed one, or `-` before the first check.
    pub hash: String,
}

/// A package file a connected drive offers to import (`FOUND` on the Import tab).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportablePackage {
    pub id: String,
    pub name: String,
    pub location: String,
    pub size_mb: u64,
    /// True once this session imported it: the drive still holds the file, but Import
    /// is done.
    pub imported: bool,
}

/// A destination backup the Storage tab lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupSummary {
    pub name: String,
    /// The device, size and expiry as one caption (`b.text`).
    pub text: String,
    /// `Kept`, `Expiring soon` or `Orphaned`.
    pub label: &'static str,
}

/// Space on the package store, in MB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Storage {
    pub capacity_mb: u64,
    pub packages_mb: u64,
    pub backups_mb: u64,
    pub other_mb: u64,
    pub free_mb: u64,
}

impl Storage {
    /// `mb` as a percentage of the capacity, for the bar. 0 while the capacity has not
    /// been read: there is nothing to take a share of.
    pub fn percent(&self, mb: u64) -> f32 {
        if self.capacity_mb == 0 {
            0.0
        } else {
            mb as f32 / self.capacity_mb as f32 * 100.0
        }
    }

    /// The capacity or the free space as shown: a dash while the store's capacity has
    /// not been read, not zero.
    pub fn room(&self, mb: u64) -> String {
        if self.capacity_mb == 0 {
            "\u{2014}".to_owned()
        } else {
            format_size(mb)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Ok,
    Warn,
    Err,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityEvent {
    /// `14:31`, or `Yesterday`.
    pub time: String,
    pub text: String,
    pub kind: EventKind,
    /// The job or area it belongs to (`MX-2038`, `Queue`).
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginUpdate {
    pub name: String,
    pub version: String,
}

/// The runtime a plugin runs in (`plugins[].rt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginRuntime {
    NativeRust,
    WebAssembly,
    ExternalProcess,
}

impl PluginRuntime {
    pub fn label(self) -> &'static str {
        match self {
            Self::NativeRust => "Native Rust",
            Self::WebAssembly => "WebAssembly",
            Self::ExternalProcess => "External process",
        }
    }
}

/// Whether a plugin's source and identity were verified (`SECURITY.md` §9.4): only
/// the official marketplace with a valid signature is Verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginTrust {
    Verified,
    Unverified,
}

impl PluginTrust {
    pub fn label(self) -> &'static str {
        match self {
            Self::Verified => "Verified",
            Self::Unverified => "Unverified",
        }
    }
}

/// One permission a plugin declares, with the user's grant (`plugins[].perms`).
/// Nothing is granted silently: an install starts everything off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginPermission {
    /// `a`, `b`, … The stable id the permission toggle sends (`plugAct(id, 'perm',
    /// x.id)`).
    pub id: String,
    /// What exactly is requested, as the review dialog and the drawer show it.
    pub label: String,
    /// `Risk: …` under the label, and its badge.
    pub risk: PermissionRisk,
    pub granted: bool,
}

/// The risk badge a permission carries (the mockup's `RISK`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionRisk {
    Low,
    Medium,
    High,
}

impl PermissionRisk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "med",
            Self::High => "high",
        }
    }
}

/// One plugin of the Plugin Manager (`plugins` in `Plugins.dc.html`): installed ones
/// can be enabled, configured and uninstalled; available ones wait for Review and
/// install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSummary {
    /// `pl1`, `pl2`, …
    pub id: String,
    pub name: String,
    pub description: String,
    /// `MigrateX Core`, `Community · harbor-labs`.
    pub publisher: String,
    pub version: String,
    /// The version an update would bring, empty when none (`upd`).
    pub update: String,
    pub runtime: PluginRuntime,
    pub trust: PluginTrust,
    /// `Stable`, `Beta`.
    pub channel: String,
    pub installed: bool,
    pub enabled: bool,
    pub pinned: bool,
    pub permissions: Vec<PluginPermission>,
    /// The CPU limit, 5 to 100 in steps of 5 (`cpu`).
    pub cpu_limit: u32,
    /// The memory limit, 64 to 2048 MB in steps of 64 (`ram`).
    pub memory_limit_mb: u32,
    /// Every version installed, the current one included, newest first (`hist`).
    pub history: Vec<String>,
    /// The tools the plugin needs, as the drawer's Dependencies row shows them.
    pub dependencies: String,
}

/// What `plugAct` asks the workspace to do with a plugin. Every action goes through
/// the user's review — installs and updates through the dialog the page raises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginAction {
    /// Enable or disable an installed plugin (`plugAct(id, 'toggle')`).
    Toggle,
    /// Grant or withdraw one permission of an installed plugin
    /// (`plugAct(id, 'perm', x.id)`).
    Permission(String),
    /// Set the CPU limit (`plugAct(id, 'cpu', v)`), clamped to the slider's bounds.
    Cpu(u32),
    /// Set the memory limit (`plugAct(id, 'ram', v)`).
    Memory(u32),
    /// Install after the user approved the permissions in the dialog
    /// (`plugAct(id, 'install')`).
    Install,
    /// Update after the user approved (`plugAct(id, 'update')`).
    Update,
    /// Roll back to a version in the history and pin it (`plugAct(id, 'rollback', v)`).
    RollBack(String),
    /// Pin or unpin the current version (`plugAct(id, 'pin')`).
    Pin,
    /// Uninstall: permissions revoked, isolated storage gone (`plugAct(id,
    /// 'uninstall')`).
    Uninstall,
}

/// The priority a notification carries (`notifs[].prio`): it picks its badge and tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    High,
    Medium,
    Low,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }
}

/// The one choice of every dropdown on Settings (`settings.*` strings). Each variant's
/// options list its labels in the mockup's order; [`Settings::set`] stores the label so
/// the page shows what the mockup's `settings` fixture keeps. A label the variant does
/// not list is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `settings.lang`: interface labels.
    Language,
    /// `settings.startup`: what opens at start.
    Startup,
    /// `settings.refresh`: how often live data redraws.
    Refresh,
    /// `settings.parallel`: the Job Center's parallel slots.
    Parallel,
    /// `settings.resourceCap`: CPU and disk during transfers.
    ResourceCap,
    /// `settings.quota`: the package store's quota.
    Quota,
    /// `settings.backupKeep`: how long destination backups stay.
    BackupKeep,
    /// `settings.logLevel`.
    LogLevel,
    /// `settings.agentMode`: when the destination agent may run.
    AgentMode,
    /// `settings.pluginAuto`.
    PluginUpdates,
    /// `settings.pluginCpu`.
    PluginCpu,
}

/// The switches the Settings page flips directly (`setting(k, !v)`), one variant each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingFlag {
    /// `settings.autosave`.
    Autosave,
    /// `settings.toasts`.
    Toasts,
    /// `settings.sound`.
    Sound,
    /// `settings.dedupe`.
    Dedupe,
    /// `settings.lan`.
    Lan,
    /// `settings.wifi`.
    Wifi,
    /// `settings.direct`.
    Direct,
    /// `settings.nas`.
    Nas,
    /// `settings.cloud`.
    Cloud,
    /// `settings.exportSecrets`.
    ExportSecrets,
    /// `settings.requirePass`.
    RequirePass,
    /// `settings.trustedOnly`.
    TrustedOnly,
    /// `settings.allowUnverified`.
    AllowUnverified,
    /// `settings.backupAuto`.
    BackupAuto,
    /// `settings.shareDiag`.
    ShareDiagnostics,
    /// `settings.pluginUnverified`.
    PluginUnverified,
}

impl Setting {
    /// The mockup's options, in order.
    pub fn options(&self) -> &'static [&'static str] {
        match self {
            Self::Language => &["English", "ไทย (Thai)"],
            Self::Startup => &["Dashboard", "New Migration", "Job Center"],
            Self::Refresh => &["1 s", "2 s", "5 s"],
            Self::Parallel => &["1 (one at a time)", "2", "3"],
            Self::ResourceCap => &["25%", "50%", "75%", "100%"],
            Self::Quota => &["250 GB", "500 GB", "1 TB", "No limit"],
            Self::BackupKeep => &["7 days", "30 days", "90 days", "Until I delete them"],
            Self::LogLevel => &["Error", "Warning", "Info", "Debug"],
            Self::AgentMode => &["On demand", "Installed service", "Manual only"],
            Self::PluginUpdates => &["Ask me", "Notify only", "Never check"],
            Self::PluginCpu => &["10%", "25%", "50%"],
        }
    }

    /// The stored label's index in [`Setting::options`], for a closed select.
    pub fn index(&self, stored: &str) -> usize {
        self.options()
            .iter()
            .position(|o| *o == stored)
            .unwrap_or(0)
    }
}

/// The mockup's `settings` fixture: every Settings control's stored value. Selects
/// keep the mockup's label, so the page renders the fixture word for word; the
/// variants they name sit beside each field in [`Settings::set`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub language: String,
    pub startup: String,
    /// The density select's label; its one option is disabled in the mockup, so the
    /// value never changes.
    pub density: String,
    pub autosave: bool,
    pub refresh: String,
    pub toasts: bool,
    pub sound: bool,
    pub dedupe: bool,
    pub lan: bool,
    pub wifi: bool,
    pub direct: bool,
    pub nas: bool,
    pub cloud: bool,
    pub agent_mode: String,
    pub export_secrets: bool,
    pub require_passphrase: bool,
    pub trusted_only: bool,
    pub allow_unverified: bool,
    pub store_path: String,
    pub quota: String,
    pub backup_keep: String,
    pub backup_auto: bool,
    pub resource_cap: String,
    pub log_level: String,
    pub share_diagnostics: bool,
    pub parallel: String,
    pub plugin_updates: String,
    pub plugin_cpu: String,
    pub plugin_unverified: bool,
}

impl Default for Settings {
    /// The mockup's `settings` fixture, verbatim.
    fn default() -> Self {
        Self {
            language: "English".to_owned(),
            startup: "Dashboard".to_owned(),
            density: "Comfortable".to_owned(),
            autosave: true,
            refresh: "2 s".to_owned(),
            toasts: true,
            sound: false,
            dedupe: true,
            lan: true,
            wifi: true,
            direct: true,
            nas: true,
            cloud: false,
            agent_mode: "On demand".to_owned(),
            export_secrets: false,
            require_passphrase: true,
            trusted_only: true,
            allow_unverified: false,
            store_path: "E:\\MigrateX".to_owned(),
            quota: "1 TB".to_owned(),
            backup_keep: "30 days".to_owned(),
            backup_auto: true,
            resource_cap: "50%".to_owned(),
            log_level: "Info".to_owned(),
            share_diagnostics: false,
            parallel: "2".to_owned(),
            plugin_updates: "Ask me".to_owned(),
            plugin_cpu: "25%".to_owned(),
            plugin_unverified: false,
        }
    }
}

impl Settings {
    /// Stores `label` under the field `setting` names (`setting(k, v)`). A label the
    /// field does not list is refused: `false` and nothing changes.
    pub fn set(&mut self, setting: Setting, label: &str) -> bool {
        if !setting.options().contains(&label) {
            return false;
        }
        let field = match &setting {
            Setting::Language => &mut self.language,
            Setting::Startup => &mut self.startup,
            Setting::Refresh => &mut self.refresh,
            Setting::Parallel => &mut self.parallel,
            Setting::ResourceCap => &mut self.resource_cap,
            Setting::Quota => &mut self.quota,
            Setting::BackupKeep => &mut self.backup_keep,
            Setting::LogLevel => &mut self.log_level,
            Setting::AgentMode => &mut self.agent_mode,
            Setting::PluginUpdates => &mut self.plugin_updates,
            Setting::PluginCpu => &mut self.plugin_cpu,
        };
        *field = label.to_owned();
        true
    }

    /// Stores `on` under the field `flag` names (`setting(k, !v)`).
    pub fn set_flag(&mut self, flag: SettingFlag, on: bool) {
        let field = match flag {
            SettingFlag::Autosave => &mut self.autosave,
            SettingFlag::Toasts => &mut self.toasts,
            SettingFlag::Sound => &mut self.sound,
            SettingFlag::Dedupe => &mut self.dedupe,
            SettingFlag::Lan => &mut self.lan,
            SettingFlag::Wifi => &mut self.wifi,
            SettingFlag::Direct => &mut self.direct,
            SettingFlag::Nas => &mut self.nas,
            SettingFlag::Cloud => &mut self.cloud,
            SettingFlag::ExportSecrets => &mut self.export_secrets,
            SettingFlag::RequirePass => &mut self.require_passphrase,
            SettingFlag::TrustedOnly => &mut self.trusted_only,
            SettingFlag::AllowUnverified => &mut self.allow_unverified,
            SettingFlag::BackupAuto => &mut self.backup_auto,
            SettingFlag::ShareDiagnostics => &mut self.share_diagnostics,
            SettingFlag::PluginUnverified => &mut self.plugin_unverified,
        };
        *field = on;
    }

    /// The Job Center's parallel slots `parallel` names (`1 (one at a time)` is 1).
    /// A label outside one to three gives two, the default the mockup starts with.
    pub fn parallel_slots(label: &str) -> u8 {
        label
            .chars()
            .next()
            .and_then(|c| c.to_digit(10))
            .filter(|jobs| (1..=3).contains(jobs))
            .unwrap_or(2) as u8
    }

    /// `resetAll`'s dictionary, word for word, then the theme goes back to light (the
    /// page asks the shell for that separately).
    pub fn reset_to_defaults(&mut self) {
        *self = Self::default();
    }

    /// The saved form (`MigrateXApp::save`): every field under a stable key. JSON keeps
    /// a path with spaces, backslashes or non-ASCII text intact.
    pub fn encode(&self) -> String {
        serde_json::json!({
            "language": self.language,
            "startup": self.startup,
            "density": self.density,
            "autosave": self.autosave,
            "refresh": self.refresh,
            "toasts": self.toasts,
            "sound": self.sound,
            "dedupe": self.dedupe,
            "lan": self.lan,
            "wifi": self.wifi,
            "direct": self.direct,
            "nas": self.nas,
            "cloud": self.cloud,
            "agent_mode": self.agent_mode,
            "export_secrets": self.export_secrets,
            "require_passphrase": self.require_passphrase,
            "trusted_only": self.trusted_only,
            "allow_unverified": self.allow_unverified,
            "store_path": self.store_path,
            "quota": self.quota,
            "backup_keep": self.backup_keep,
            "backup_auto": self.backup_auto,
            "resource_cap": self.resource_cap,
            "log_level": self.log_level,
            "share_diagnostics": self.share_diagnostics,
            "parallel": self.parallel,
            "plugin_updates": self.plugin_updates,
            "plugin_cpu": self.plugin_cpu,
            "plugin_unverified": self.plugin_unverified,
        })
        .to_string()
    }

    /// Reads [`Settings::encode`]'s form. A field that is missing, has the wrong type,
    /// or names a label its select does not list keeps its default, so a file from an
    /// older version still loads; `None` only when `text` is not a JSON object.
    pub fn decode(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        let object = value.as_object()?;
        let mut settings = Self::default();
        for (key, setting) in [
            ("language", Setting::Language),
            ("startup", Setting::Startup),
            ("refresh", Setting::Refresh),
            ("parallel", Setting::Parallel),
            ("resource_cap", Setting::ResourceCap),
            ("quota", Setting::Quota),
            ("backup_keep", Setting::BackupKeep),
            ("log_level", Setting::LogLevel),
            ("agent_mode", Setting::AgentMode),
            ("plugin_updates", Setting::PluginUpdates),
            ("plugin_cpu", Setting::PluginCpu),
        ] {
            if let Some(label) = object.get(key).and_then(serde_json::Value::as_str) {
                settings.set(setting, label);
            }
        }
        for (key, flag) in [
            ("autosave", SettingFlag::Autosave),
            ("toasts", SettingFlag::Toasts),
            ("sound", SettingFlag::Sound),
            ("dedupe", SettingFlag::Dedupe),
            ("lan", SettingFlag::Lan),
            ("wifi", SettingFlag::Wifi),
            ("direct", SettingFlag::Direct),
            ("nas", SettingFlag::Nas),
            ("cloud", SettingFlag::Cloud),
            ("export_secrets", SettingFlag::ExportSecrets),
            ("require_passphrase", SettingFlag::RequirePass),
            ("trusted_only", SettingFlag::TrustedOnly),
            ("allow_unverified", SettingFlag::AllowUnverified),
            ("backup_auto", SettingFlag::BackupAuto),
            ("share_diagnostics", SettingFlag::ShareDiagnostics),
            ("plugin_unverified", SettingFlag::PluginUnverified),
        ] {
            if let Some(on) = object.get(key).and_then(serde_json::Value::as_bool) {
                settings.set_flag(flag, on);
            }
        }
        // The density select has one disabled option, so nothing else is a value.
        if object.get("density").and_then(serde_json::Value::as_str) == Some("Comfortable") {
            settings.density = "Comfortable".to_owned();
        }
        if let Some(path) = object.get("store_path").and_then(serde_json::Value::as_str) {
            settings.store_path = path.to_owned();
        }
        Some(settings)
    }

    /// The path input's check (`on.storePath`): a drive root or a UNC share, then
    /// anything but the characters Windows forbids in a path.
    pub fn store_path_ok(&self) -> bool {
        let path = self.store_path.trim();
        if path.len() < 3 {
            return false;
        }
        let drive = {
            let b = path.as_bytes();
            b[1] == b':' && b[2] == b'\\' && (b[0] as char).is_ascii_alphabetic()
        };
        let unc = path.starts_with("\\\\");
        (drive || unc)
            && !path
                .chars()
                .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    }
}

/// The area a notification comes from (`notifs[].type`): it names the row and picks
/// its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Job,
    Device,
    Package,
    Plugin,
    System,
}

impl NotificationKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Job => "Job",
            Self::Device => "Device",
            Self::Package => "Package",
            Self::Plugin => "Plugin",
            Self::System => "System",
        }
    }
}

/// One notification of the Notifications page (`notifs` in `Notifications.dc.html`):
/// an event worth its own row, pinned or not until the user dismisses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// `n1`, `n2`, … The page keeps it stable across ticks, unlike a list index.
    pub id: String,
    pub kind: NotificationKind,
    pub priority: Priority,
    pub title: String,
    pub body: String,
    /// `14:31`, `Yesterday`, `2 Dec`.
    pub time: String,
    pub unread: bool,
    pub pinned: bool,
    /// Where Open leads: the page and its sub screen (`go`).
    pub target: (TargetPage, &'static str),
}

/// The page a notification's Open button leads to (`go[0]`), with its target label
/// on the page. The mockup's `TARGET` also lists Dashboard and Job Center, but no
/// notification goes there; the variants arrive with the first one that does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetPage {
    Migration,
    Devices,
    Packages,
    Reports,
    Plugins,
    Settings,
}

impl TargetPage {
    /// The screen's name as the mockup's `TARGET` shows it (`Package Manager`, not
    /// `Packages`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Migration => "Migration",
            Self::Devices => "Devices",
            Self::Packages => "Package Manager",
            Self::Reports => "Reports",
            Self::Plugins => "Plugin Manager",
            Self::Settings => "Settings",
        }
    }
}

/// One local metric: the last 30 samples, one per second, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Metric {
    pub samples: Vec<f32>,
    /// The value the sparkline's top stands for (100 for percentages).
    pub max: f32,
}

impl Metric {
    pub fn current(&self) -> f32 {
        self.samples.last().copied().unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    pub cpu: Metric,
    pub ram: Metric,
    pub disk: Metric,
    /// Mbps.
    pub network: Metric,
    /// Installed memory, which RAM's percentage is of.
    pub ram_total_gb: u32,
    /// `None` when the sensor is not exposed: the UI says Unavailable, never a guess.
    pub gpu_temperature_c: Option<f32>,
}

/// The local MigrateX agent (System Status).
#[derive(Clone, Debug, PartialEq)]
pub struct AgentSummary {
    pub running: bool,
    pub version: String,
    /// How it was started, such as "on demand".
    pub started: String,
}

/// Where a read-only run stands (`sims`): not started, checking, paused for a
/// permission, or finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunStatus {
    #[default]
    Idle,
    Running,
    Blocked,
    Done,
}

/// What a diagnostic check found. `Permission` checks need administrator rights and
/// pass once they have them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    Passed,
    Warning,
    Note,
    Permission,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticCheck {
    pub title: String,
    /// What the check finds once it has run.
    pub outcome: CheckOutcome,
    pub detail: String,
}

/// How a check's row reads right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Pending,
    Running,
    /// Waiting for administrator rights: the run is paused on it.
    NeedsPermission,
    Passed,
    Warning,
    Note,
}

/// The read-only diagnostics of the migration's source: the checks, run one a second.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostics {
    /// The device the run reads, by id: it counts for no other one.
    pub device: String,
    pub status: RunStatus,
    /// Checks finished so far; while running or blocked, the index of the current one.
    pub completed: usize,
    pub checks: Vec<DiagnosticCheck>,
}

/// The counts above the checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticsSummary {
    pub passed: usize,
    pub warnings: usize,
    pub needs_permission: usize,
    /// Whole percent of the checks finished.
    pub percent: u32,
}

impl Diagnostics {
    /// The run as it stands for `device`: not run, if it read another one. A run that
    /// has not started has no results, so it stands for any device.
    pub fn of(&self, device: Option<&str>) -> Diagnostics {
        if self.status == RunStatus::Idle || device == Some(self.device.as_str()) {
            return self.clone();
        }
        Diagnostics {
            device: String::new(),
            status: RunStatus::Idle,
            completed: 0,
            checks: Vec::new(),
        }
    }

    /// Each check's state: finished checks show their outcome (a permission check that
    /// has run passed), the current one runs or waits for permission, the rest wait.
    pub fn states(&self) -> Vec<CheckState> {
        let done = self.status == RunStatus::Done;
        (0..self.checks.len())
            .map(|i| {
                if done || i < self.completed {
                    match self.checks[i].outcome {
                        CheckOutcome::Passed | CheckOutcome::Permission => CheckState::Passed,
                        CheckOutcome::Warning => CheckState::Warning,
                        CheckOutcome::Note => CheckState::Note,
                    }
                } else if i == self.completed && self.status == RunStatus::Running {
                    CheckState::Running
                } else if i == self.completed && self.status == RunStatus::Blocked {
                    CheckState::NeedsPermission
                } else {
                    CheckState::Pending
                }
            })
            .collect()
    }

    pub fn summary(&self) -> DiagnosticsSummary {
        let states = self.states();
        let count = |s: CheckState| states.iter().filter(|x| **x == s).count();
        let total = self.checks.len().max(1) as f32;
        let percent = if self.status == RunStatus::Done {
            100
        } else {
            (self.completed as f32 / total * 100.0).round() as u32
        };
        DiagnosticsSummary {
            passed: count(CheckState::Passed),
            warnings: count(CheckState::Warning),
            needs_permission: count(CheckState::NeedsPermission),
            percent,
        }
    }
}

/// What a scan category covers; the page picks its icon from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryKind {
    Applications,
    DevTools,
    Services,
    Environment,
    Registry,
    Browsers,
    UserFolders,
    PackageManagers,
    Wsl,
    Drivers,
}

/// One category of the source scan and what it finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanCategory {
    pub kind: CategoryKind,
    pub title: String,
    /// Entries found once scanned, `None` when the category was not read.
    pub count: Option<u32>,
    pub detail: String,
    /// Whether a change on the source after the snapshot touches it.
    pub changed_by_source: bool,
}

/// How a category's row reads right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryState {
    Waiting,
    Scanning,
    Found,
    /// Found, but the source changed it after the snapshot.
    Changed,
}

/// The read-only scan of the migration's source (`sims.scan`, `scanStale`): one
/// category a second, then a snapshot that a change on the source makes stale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
    /// The device the scan reads, by id: it counts for no other one.
    pub device: String,
    pub status: RunStatus,
    /// Categories scanned so far; while running, the index of the current one.
    pub completed: usize,
    /// The source changed after the snapshot was taken.
    pub stale: bool,
    pub categories: Vec<ScanCategory>,
    pub snapshot: String,
    /// When the snapshot was taken, as the page shows it.
    pub taken: String,
}

impl Scan {
    /// The scan as it stands for `device`: not run, if it read another one. A scan that
    /// has not started has no findings, so it stands for any device.
    pub fn of(&self, device: Option<&str>) -> Scan {
        if self.status == RunStatus::Idle || device == Some(self.device.as_str()) {
            return self.clone();
        }
        Scan {
            device: String::new(),
            status: RunStatus::Idle,
            completed: 0,
            stale: false,
            categories: Vec::new(),
            snapshot: String::new(),
            taken: String::new(),
        }
    }

    pub fn states(&self) -> Vec<CategoryState> {
        let done = self.status == RunStatus::Done;
        self.categories
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if done || i < self.completed {
                    if self.stale && c.changed_by_source {
                        CategoryState::Changed
                    } else {
                        CategoryState::Found
                    }
                } else if i == self.completed && self.status == RunStatus::Running {
                    CategoryState::Scanning
                } else {
                    CategoryState::Waiting
                }
            })
            .collect()
    }

    /// Whole percent of the categories scanned.
    pub fn percent(&self) -> u32 {
        if self.status == RunStatus::Done {
            return 100;
        }
        let total = self.categories.len().max(1) as f32;
        (self.completed as f32 / total * 100.0).round() as u32
    }
}

/// What a package validation check found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationOutcome {
    Passed,
    Warning,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationCheck {
    pub title: String,
    /// What the check finds once it has run.
    pub outcome: ValidationOutcome,
    pub detail: String,
}

/// How a validation check's row reads right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationState {
    Pending,
    Running,
    Passed,
    Warning,
    Failed,
}

/// A pairing waiting for the user. Nothing is trusted until they say both screens show
/// `code` (`SECURITY.md` §5.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingRequest {
    pub name: String,
    pub address: String,
    pub code: String,
    /// The other computer asked; otherwise the user chose Pair device here.
    pub incoming: bool,
}

/// What the Package step asks a validation run to package. The passphrase is borrowed
/// from the page's cleared buffer and never stored in the state.
#[derive(Clone, Copy, Default)]
pub struct PackageRequest<'a> {
    /// The authorization for secrets, for this run only (`SECURITY.md` §7.2).
    pub include_secrets: bool,
    pub name: &'a str,
    pub passphrase: &'a str,
    /// The Backup page's choices; `None` leaves the plan's defaults.
    pub backup: Option<&'a BackupPolicy>,
}

/// The package validation of the wizard (`Validation.dc.html`, `sims.val`): manifest,
/// hashes, encryption and destination fit, one check a second. The checks are taken
/// when the run starts, from what it validates; changing the selection, a method, a
/// dependency decision or the authorization for secrets forgets the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageValidation {
    pub status: RunStatus,
    /// Checks finished so far; while running, the index of the current one.
    pub completed: usize,
    pub checks: Vec<ValidationCheck>,
    /// The destination the run validated for, by id: a run for another one does not
    /// count.
    pub destination: Option<String>,
    /// There is a package file the run checked. Without one, only what a package would
    /// hold was checked, and the page must not call it intact.
    pub written: bool,
}

/// The counts above the checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidationSummary {
    pub passed: usize,
    pub warnings: usize,
    pub failed: usize,
    /// Whole percent of the checks finished.
    pub percent: u32,
}

impl PackageValidation {
    pub fn states(&self) -> Vec<ValidationState> {
        let done = self.status == RunStatus::Done;
        self.checks
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if done || i < self.completed {
                    match c.outcome {
                        ValidationOutcome::Passed => ValidationState::Passed,
                        ValidationOutcome::Warning => ValidationState::Warning,
                        ValidationOutcome::Failed => ValidationState::Failed,
                    }
                } else if i == self.completed && self.status == RunStatus::Running {
                    ValidationState::Running
                } else {
                    ValidationState::Pending
                }
            })
            .collect()
    }

    pub fn summary(&self) -> ValidationSummary {
        let states = self.states();
        let count = |s: ValidationState| states.iter().filter(|x| **x == s).count();
        let total = self.checks.len().max(1) as f32;
        let percent = if self.status == RunStatus::Done {
            100
        } else {
            (self.completed as f32 / total * 100.0).round() as u32
        };
        ValidationSummary {
            passed: count(ValidationState::Passed),
            warnings: count(ValidationState::Warning),
            failed: count(ValidationState::Failed),
            percent,
        }
    }
}

/// How much of an item MigrateX can migrate on its own (`sup`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Full,
    Partial,
    /// Shown, but locked: it cannot be selected, so nothing is dropped silently.
    None,
}

/// A way to migrate an item (`D.M`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Reinstall,
    Export,
    Copy,
    Dump,
    Guided,
    Skip,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reinstall => "Reinstall + restore settings",
            Self::Export => "Export / import configuration",
            Self::Copy => "Copy files",
            Self::Dump => "Dump & restore data",
            Self::Guided => "Guided manual install",
            Self::Skip => "Skip this item",
        }
    }

    /// What it changes on the destination (Migration Preview's `change`).
    pub fn change(self) -> &'static str {
        match self {
            Self::Reinstall => "Installs the application, then restores its settings",
            Self::Export => "Writes configuration files and settings only",
            Self::Copy => "Creates or replaces files under the target folder",
            Self::Dump => "Creates a database and restores data into it",
            Self::Guided => "No automatic change. You follow a checklist",
            Self::Skip => "No change",
        }
    }

    /// The steps it takes on the destination, in order (Migration Preview's `steps`).
    pub fn steps(self) -> &'static [&'static str] {
        match self {
            Self::Reinstall => &[
                "Check winget source and local package cache",
                "Install the application silently",
                "Restore settings and extensions from the package",
                "Verify the installed version",
            ],
            Self::Export => &[
                "Read configuration from the package",
                "Back up the existing destination file",
                "Apply settings (merge or replace as you chose)",
                "Verify the file hashes",
            ],
            Self::Copy => &[
                "Create the target folder if missing",
                "Back up files that would be replaced",
                "Copy files with SHA-256 per file",
                "Verify counts and hashes",
            ],
            Self::Dump => &[
                "Stop nothing on the source. Dump was taken from a consistent snapshot",
                "Create the target database",
                "Restore data with pg_restore",
                "Verify row counts",
            ],
            Self::Guided => &[
                "Show the guided checklist",
                "You install the application and sign in",
                "MigrateX marks the item Unverified until you confirm",
            ],
            Self::Skip => &["Nothing is done"],
        }
    }
}

/// How much restoring an item can disturb the destination (Migration Preview's `risk`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    High,
    Medium,
    Low,
}

impl Risk {
    pub const ALL: [Self; 3] = [Self::High, Self::Medium, Self::Low];

    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }
}

/// One item the scan found on the source, and whether it is selected to migrate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    /// `None` when the source reports no size.
    pub size_mb: Option<u64>,
    pub publisher: String,
    pub support: Support,
    pub methods: Vec<Method>,
    pub recommended: Option<Method>,
    /// What migrating it involves, in a sentence.
    pub note: String,
    /// `None` when nothing has rated it.
    pub risk: Option<Risk>,
    pub selected: bool,
    /// How the user chose to migrate it; only a selected item has one.
    pub method: Option<Method>,
}

impl CatalogItem {
    /// Unsupported items cannot be selected.
    pub fn locked(&self) -> bool {
        self.support == Support::None
    }
}

/// The package's encryption parameters, and the passphrase generator, for the Package
/// step (`infrastructure::security::package_crypto`).
use crate::domain::entities::backup::BackupPolicy;
pub use crate::infrastructure::security::package_crypto::{
    ARGON2_LANES, ARGON2_MEMORY_KIB, ARGON2_PASSES, MIN_PASSPHRASE_CHARS, generate_passphrase,
};

/// Whether the destination already has a dependency (`dest` in the mockup).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepState {
    Present,
    Missing,
    Outdated,
}

impl DepState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Present => "Present",
            Self::Missing => "Missing",
            Self::Outdated => "Outdated",
        }
    }
}

/// The user's decision on a dependency the destination lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Install it on the destination.
    Install,
    Skip,
}

/// A runtime or Windows feature that items need on the destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub id: String,
    pub name: String,
    /// Ids of the items that need it.
    pub needs: Vec<String>,
    pub dest: DepState,
    pub info: String,
    /// Only one the destination lacks takes a decision; nothing is installed without one.
    pub decision: Option<Decision>,
}

impl Dependency {
    /// Missing or outdated on the destination.
    pub fn needs_decision(&self) -> bool {
        self.dest != DepState::Present
    }

    /// Needs a decision and has none yet.
    pub fn pending(&self) -> bool {
        self.needs_decision() && self.decision.is_none()
    }
}

/// The dependencies the items to migrate need (selected, and not set to Skip), in
/// order, each with the names of those items in the order it lists them.
pub fn needed_dependencies(state: &WorkspaceState) -> Vec<(&Dependency, Vec<&str>)> {
    let active: Vec<&CatalogItem> = state
        .items
        .iter()
        .filter(|i| i.selected && i.method != Some(Method::Skip))
        .collect();
    state
        .dependencies
        .iter()
        .filter_map(|d| {
            let names: Vec<&str> = d
                .needs
                .iter()
                .filter_map(|id| active.iter().find(|i| &i.id == id))
                .map(|i| i.name.as_str())
                .collect();
            (!names.is_empty()).then_some((d, names))
        })
        .collect()
}

pub use crate::domain::entities::conflict::ConflictResolution;

/// Something on the destination an item would overwrite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub id: String,
    /// The id of the item that would overwrite it.
    pub item: String,
    /// What backing up the destination's copy takes, estimated, in MB.
    pub backup_mb: u64,
    /// What already exists on the destination.
    pub what: String,
    /// The settings or files that differ: name, source value, destination value.
    pub rows: Vec<[String; 3]>,
    /// The resolutions this conflict offers, in the order shown.
    pub options: Vec<ConflictResolution>,
    /// The user's resolution. There is none until the user picks one (`SPEC.md` §12).
    pub choice: Option<ConflictResolution>,
}

/// The resolutions "Choose the safest option" prefers, first offered wins (`safeOrder`):
/// none of them replaces destination data.
const SAFE_ORDER: [ConflictResolution; 3] = [
    ConflictResolution::Merge,
    ConflictResolution::KeepBoth,
    ConflictResolution::KeepDestination,
];

/// The safest of `options`: the first in `SAFE_ORDER` offered. None when only
/// resolutions that replace destination data are offered: the mockup then takes the
/// first offered (`|| c.opts[0]`), which could overwrite data the user never looked at
/// (`SPEC.md` §12). Such a conflict waits for the user's own choice.
pub fn safest(options: &[ConflictResolution]) -> Option<ConflictResolution> {
    SAFE_ORDER.into_iter().find(|r| options.contains(r))
}

/// Why a migration may not start: checked by Final Confirmation's Start and again by
/// `Workspace::start_job`, whatever the wizard shows (`SPEC.md`: validate compatibility
/// before restore; §12: no silent overwrite).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartBlocker {
    /// No item to migrate: none selected, or every one selected set to Skip.
    NothingSelected,
    MethodsUnset,
    DependenciesPending,
    /// No finished validation of this selection for this destination.
    NotValidated,
    /// The validation found a failed check (Q-011).
    ValidationFailed,
    /// The validation checked no written package file, only what one would hold.
    PackageNotWritten,
    /// The items were not looked at for dependencies.
    DependenciesNotChecked,
    /// The destination was not looked at for conflicts, so none pending proves nothing.
    ConflictsNotChecked,
    ConflictsUnresolved,
    /// The migration the wizard started is still running or paused: starting it again
    /// would throw away its progress and checkpoints.
    AlreadyRunning,
    /// The migration the wizard started was interrupted: starting again would throw
    /// away the checkpoint Recovery resumes from.
    NeedsRecovery,
    /// This workspace cannot run migrations yet.
    Unavailable,
}

impl StartBlocker {
    pub fn reason(self) -> &'static str {
        match self {
            StartBlocker::NothingSelected => "Select at least one item to migrate.",
            StartBlocker::MethodsUnset => "Choose a method for every selected item.",
            StartBlocker::DependenciesPending => "Decide on every dependency first.",
            StartBlocker::NotValidated => "Validate the package for this destination first.",
            StartBlocker::ValidationFailed => {
                "Package validation failed. Fix the failed check and validate again."
            }
            StartBlocker::PackageNotWritten => "No package file has been written and checked.",
            StartBlocker::DependenciesNotChecked => {
                "The selected items were not checked for dependencies."
            }
            StartBlocker::ConflictsNotChecked => "The destination was not checked for conflicts.",
            StartBlocker::ConflictsUnresolved => "Resolve every conflict first.",
            StartBlocker::Unavailable => "Migrations cannot be started yet.",
            StartBlocker::NeedsRecovery => {
                "This migration was interrupted. Recover it from its checkpoint first."
            }
            StartBlocker::AlreadyRunning => {
                "This migration is already running. Pause, cancel or recover it on Migration \
                 Progress."
            }
        }
    }
}

/// The first reason the selection may not be migrated to `destination` (by id), if any.
pub fn start_blocker(state: &WorkspaceState, destination: Option<&str>) -> Option<StartBlocker> {
    let v = &state.validation;
    let wizard_job = state
        .wizard_job
        .as_deref()
        .and_then(|id| state.jobs.iter().find(|j| j.id == id));
    if wizard_job.is_some_and(|j| j.status.is_active()) {
        Some(StartBlocker::AlreadyRunning)
    } else if wizard_job.is_some_and(|j| j.status == JobStatus::Interrupted && is_recoverable(j)) {
        Some(StartBlocker::NeedsRecovery)
    } else if !state
        .items
        .iter()
        .any(|i| i.selected && i.method != Some(Method::Skip))
    {
        Some(StartBlocker::NothingSelected)
    } else if unset_methods(&state.items) > 0 {
        Some(StartBlocker::MethodsUnset)
    } else if pending_dependencies(state) > 0 {
        Some(StartBlocker::DependenciesPending)
    } else if v.status != RunStatus::Done
        || destination.is_none()
        || v.destination.as_deref() != destination
    {
        Some(StartBlocker::NotValidated)
    } else if v.summary().failed > 0 {
        Some(StartBlocker::ValidationFailed)
    } else if !v.written {
        Some(StartBlocker::PackageNotWritten)
    } else if !state.dependencies_checked {
        Some(StartBlocker::DependenciesNotChecked)
    } else if !state.conflicts_checked {
        Some(StartBlocker::ConflictsNotChecked)
    } else if pending_conflicts(state, destination) > 0 {
        Some(StartBlocker::ConflictsUnresolved)
    } else {
        None
    }
}

/// The conflicts of the items to migrate as they stand for `destination` (by id): a
/// resolution made for another destination does not count.
pub fn conflicts_for(state: &WorkspaceState, destination: Option<&str>) -> Vec<Conflict> {
    let holds = state.conflicts_destination.as_deref() == destination;
    active_conflicts(state)
        .into_iter()
        .map(|c| Conflict {
            choice: c.choice.filter(|_| holds),
            ..c.clone()
        })
        .collect()
}

/// The conflicts of the items to migrate still without a resolution for `destination`
/// (`pendingConf`).
pub fn pending_conflicts(state: &WorkspaceState, destination: Option<&str>) -> usize {
    conflicts_for(state, destination)
        .iter()
        .filter(|c| c.choice.is_none())
        .count()
}

/// The conflicts of the items to migrate (selected, and not set to Skip), in order.
pub fn active_conflicts(state: &WorkspaceState) -> Vec<&Conflict> {
    state
        .conflicts
        .iter()
        .filter(|c| {
            state
                .items
                .iter()
                .any(|i| i.id == c.item && i.selected && i.method != Some(Method::Skip))
        })
        .collect()
}

/// Needed dependencies still waiting for a decision.
pub fn pending_dependencies(state: &WorkspaceState) -> usize {
    needed_dependencies(state)
        .iter()
        .filter(|(d, _)| d.pending())
        .count()
}

/// Selected items without a method yet.
pub fn unset_methods(items: &[CatalogItem]) -> usize {
    items
        .iter()
        .filter(|i| i.selected && i.method.is_none())
        .count()
}

/// An item's size as shown: a dash when the source reports none, not zero.
pub fn item_size(mb: Option<u64>) -> String {
    mb.map_or_else(|| "\u{2014}".to_owned(), format_size)
}

/// The items' total size as shown. With sizes missing it is only a lower bound, and
/// says so.
pub fn total_size<'a>(items: impl Iterator<Item = &'a CatalogItem>) -> String {
    let sizes: Vec<_> = items.map(|i| i.size_mb).collect();
    let known: u64 = sizes.iter().flatten().sum();
    match sizes.iter().filter(|s| s.is_none()).count() {
        0 => format_size(known),
        missing if missing == sizes.len() => "\u{2014}".to_owned(),
        _ => format!("at least {}", format_size(known)),
    }
}

/// The data the migration of `items` writes, as [`total_size`] shows it: an item set to
/// Skip or installed by hand writes none (Q-022).
pub fn data_size<'a>(items: impl Iterator<Item = &'a CatalogItem>) -> String {
    total_size(items.filter(|i| !matches!(i.method, Some(Method::Skip | Method::Guided))))
}

/// The dependency whose install restarts Windows once the migration finishes.
pub const RESTART_DEPENDENCY: &str = "wsl2";

/// Migration Preview's dry run: what the selection would do to the destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewSummary {
    /// Items to restore: selected, and not set to Skip.
    pub items: usize,
    /// Data to write: those items' size before compression, as [`data_size`] shows it.
    pub size: String,
    /// Installs and reinstalls among them.
    pub installs: usize,
    /// Destination changes: those items, and the needed dependencies set to install.
    pub changes: usize,
    /// A needed dependency set to install restarts Windows.
    pub restart: bool,
    /// A selected item is installed by hand from a checklist.
    pub guided: bool,
    /// Scanned items left out: neither selected nor unsupported.
    pub unselected: usize,
}

pub fn preview_summary(state: &WorkspaceState) -> PreviewSummary {
    let selected = || state.items.iter().filter(|i| i.selected);
    let active: Vec<&CatalogItem> = selected()
        .filter(|i| i.method != Some(Method::Skip))
        .collect();
    let installed: Vec<&Dependency> = needed_dependencies(state)
        .into_iter()
        .map(|(d, _)| d)
        .filter(|d| d.decision == Some(Decision::Install))
        .collect();
    let unsupported = state.items.iter().filter(|i| i.locked()).count();
    PreviewSummary {
        items: active.len(),
        size: data_size(active.iter().copied()),
        installs: active
            .iter()
            .filter(|i| i.method == Some(Method::Reinstall))
            .count(),
        changes: active.len() + installed.len(),
        restart: installed.iter().any(|d| d.id == RESTART_DEPENDENCY),
        guided: selected().any(|i| i.method == Some(Method::Guided)),
        unselected: state.items.len() - selected().count() - unsupported,
    }
}

/// The conflicts item `id` must resolve before it is restored; none once it is skipped.
pub fn conflict_count(state: &WorkspaceState, id: &str) -> usize {
    active_conflicts(state)
        .iter()
        .filter(|c| c.item == id)
        .count()
}

/// Something the user should hear about as it happens (a toast in the mockup).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub kind: EventKind,
}

/// Everything the shell and the Dashboard read. Lists are newest first where time
/// orders them.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceState {
    pub jobs: Vec<JobSummary>,
    pub devices: Vec<DeviceSummary>,
    pub packages: Vec<PackageSummary>,
    /// Packages on connected drives this session can import (`FOUND`; `imported`
    /// marks the ones already copied into the library).
    pub importable: Vec<ImportablePackage>,
    /// Exports this session started, as (package, destination, progress) (`sims.ex`):
    /// one copy advances a step a second and ends at 100.
    pub exports: Vec<(String, String, f32)>,
    /// Destination backups the Storage tab lists (`backups`).
    pub backups: Vec<BackupSummary>,
    pub storage_capacity_mb: u64,
    pub backups_mb: u64,
    pub other_mb: u64,
    pub activity: Vec<ActivityEvent>,
    pub plugin_updates: Vec<PluginUpdate>,
    pub unread_notifications: usize,
    /// The Notifications page's list (`notifs`), newest last as the mockup keeps it.
    pub notifications: Vec<Notification>,
    /// Whether Do not disturb is on (`settings.dnd`): toasts are hidden, notifications
    /// still arrive, and failed or interrupted jobs stay pinned.
    pub do_not_disturb: bool,
    /// The Plugin Manager's plugins (`plugins`), installed and available.
    pub plugins: Vec<PluginSummary>,
    pub metrics: Metrics,
    pub agent: AgentSummary,
    /// What the agent is doing in the background, as it reports it.
    pub background_tasks: Vec<String>,
    /// The device the migration goes to (the wizard's destination), by name.
    pub destination: String,
    /// The read-only diagnostics of the migration's source.
    pub diagnostics: Diagnostics,
    /// Whether administrator rights were granted for this session (simulated UAC).
    pub elevated: bool,
    /// The read-only scan of the migration's source.
    pub scan: Scan,
    /// The package validation before the migration's preview.
    pub validation: PackageValidation,
    /// What the scan found, and what is selected to migrate.
    pub items: Vec<CatalogItem>,
    /// What the items need on the destination, with the user's decisions.
    pub dependencies: Vec<Dependency>,
    /// Whether this is the made-up sample: it is marked so, and only it may show facts
    /// that nothing read.
    pub simulated: bool,
    /// Whether the items were looked at for them: while false, an empty `dependencies`
    /// does not mean they need none.
    pub dependencies_checked: bool,
    /// What the items would overwrite on the destination.
    pub conflicts: Vec<Conflict>,
    /// Whether the destination was looked at for them: while false, an empty
    /// `conflicts` does not mean there are none.
    pub conflicts_checked: bool,
    /// The destination the conflict resolutions were made for, by id: they do not hold
    /// for another one (`conflicts_for`).
    pub conflicts_destination: Option<String>,
    /// The job the wizard started last (`w.jobId`).
    pub wizard_job: Option<String>,
    /// The job Migration Progress follows (`focusJob`).
    pub focus_job: String,
    /// The simulation's speed, 1 or 4 (`speed`).
    pub speed: u32,
    /// How many jobs may run at once, 1 to 3 (`settings.parallel`).
    pub parallel_jobs: u8,
    /// The device Details and Diagnostics show (`selDevice`).
    pub selected_device: String,
    /// The Settings page's stored preferences (`settings`). Selects keep the mockup's
    /// labels; the page renders the fixture word for word. Changing the parallel count
    /// also updates `parallel_jobs` through [`Workspace::set_setting`].
    pub settings: Settings,
    /// What Details shows beyond each summary row, by device id (`selDevice`'s fields
    /// the rows do not carry). A device without an entry has not been scanned.
    pub details: Vec<DeviceDetails>,
    /// The network discovery (`sims.disc`): how many steps it has run of
    /// `DISCOVERY_STEPS`. The hosts it found are `found`.
    pub discovery: JobRun,
    /// Hosts the last discovery found and not yet paired (`found`). Pairing moves one
    /// to the devices; Ignore drops it until the next scan.
    pub found: Vec<FoundDevice>,
    /// The last scan itself found no host, as opposed to every one being handled.
    pub found_nothing: bool,
    /// "Allow this PC to be found" is on: this computer announces its name on the local
    /// network and takes pairing requests (Q-021). Off at every start and never saved.
    pub discoverable: bool,
    /// The pairing request waiting for the user. One at a time.
    pub pairing_request: Option<PairingRequest>,
    /// Recovery's checkpoint validation (`sims.rec`).
    pub checkpoint_validation: JobRun,
    /// The destination verification (`sims.verify`): one result revealed a second.
    pub verification: JobRun,
    /// Failed items whose retry succeeded, as (job, item) (`retried`; the mockup keys it by
    /// item alone, so a retry there fixes the item in every job).
    pub retried: Vec<(String, String)>,
    /// Seconds since the data was loaded (`tick`).
    pub tick: u64,
}

impl WorkspaceState {
    /// Jobs in the Running state, which hold the parallel slots (`runningN`; a paused
    /// job does not count).
    pub fn running_jobs(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Running)
            .count()
    }

    /// Whether item `item` of job `job` was retried.
    pub fn is_retried(&self, job: &str, item: &str) -> bool {
        self.retried.iter().any(|(j, i)| j == job && i == item)
    }

    pub fn job_counts(&self) -> JobCounts {
        let count =
            |f: &dyn Fn(JobStatus) -> bool| self.jobs.iter().filter(|j| f(j.status)).count();
        JobCounts {
            total: self.jobs.len(),
            running: count(&JobStatus::is_active),
            done: count(&|s| matches!(s, JobStatus::Completed | JobStatus::CompletedWithWarnings)),
            warnings: count(&|s| s == JobStatus::CompletedWithWarnings),
            failed: count(&|s| s == JobStatus::Failed),
            interrupted: count(&|s| s == JobStatus::Interrupted),
            queued: count(&|s| s == JobStatus::Queued),
        }
    }

    /// The destination device, when it is still known.
    pub fn destination_device(&self) -> Option<&DeviceSummary> {
        self.devices.iter().find(|d| d.name == self.destination)
    }

    /// The first running or paused job.
    pub fn active_job(&self) -> Option<&JobSummary> {
        self.jobs.iter().find(|j| j.status.is_active())
    }

    pub fn storage(&self) -> Storage {
        let packages_mb = self.packages.iter().map(|p| p.size_mb).sum();
        let used = packages_mb + self.backups_mb + self.other_mb;
        Storage {
            capacity_mb: self.storage_capacity_mb,
            packages_mb,
            backups_mb: self.backups_mb,
            other_mb: self.other_mb,
            free_mb: self.storage_capacity_mb.saturating_sub(used),
        }
    }
}

/// The edits to preferences and notifications, the same in every [`Workspace`].
impl WorkspaceState {
    pub(super) fn set_setting(&mut self, setting: Setting, label: &str) -> bool {
        if setting == Setting::Parallel {
            self.parallel_jobs = Settings::parallel_slots(label);
        }
        self.settings.set(setting, label)
    }

    /// The Job Center offers 1 to 3 jobs at once.
    pub(super) fn set_parallel(&mut self, jobs: u8) {
        if (1..=3).contains(&jobs) {
            self.parallel_jobs = jobs;
        }
    }

    pub(super) fn reset_settings(&mut self) {
        self.settings.reset_to_defaults();
        self.parallel_jobs = 2;
    }

    pub(super) fn restore_settings(&mut self, settings: Settings) {
        self.parallel_jobs = Settings::parallel_slots(&settings.parallel);
        self.settings = settings;
    }

    // Item selection. A locked item is never selected, and only a selected one has a
    // method.
    pub(super) fn toggle_item(&mut self, id: &str) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.selected = !item.selected && !item.locked();
            if !item.selected {
                item.method = None;
            }
        }
    }

    pub(super) fn set_selected(&mut self, ids: &[String], on: bool) {
        for item in &mut self.items {
            if ids.contains(&item.id) {
                item.selected = on && !item.locked();
                if !item.selected {
                    item.method = None;
                }
            }
        }
    }

    pub(super) fn clear_selection(&mut self) {
        for item in &mut self.items {
            item.selected = false;
            item.method = None;
        }
    }

    pub(super) fn set_method(&mut self, id: &str, method: Option<Method>) {
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return;
        };
        let offered = method.is_none_or(|m| item.methods.contains(&m));
        if item.selected && offered {
            item.method = method;
        }
    }

    pub(super) fn apply_recommended_methods(&mut self) {
        for item in &mut self.items {
            if item.selected && item.method.is_none() {
                item.method = item.recommended;
            }
        }
    }

    pub(super) fn set_notification_read(&mut self, id: &str, unread: bool) {
        let Some(notification) = self.notifications.iter_mut().find(|n| n.id == id) else {
            return;
        };
        if unread && !notification.unread {
            self.unread_notifications += 1;
        } else if !unread && notification.unread {
            self.unread_notifications = self.unread_notifications.saturating_sub(1);
        }
        notification.unread = unread;
    }

    pub(super) fn mark_all_notifications_read(&mut self) {
        for n in &mut self.notifications {
            n.unread = false;
        }
        self.unread_notifications = 0;
    }

    pub(super) fn toggle_notification_pin(&mut self, id: &str) {
        if let Some(n) = self.notifications.iter_mut().find(|n| n.id == id) {
            n.pinned = !n.pinned;
        }
    }

    pub(super) fn delete_notification(&mut self, id: &str) {
        if let Some(position) = self.notifications.iter().position(|n| n.id == id)
            && self.notifications.remove(position).unread
        {
            self.unread_notifications = self.unread_notifications.saturating_sub(1);
        }
    }
}

/// The workspace as the UI sees it.
pub trait Workspace {
    fn state(&self) -> &WorkspaceState;

    /// Moves the data on by `seconds` (`tick`). Returns what the user should hear about.
    fn advance(&mut self, seconds: u64) -> Vec<Notice>;

    /// Pauses a running job or resumes a paused one; other jobs stay as they are.
    fn set_paused(&mut self, job_id: &str, paused: bool) -> Option<Notice>;

    /// Stops a running job as if the destination's connection were lost (`interrupt`).
    fn interrupt_job(&mut self, job_id: &str) -> Option<Notice>;

    /// Cancels a running, paused, interrupted or failed job at its last checkpoint
    /// (`cancel`). What it already wrote to the destination stays there.
    fn cancel_job(&mut self, job_id: &str) -> Option<Notice>;

    /// Validates the last checkpoint of recoverable job `id`, one check a second
    /// (`run('rec')`). Read-only.
    fn validate_checkpoint(&mut self, id: &str);

    /// Forgets the checkpoint validation (`resetSim('rec')`).
    fn reset_checkpoint_validation(&mut self);

    /// Verifies finished job `id` on the destination, one item a second (`run('verify')`),
    /// and starts over when it already has. Read-only; refused for a job still running or
    /// stopped short.
    fn verify_job(&mut self, id: &str);

    /// Shows device `id` on Details and Diagnostics (`selDev`). An unknown id is ignored.
    fn select_device(&mut self, id: &str);

    /// Connects an offline device or disconnects an online one (`devAct` toggle).
    fn toggle_device(&mut self, id: &str) -> Option<Notice>;

    /// Removes a device and its trust (`devAct` untrust): it must be paired again to take
    /// part in a migration. Packages made from it stay in the library.
    fn untrust_device(&mut self, id: &str) -> Option<Notice>;

    /// Adds a device entered by hand: not trusted and offline until it is paired
    /// (`SECURITY.md` §5.2; the mockup adds it trusted and online).
    fn add_device(&mut self, entry: NewDevice) -> Result<Notice, NewDeviceError>;

    /// Scans the local network for MigrateX devices (`run('disc')`). It only lists
    /// hosts; it never connects or installs anything.
    fn start_discovery(&mut self);

    /// Turns announcing this computer's name on the local network, and taking pairing
    /// requests, on or off (Q-021). Stays off, with a notice saying why, when it cannot
    /// do both.
    fn set_discoverable(&mut self, on: bool) -> Option<Notice>;

    /// Answers the waiting pairing request: `true` only when the user saw the same code
    /// on both screens, which stores the trust — a completed pairing is what sets it
    /// (`SECURITY.md` §5.2). A discovered host paired this way leaves the found list.
    fn answer_pairing(&mut self, matches: bool) -> Option<Notice>;

    /// Drops discovered host `id` without pairing it (`unfound`, Ignore). Another scan
    /// finds it again.
    fn ignore_found(&mut self, id: &str);

    /// Starts pairing with discovered host `id`: the request it leads to, with the code
    /// to compare, is `pairing_request`. A notice says what is happening or why not.
    fn start_pairing(&mut self, id: &str) -> Option<Notice>;

    /// Starts queued job `id` ahead of its turn (`jobAct` start). Refused when it is not
    /// queued or every parallel slot is taken.
    fn start_queued(&mut self, id: &str) -> Option<Notice>;

    /// Runs failed job `id` again from its last checkpoint, without validating it first
    /// (`jobAct` retry; Recovery's `resume_from` validates).
    fn retry_job(&mut self, id: &str) -> Option<Notice>;

    /// Swaps queued job `id` with its neighbour, one earlier or one later (`queueMove`).
    fn move_queued(&mut self, id: &str, later: bool);

    /// Sets how many jobs may run at once; anything outside 1 to 3 is ignored.
    fn set_parallel(&mut self, jobs: u8);

    /// Retries failed item `item` of job `job` from the local package cache (`retryItem`);
    /// it succeeds in the simulation. Refused for an item that did not fail.
    fn retry_item(&mut self, job: &str, item: &str) -> Option<Notice>;

    /// Runs recoverable job `id` again from its last checkpoint and follows it
    /// (`resumeFrom`). Refused until that checkpoint is validated.
    fn resume_from(&mut self, id: &str) -> Option<Notice>;

    /// Follows job `id` (`focusJob`): Migration Progress shows it, and it runs faster.
    fn focus_job(&mut self, id: &str);

    /// The simulation's speed, 1× or 4× (`speed`).
    fn set_speed(&mut self, speed: u32);

    /// Runs the integrity check of package `id` again (`pkgAct` validate). An
    /// Unverified package passes in the simulation; a Failed one stays blocked, its
    /// hash mismatch cannot be repaired here — re-export it from the source.
    fn validate_package(&mut self, id: &str) -> Option<Notice>;

    /// Deletes package `id` from the package store (`pkgAct` delete). Its file is
    /// removed from the store only; the source PC and destinations are not touched.
    fn delete_package(&mut self, id: &str) -> Option<Notice>;

    /// Copies importable package `id` from its drive into the library
    /// (`addPackage`). It lands as Unverified: its hash and encryption header are
    /// checked when it is validated, and again on every new destination.
    fn import_package(&mut self, id: &str) -> Option<Notice>;

    /// Asks for a package folder and copies it into the store, as Unverified.
    fn choose_import(&mut self) -> Option<Notice>;

    /// Copies package `id` to `to` (`ex.run`), optionally re-verifying the copy with
    /// SHA-256. The package stays encrypted; the passphrase is never exported.
    fn export_package(&mut self, id: &str, to: &str, verify: bool) -> Option<Notice>;

    /// Starts the read-only diagnostics of `device` over (`run('diag')`). Nothing on the
    /// device changes.
    fn start_diagnostics(&mut self, device: &str);

    /// Forgets the diagnostics run (`resetSim('diag')`), as when the source changes.
    fn reset_diagnostics(&mut self);

    /// Grants administrator rights for this session (`elevate`); a run paused for them
    /// goes on.
    fn grant_elevation(&mut self) -> Notice;

    /// Scans `device` from the first category (`run('scan')`); read-only.
    fn start_scan(&mut self, device: &str);

    /// Forgets the scan and its staleness (`resetSim('scan')`, `scanStale: false`), as
    /// when the source changes or a migration starts over.
    fn reset_scan(&mut self);

    /// Makes the next scan read every area again (`clearCache`). The shown scan,
    /// its items and the selection stay until that scan ends.
    fn clear_scan_cache(&mut self);

    /// The source changed after the snapshot (`staleScan`, a simulation control).
    fn mark_source_changed(&mut self);

    /// Re-reads what changed since the snapshot (`revalidate`).
    fn revalidate_scan(&mut self) -> Notice;

    /// Selects an item, or deselects it if selected. Locked items stay unselected.
    fn toggle_item(&mut self, id: &str);

    /// Selects or deselects the items given. Locked items stay unselected.
    fn set_selected(&mut self, ids: &[String], on: bool);

    /// Selects every item the scan recommends; secrets and drivers stay unselected.
    fn select_recommended(&mut self) -> Notice;

    /// Deselects every item (also when a new migration starts).
    fn clear_selection(&mut self);

    /// Decides on a dependency the destination lacks; one it has is refused.
    fn set_dependency(&mut self, id: &str, decision: Decision);

    /// Approves installing each of `ids` the destination lacks.
    fn approve_dependencies(&mut self, ids: &[String]);

    /// Forgets every dependency decision (a new migration).
    fn reset_dependencies(&mut self);

    /// Resolves conflict `id` with `choice` for `destination`; a resolution it does not
    /// offer is refused. Resolutions made for another destination are forgotten first.
    fn set_conflict(&mut self, id: &str, choice: ConflictResolution, destination: Option<&str>);

    /// Gives each unresolved conflict of the items to migrate its safest resolution
    /// (`safest`) for `destination`; one with no safe resolution stays unresolved.
    /// Resolutions made for another destination are forgotten first.
    fn resolve_safest(&mut self, destination: Option<&str>);

    /// Forgets every conflict resolution (a new migration).
    fn reset_conflicts(&mut self);

    /// Starts migrating the selection from `source` to `destination` (`startJob`), or
    /// refuses with the first `start_blocker`. Returns the toast to show.
    fn start_job(
        &mut self,
        source: &str,
        destination: &str,
        transfer: &str,
    ) -> Result<Notice, StartBlocker>;

    /// Sets or clears a selected item's method. A method the item does not offer, or an
    /// item not selected, is refused. Deselecting an item clears its method.
    fn set_method(&mut self, id: &str, method: Option<Method>);

    /// Gives every selected item without a method its recommended one.
    fn apply_recommended_methods(&mut self) -> Notice;

    /// Validates the package for `destination` from the first check (`run('val')`):
    /// the checks are taken from the selection, the dependency decisions and the
    /// destination's free space as they are now. Every change to the selection, a
    /// method or a dependency decision resets the run.
    fn start_validation(&mut self, destination: Option<&str>, package: PackageRequest<'_>);

    /// Forgets the validation run (`resetSim('val')`), as when a migration starts over.
    fn reset_validation(&mut self);

    /// Turns Do not disturb on or off (`setting('dnd', …)`): toasts are hidden, but
    /// notifications still arrive and important items stay pinned.
    fn set_do_not_disturb(&mut self, on: bool);

    /// Stores one Settings dropdown's pick (`setting(k, v)`). A label the field does
    /// not list is refused. `Setting::Parallel` also updates `parallel_jobs` (1 to 3).
    fn set_setting(&mut self, setting: Setting, label: &str) -> bool;

    /// Flips one Settings switch (`setting(k, !v)`), the fields the mockup toggles
    /// directly. Unknown fields do nothing and return `false`.
    fn set_flag(&mut self, flag: SettingFlag, on: bool);

    /// Rewrites the package store path (`on.storePath`); the page validates before
    /// raising the intent, and stores what it typed either way.
    fn set_store_path(&mut self, path: String);

    /// Puts every setting back to the mockup's fixture (`resetAll`), the parallel
    /// count included.
    fn reset_settings(&mut self);

    /// Puts the settings saved by the last run in place, before the first frame; the
    /// parallel count follows. The page says changes are saved on this PC.
    fn restore_settings(&mut self, settings: Settings);

    /// Marks notification `id` read (`unread: false`) or back to unread
    /// (`notifAct(id, 'read' | 'unread')`). An unknown id is ignored.
    fn set_notification_read(&mut self, id: &str, unread: bool);

    /// Marks every notification read (`notifAllRead`).
    fn mark_all_notifications_read(&mut self);

    /// Pins or unpins notification `id` (`notifAct(id, 'pin')`). An unknown id is
    /// ignored.
    fn toggle_notification_pin(&mut self, id: &str);

    /// Deletes notification `id` (`notifAct(id, 'delete')`). It is gone from the list;
    /// a pinned item the user dismissed does not come back.
    fn delete_notification(&mut self, id: &str);

    /// Applies the user's reviewed `action` to plugin `id` (`plugAct`). A plugin that
    /// is not installed refuses everything except Install; an enable with a permission
    /// still ungranted is refused (`SECURITY.md` §9.2: validate permissions before
    /// activation). Returns the toast to show, or `None` when the action was refused
    /// or silent.
    fn apply_plugin_action(&mut self, id: &str, action: &PluginAction) -> Option<Notice>;
}

/// A size in MB as the mockups write it (`fmt`): TB and GB with one decimal, MB whole.
/// Ties round up, as JavaScript's `toFixed` does.
pub fn format_size(mb: u64) -> String {
    const GB: u64 = 1024;
    const TB: u64 = 1024 * 1024;
    let one_decimal = |value: u64, unit: u64| {
        // Tenths, rounded half up, in integers: no binary rounding.
        let tenths = (value * 10 * 2 + unit) / (unit * 2);
        format!("{}.{}", tenths / 10, tenths % 10)
    };
    if mb >= TB {
        format!("{} TB", one_decimal(mb, TB))
    } else if mb >= GB {
        format!("{} GB", one_decimal(mb, GB))
    } else {
        format!("{mb} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unread_capacity_gives_no_share_of_the_bar() {
        let mut storage = Storage {
            capacity_mb: 0,
            packages_mb: 4096,
            backups_mb: 0,
            other_mb: 0,
            free_mb: 0,
        };
        assert_eq!(storage.percent(4096), 0.0);
        storage.capacity_mb = 8192;
        assert_eq!(storage.percent(4096), 50.0);
    }

    #[test]
    fn sizes_follow_the_mockup_format() {
        assert_eq!(format_size(512), "512 MB");
        assert_eq!(format_size(1024), "1.0 GB");
        assert_eq!(format_size(41200), "40.2 GB");
        // 78080 MB = 76.25 GB: a tie, rounded up like `toFixed(1)`.
        assert_eq!(format_size(78080), "76.3 GB");
        assert_eq!(format_size(1048576), "1.0 TB");
        assert_eq!(format_size(655776), "640.4 GB");
    }

    fn job(status: JobStatus) -> JobSummary {
        JobSummary {
            id: String::new(),
            title: String::new(),
            source: String::new(),
            destination: String::new(),
            started: String::new(),
            status,
            pct: 0.0,
            checkpoint: 0,
            items: vec![],
            transfer: String::new(),
            elapsed: 0,
            reason: None,
        }
    }

    /// A finished run shows every outcome, whatever `completed` says; the permission
    /// check counts as passed once it ran.
    #[test]
    fn a_finished_run_shows_every_outcome() {
        let check = |outcome| DiagnosticCheck {
            title: String::new(),
            outcome,
            detail: String::new(),
        };
        let d = Diagnostics {
            device: "d1".to_owned(),
            status: RunStatus::Done,
            completed: 0,
            checks: vec![
                check(CheckOutcome::Passed),
                check(CheckOutcome::Permission),
                check(CheckOutcome::Warning),
                check(CheckOutcome::Note),
            ],
        };
        assert_eq!(
            d.states(),
            [
                CheckState::Passed,
                CheckState::Passed,
                CheckState::Warning,
                CheckState::Note
            ]
        );
        assert_eq!(d.summary().percent, 100);
    }

    /// A finished scan shows every category found, whatever `completed` says; a stale
    /// one marks only the categories the change touched.
    #[test]
    fn a_finished_scan_shows_every_category() {
        let category = |changed_by_source| ScanCategory {
            kind: CategoryKind::Applications,
            title: String::new(),
            count: Some(1),
            detail: String::new(),
            changed_by_source,
        };
        let mut scan = Scan {
            device: String::new(),
            status: RunStatus::Done,
            completed: 0,
            stale: false,
            categories: vec![category(true), category(false)],
            snapshot: String::new(),
            taken: String::new(),
        };
        assert_eq!(scan.states(), [CategoryState::Found; 2]);
        scan.stale = true;
        assert_eq!(
            scan.states(),
            [CategoryState::Changed, CategoryState::Found]
        );
        assert_eq!(scan.percent(), 100);
    }

    #[test]
    fn job_counts_group_statuses_as_the_overview_does() {
        let metric = || Metric {
            samples: vec![0.0],
            max: 100.0,
        };
        let state = WorkspaceState {
            jobs: [
                JobStatus::Running,
                JobStatus::Paused,
                JobStatus::Queued,
                JobStatus::Completed,
                JobStatus::CompletedWithWarnings,
                JobStatus::Failed,
                JobStatus::Interrupted,
                JobStatus::Cancelled,
            ]
            .map(job)
            .to_vec(),
            devices: vec![],
            packages: vec![],
            storage_capacity_mb: 10,
            backups_mb: 3,
            other_mb: 4,
            activity: vec![],
            plugin_updates: vec![],
            unread_notifications: 0,
            notifications: vec![],
            do_not_disturb: false,
            plugins: vec![],
            metrics: Metrics {
                cpu: metric(),
                ram: metric(),
                disk: metric(),
                network: metric(),
                ram_total_gb: 32,
                gpu_temperature_c: None,
            },
            agent: AgentSummary {
                running: true,
                version: "0.9.2".to_owned(),
                started: "on demand".to_owned(),
            },
            background_tasks: vec![],
            destination: String::new(),
            diagnostics: Diagnostics {
                device: String::new(),
                status: RunStatus::Idle,
                completed: 0,
                checks: vec![],
            },
            elevated: false,
            scan: Scan {
                device: String::new(),
                status: RunStatus::Idle,
                completed: 0,
                stale: false,
                categories: vec![],
                snapshot: String::new(),
                taken: String::new(),
            },
            validation: PackageValidation {
                status: RunStatus::Idle,
                completed: 0,
                checks: vec![],
                destination: None,
                written: true,
            },
            items: vec![],
            dependencies: vec![],
            conflicts: vec![],
            simulated: true,
            dependencies_checked: true,
            conflicts_checked: true,
            conflicts_destination: None,
            wizard_job: None,
            focus_job: String::new(),
            speed: 1,
            parallel_jobs: 2,
            selected_device: String::new(),
            settings: Settings::default(),
            details: Vec::new(),
            discovery: JobRun::default(),
            found: vec![],
            found_nothing: false,
            discoverable: false,
            pairing_request: None,
            backups: vec![],
            exports: vec![],
            importable: vec![],
            checkpoint_validation: JobRun::default(),
            verification: JobRun::default(),
            retried: vec![],
            tick: 0,
        };
        assert_eq!(
            state.job_counts(),
            JobCounts {
                total: 8,
                running: 2,
                done: 2,
                warnings: 1,
                failed: 1,
                interrupted: 1,
                queued: 1,
            }
        );
        assert_eq!(
            state.active_job().map(|j| j.status),
            Some(JobStatus::Running)
        );
        assert_eq!(state.storage().free_mb, 3);
    }

    /// Every Settings field survives the saved form, a non-ASCII path included.
    #[test]
    fn settings_round_trip_through_their_saved_form() {
        let mut settings = Settings::default();
        assert!(settings.set(Setting::Language, "ไทย (Thai)"));
        settings.set(Setting::Quota, "No limit");
        settings.set_flag(SettingFlag::Cloud, true);
        settings.set_flag(SettingFlag::Dedupe, false);
        settings.store_path = "\\\\NAS\\ส่วนแบ่ง\\MigrateX".to_owned();
        let restored = Settings::decode(&settings.encode()).expect("a JSON object");
        assert_eq!(restored, settings);
    }

    /// A saved form from an older version loads: missing fields keep their default and
    /// a label a select no longer lists is ignored, never rendered.
    #[test]
    fn an_old_saved_form_keeps_defaults() {
        let settings = Settings::decode(r#"{"quota":"2 TB","language":"Klingon","toasts":false}"#)
            .expect("a JSON object");
        assert_eq!(settings.quota, "1 TB", "2 TB is not offered");
        assert_eq!(settings.language, "English", "Klingon is not offered");
        assert!(!settings.toasts);
        assert_eq!(settings.store_path, "E:\\MigrateX");
        assert!(Settings::decode("not json").is_none());
        assert!(Settings::decode("[1, 2]").is_none(), "not an object");
    }

    /// The parallel select's label names the Job Center's slots; anything else is two.
    #[test]
    fn parallel_labels_name_one_to_three_slots() {
        assert_eq!(Settings::parallel_slots("1 (one at a time)"), 1);
        assert_eq!(Settings::parallel_slots("2"), 2);
        assert_eq!(Settings::parallel_slots("3"), 3);
        assert_eq!(Settings::parallel_slots("4"), 2);
        assert_eq!(Settings::parallel_slots(""), 2);
    }
}
