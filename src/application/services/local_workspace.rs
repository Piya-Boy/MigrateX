//! The [`Workspace`] of real data (`ROADMAP.md` item 16): this computer, read through the
//! platform adapter on a worker thread, and the devices stored on it. It never falls back to sample data: what has not been read is shown as
//! unknown, and an action without a backend says so or does nothing.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::SystemTime;

use super::device_registry::{ConnectionKind, DeviceRegistry, ManualDevice, RegisteredDevice};
use super::device_store::DeviceStore;
use super::workspace::{
    AgentSummary, CategoryKind, CheckOutcome, ConflictResolution, Decision, DeviceDetails,
    DeviceKind, DeviceRole, DeviceSummary, DiagnosticCheck, Diagnostics, EventKind, JobRun, Method,
    Metric, Metrics, NewDevice, NewDeviceError, Notice, Notification, NotificationKind,
    PackageValidation, PluginAction, Priority, RunStatus, Scan, ScanCategory, Setting, SettingFlag,
    Settings, StartBlocker, TargetPage, Volume, Workspace, WorkspaceState,
};
use crate::application::use_cases::scan_device::scan_snapshot;
use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole as Role, TrustState};
use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
use crate::domain::entities::inventory::ComponentKind;
use crate::domain::entities::migration_candidate::{AreaGap, candidates};
use crate::domain::entities::scan_snapshot::{Findings, ProblemScope, ScanArea, ScanSnapshot};
use crate::platform::abstraction::{PlatformAdapter, PlatformError};

const UNKNOWN: &str = "—";
/// The connection choices of Add device, as the page words them.
const CONNECTIONS: [(&str, ConnectionKind); 4] = [
    ("LAN", ConnectionKind::Lan),
    ("Wi-Fi", ConnectionKind::WiFi),
    ("Direct", ConnectionKind::Direct),
    ("Network Drive", ConnectionKind::NetworkDrive),
];

/// What a read of this computer returns.
type Read = Result<Findings<DeviceCapabilities>, PlatformError>;

pub struct LocalWorkspace {
    adapter: Arc<dyn PlatformAdapter>,
    /// The read of this computer under way, and the diagnostics run. Dropping one
    /// drops its result, so a run that was reset cannot report.
    reading: Option<Receiver<Read>>,
    diagnosing: Option<Receiver<Read>>,
    /// The source scan under way, and the last one's snapshot of this computer, which
    /// the next one refreshes.
    scanning: Option<Receiver<ScanSnapshot>>,
    snapshot: Option<ScanSnapshot>,
    /// What the pages call the last snapshot: its number here and when it was taken.
    scans: u32,
    taken: String,
    state: WorkspaceState,
    registry: DeviceRegistry,
    store: DeviceStore,
    /// Why the stored devices could not be read. While set, nothing is saved: a save
    /// would replace the file, and the devices in it, with the ones shown.
    unreadable: Option<String>,
    /// Raised by the next [`Workspace::advance`].
    pending: Vec<Notice>,
}

impl LocalWorkspace {
    /// `local_name` is this computer's name. What it is made of is read in the
    /// background and shown by a later [`Workspace::advance`].
    pub fn new(local_name: &str, store: DeviceStore, adapter: Arc<dyn PlatformAdapter>) -> Self {
        let mut registry = DeviceRegistry::new(local_name, None);
        let loaded = match store.load() {
            Ok(None) => Ok(()),
            Ok(Some(stored)) => registry
                .load_stored(stored.devices, stored.next_manual)
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let mut ws = Self {
            reading: Some(read(&adapter)),
            diagnosing: None,
            scanning: None,
            snapshot: None,
            scans: 0,
            taken: String::new(),
            adapter,
            state: empty_state(),
            registry,
            store,
            unreadable: loaded.err(),
            pending: Vec::new(),
        };
        if let Some(why) = &ws.unreadable {
            let text =
                format!("Stored devices could not be read, and the file is left unchanged: {why}.");
            ws.state.notifications.push(Notification {
                id: "devices-unreadable".to_owned(),
                kind: NotificationKind::System,
                priority: Priority::High,
                title: "Stored devices could not be read".to_owned(),
                body: text.clone(),
                time: "Now".to_owned(),
                unread: true,
                pinned: true,
                target: (TargetPage::Devices, "manager"),
            });
            ws.state.unread_notifications = 1;
            ws.pending.push(Notice {
                text,
                kind: EventKind::Err,
            });
        }
        ws.state.selected_device = ws.registry.devices()[0].device.id.as_str().to_owned();
        ws.show_devices();
        ws
    }

    fn show_devices(&mut self) {
        self.state.devices = self.registry.devices().iter().map(summary).collect();
        self.state.details = self.registry.devices().iter().filter_map(details).collect();
        self.show_snapshot();
    }

    /// What the last snapshot says about this computer.
    fn show_snapshot(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        self.state.devices[0].snapshot = format!("SNAP-{} \u{b7} {}", self.scans, self.taken);
        let local = &self.state.devices[0].id;
        if let Some(details) = self.state.details.iter_mut().find(|d| &d.id == local) {
            details.apps = read_count(snapshot, ScanArea::Applications, || {
                snapshot.applications().len()
            });
        }
    }

    /// Takes in a finished scan of this computer.
    fn collect_scan(&mut self) {
        let Some(receiver) = &self.scanning else {
            return;
        };
        let snapshot = match receiver.try_recv() {
            Ok(snapshot) => snapshot,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.reset_scan();
                self.pending.push(unread("the scanner stopped"));
                return;
            }
        };
        self.scanning = None;
        let categories = categories(&snapshot);
        let read = categories.iter().filter(|c| c.count.is_some()).count();
        // Not a finished scan: it would read as one that found nothing to migrate.
        if read == 0 {
            let why: Vec<_> = categories
                .iter()
                .filter(|c| c.kind != CategoryKind::DevTools)
                .map(|c| format!("{}: {}", c.title, c.detail))
                .collect();
            self.reset_scan();
            self.pending.push(unread(&why.join("; ")));
            return;
        }
        self.scans += 1;
        self.taken = self.adapter.local_time(SystemTime::now()).map_or_else(
            |_| UNKNOWN.to_owned(),
            |t| {
                format!(
                    "{:04}-{:02}-{:02} {:02}:{:02}",
                    t.year, t.month, t.day, t.hour, t.minute
                )
            },
        );
        self.state.scan = Scan {
            device: self.registry.devices()[0].device.id.as_str().to_owned(),
            status: RunStatus::Done,
            completed: read,
            stale: false,
            categories,
            snapshot: format!("SNAP-{}", self.scans),
            taken: self.taken.clone(),
        };
        self.snapshot = Some(snapshot);
        self.show_devices();
    }

    /// Takes in a finished read of this computer.
    fn record(&mut self, capabilities: DeviceCapabilities) {
        let local = self.registry.devices()[0].device.id.clone();
        if let Err(e) = self.registry.record_capabilities(&local, capabilities) {
            self.pending.push(unread(&e.to_string()));
        }
        self.show_devices();
    }

    fn collect(&mut self) {
        self.collect_scan();
        if let Some(result) = finished(&mut self.reading) {
            match result {
                Ok(findings) => self.record(findings.found),
                Err(e) => self.pending.push(unread(&e)),
            }
        }
        if let Some(result) = finished(&mut self.diagnosing) {
            match result {
                Ok(findings) => {
                    let checks = checks(&findings);
                    self.state.diagnostics = Diagnostics {
                        device: self.registry.devices()[0].device.id.as_str().to_owned(),
                        status: RunStatus::Done,
                        completed: checks.len(),
                        checks,
                    };
                    self.record(findings.found);
                }
                // Not a finished run: it would read as one with nothing wrong.
                Err(e) => {
                    self.reset_diagnostics();
                    self.pending.push(unread(&e));
                }
            }
        }
    }

    /// Stores `registry`, then shows it. Nothing changes if it cannot be stored.
    fn commit(&mut self, registry: DeviceRegistry) -> Result<(), String> {
        if self.unreadable.is_some() {
            return Err("the stored devices could not be read".to_owned());
        }
        self.store.save(&registry).map_err(|e| e.to_string())?;
        self.registry = registry;
        self.show_devices();
        Ok(())
    }
}

/// Reads this computer on a thread of its own: reading can take seconds, and the UI
/// must not wait.
fn read(adapter: &Arc<dyn PlatformAdapter>) -> Receiver<Read> {
    let (send, receive) = mpsc::channel();
    let adapter = Arc::clone(adapter);
    std::thread::spawn(move || {
        // Nobody listens any more once the run is reset.
        let _ = send.send(adapter.collect_system_diagnostics());
    });
    receive
}

/// The read's result once it has one. A thread that ended without sending one failed.
fn finished(
    slot: &mut Option<Receiver<Read>>,
) -> Option<Result<Findings<DeviceCapabilities>, String>> {
    let result = match slot.as_ref()?.try_recv() {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err("the reader stopped".to_owned()),
    };
    *slot = None;
    Some(result)
}

fn unread(why: &str) -> Notice {
    Notice {
        text: format!("This computer could not be read: {why}."),
        kind: EventKind::Err,
    }
}

/// Scans this computer on a thread of its own.
fn scan_on_thread(
    adapter: &Arc<dyn PlatformAdapter>,
    device: DeviceId,
    previous: Option<ScanSnapshot>,
) -> Receiver<ScanSnapshot> {
    let (send, receive) = mpsc::channel();
    let adapter = Arc::clone(adapter);
    std::thread::spawn(move || {
        let _ = send.send(scan_snapshot(adapter.as_ref(), device, previous.as_ref()));
    });
    receive
}

/// How many `area` holds, or `None` when it was not read: an empty list would then not
/// mean that there is nothing.
fn read_count(
    snapshot: &ScanSnapshot,
    area: ScanArea,
    found: impl FnOnce() -> usize,
) -> Option<u32> {
    let found = u32::try_from(found()).unwrap_or(u32::MAX);
    match gap(snapshot, area) {
        // What an earlier scan found is not what is there now.
        Some(AreaGap::Unsupported | AreaGap::Failed) => None,
        Some(AreaGap::Incomplete) | None => Some(found),
    }
}

fn gap(snapshot: &ScanSnapshot, area: ScanArea) -> Option<AreaGap> {
    candidates(snapshot)
        .gaps
        .into_iter()
        .find_map(|(a, gap)| (a == area).then_some(gap))
}

/// What a category's row says under its title: what was read, and what is missing.
fn detail(snapshot: &ScanSnapshot, area: ScanArea, read: &str) -> String {
    match gap(snapshot, area) {
        None => read.to_owned(),
        Some(AreaGap::Unsupported) => "Not supported on this computer".to_owned(),
        Some(AreaGap::Failed) => {
            let why = snapshot
                .problems()
                .iter()
                .find(|p| p.area == area && p.scope == ProblemScope::Area)
                .map_or(UNKNOWN, |p| p.message.as_str());
            format!("Could not be read: {why}")
        }
        Some(AreaGap::Incomplete) => {
            let missing = snapshot
                .problems()
                .iter()
                .filter(|p| p.area == area && p.scope == ProblemScope::Entry)
                .count();
            format!("{read}. Entries that could not be read: {missing}")
        }
    }
}

fn categories(snapshot: &ScanSnapshot) -> Vec<ScanCategory> {
    let category = |kind, title: &str, count, detail| ScanCategory {
        kind,
        title: title.to_owned(),
        count,
        detail,
        changed_by_source: false,
    };
    let variables = || {
        snapshot
            .environment()
            .iter()
            .filter(|c| c.kind == ComponentKind::EnvironmentVariable)
            .count()
    };
    vec![
        category(
            CategoryKind::Applications,
            "Installed applications",
            read_count(snapshot, ScanArea::Applications, || {
                snapshot.applications().len()
            }),
            detail(snapshot, ScanArea::Applications, "Installed programs"),
        ),
        category(
            CategoryKind::Environment,
            "Environment variables",
            read_count(snapshot, ScanArea::Environment, variables),
            detail(snapshot, ScanArea::Environment, "Variables of this user"),
        ),
        // Said, so that its absence does not read as nothing to migrate.
        category(
            CategoryKind::DevTools,
            "Everything else",
            None,
            "Not scanned by this version: development tools, settings and user files".to_owned(),
        ),
    ]
}

/// The diagnostics checks, by title; the adapter only reports facts, so none passes.
const CHECKS: [&str; 5] = [
    "Operating system",
    "Processor",
    "Memory",
    "Graphics",
    "Disks",
];

/// What the checks read as once `findings` are in, and a warning for what could not be
/// read.
fn checks(findings: &Findings<DeviceCapabilities>) -> Vec<DiagnosticCheck> {
    let c = &findings.found;
    let os = match &c.os_build {
        Some(build) => format!("{}, build {build}.", c.os),
        None => format!("{}.", c.os),
    };
    let disks = volumes(c)
        .iter()
        .map(|v| format!("{} {} GB free of {} GB", v.label, v.free_gb(), v.size_gb))
        .collect::<Vec<_>>()
        .join(", ");
    let details = [
        os,
        or_unknown(c.cpu.clone()),
        or_unknown(c.memory_bytes.map(memory)),
        or_unknown(c.gpu.clone()),
        or_unknown(Some(disks).filter(|d| !d.is_empty())),
    ];
    let mut checks: Vec<_> = CHECKS
        .iter()
        .zip(details)
        .map(|(title, detail)| DiagnosticCheck {
            title: (*title).to_owned(),
            outcome: CheckOutcome::Note,
            detail,
        })
        .collect();
    if !findings.unreadable.is_empty() {
        checks.push(DiagnosticCheck {
            title: "Unreadable information".to_owned(),
            outcome: CheckOutcome::Warning,
            detail: findings.unreadable.join(", "),
        });
    }
    checks
}

fn or_unknown(value: Option<String>) -> String {
    value.unwrap_or_else(|| UNKNOWN.to_owned())
}

/// Installed memory to the nearest GB: firmware keeps some back from the total.
fn memory(bytes: u64) -> String {
    format!("{} GB", (bytes + (1 << 29)) >> 30)
}

fn volumes(capabilities: &DeviceCapabilities) -> Vec<Volume> {
    capabilities
        .disks
        .iter()
        .map(|d| Volume {
            label: d.name.clone(),
            kind: match d.kind {
                DiskKind::Ssd => "SSD",
                DiskKind::Hdd => "HDD",
                DiskKind::Unknown => UNKNOWN,
            }
            .to_owned(),
            size_gb: d.capacity_bytes >> 30,
            used_gb: d.used_bytes.min(d.capacity_bytes) >> 30,
        })
        .collect()
}

/// The details of a device whose capabilities are known.
fn details(stored: &RegisteredDevice) -> Option<DeviceDetails> {
    let c = stored.capabilities.as_ref()?;
    Some(DeviceDetails {
        id: stored.device.id.as_str().to_owned(),
        cpu: or_unknown(c.cpu.clone()),
        ram: or_unknown(c.memory_bytes.map(memory)),
        gpu: or_unknown(c.gpu.clone()),
        volumes: volumes(c),
        apps: None,
        pending_restart: UNKNOWN.to_owned(),
    })
}

/// What a remote device shows for the things that are only known once it is reached.
fn summary(stored: &RegisteredDevice) -> DeviceSummary {
    let device = &stored.device;
    let local = stored.address.is_none();
    let known = stored.capabilities.as_ref();
    // The system disk's: room on another disk does not help an installation.
    let free_bytes = known
        .and_then(|c| c.disks.iter().find(|d| d.system))
        .map(Disk::free_bytes);
    DeviceSummary {
        id: device.id.as_str().to_owned(),
        name: device.name.clone(),
        kind: DeviceKind::Desktop,
        role: match device.role {
            Role::Source => DeviceRole::Source,
            Role::Destination => DeviceRole::Destination,
            Role::Storage => DeviceRole::Storage,
        },
        address: stored
            .address
            .map_or_else(|| UNKNOWN.to_owned(), |a| a.to_string()),
        connection: match stored.connection {
            Some(kind) => CONNECTIONS
                .iter()
                .find(|(_, k)| *k == kind)
                .map_or(UNKNOWN, |(label, _)| label),
            None => "This PC",
        }
        .to_owned(),
        online: device.status == ConnectionStatus::Online,
        os: known.map_or_else(|| "Not read yet".to_owned(), |c| c.os.clone()),
        build: known
            .and_then(|c| c.os_build.clone())
            .unwrap_or_else(|| UNKNOWN.to_owned()),
        // Nothing runs on this computer; a device not reached could run one.
        agent: match known.and_then(|c| c.agent_version.as_deref()) {
            Some(version) => format!("v{version}"),
            None if local => "Not installed".to_owned(),
            None => UNKNOWN.to_owned(),
        },
        snapshot: "No snapshot yet".to_owned(),
        free_gb: free_bytes.map(|bytes| bytes >> 30),
        seen: if local { "Now" } else { UNKNOWN }.to_owned(),
        trusted: device.trust == TrustState::Trusted,
    }
}

fn no_scan() -> Scan {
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

fn empty_state() -> WorkspaceState {
    let unread = || Metric {
        samples: Vec::new(),
        max: 100.0,
    };
    let settings = Settings::default();
    WorkspaceState {
        jobs: Vec::new(),
        devices: Vec::new(),
        packages: Vec::new(),
        importable: Vec::new(),
        exports: Vec::new(),
        backups: Vec::new(),
        storage_capacity_mb: 0,
        backups_mb: 0,
        other_mb: 0,
        activity: Vec::new(),
        plugin_updates: Vec::new(),
        unread_notifications: 0,
        notifications: Vec::new(),
        do_not_disturb: false,
        plugins: Vec::new(),
        metrics: Metrics {
            cpu: unread(),
            ram: unread(),
            disk: unread(),
            network: unread(),
            ram_total_gb: 0,
            gpu_temperature_c: None,
        },
        agent: AgentSummary {
            running: false,
            version: String::new(),
            started: String::new(),
        },
        background_tasks: Vec::new(),
        destination: String::new(),
        diagnostics: Diagnostics {
            device: String::new(),
            status: RunStatus::Idle,
            completed: 0,
            checks: Vec::new(),
        },
        elevated: false,
        scan: no_scan(),
        validation: PackageValidation {
            status: RunStatus::Idle,
            completed: 0,
            checks: Vec::new(),
            destination: None,
        },
        items: Vec::new(),
        dependencies: Vec::new(),
        conflicts: Vec::new(),
        conflicts_destination: None,
        wizard_job: None,
        focus_job: String::new(),
        speed: 1,
        parallel_jobs: Settings::parallel_slots(&settings.parallel),
        selected_device: String::new(),
        settings,
        details: Vec::new(),
        discovery: JobRun::default(),
        found: Vec::new(),
        checkpoint_validation: JobRun::default(),
        verification: JobRun::default(),
        retried: Vec::new(),
        tick: 0,
    }
}

fn unavailable(what: &str) -> Notice {
    Notice {
        text: format!("{what} is not available yet."),
        kind: EventKind::Warn,
    }
}

impl Workspace for LocalWorkspace {
    fn state(&self) -> &WorkspaceState {
        &self.state
    }

    fn advance(&mut self, seconds: u64) -> Vec<Notice> {
        self.state.tick += seconds;
        self.collect();
        std::mem::take(&mut self.pending)
    }

    fn select_device(&mut self, id: &str) {
        if self.state.devices.iter().any(|d| d.id == id) {
            self.state.selected_device = id.to_owned();
        }
    }

    fn add_device(&mut self, entry: NewDevice) -> Result<Notice, NewDeviceError> {
        let role = match entry.role {
            DeviceRole::Source => Role::Source,
            DeviceRole::Destination => Role::Destination,
            DeviceRole::Storage => return Err(NewDeviceError::UnsupportedRole),
        };
        let Some((_, connection)) = CONNECTIONS.iter().find(|(l, _)| *l == entry.connection) else {
            return Err(NewDeviceError::NotSaved(format!(
                "unknown connection {:?}",
                entry.connection
            )));
        };
        let name = entry.name.trim().to_owned();
        let mut registry = self.registry.clone();
        registry
            .add_manual(ManualDevice {
                name: name.clone(),
                address: entry.address,
                connection: *connection,
                role,
            })
            .map_err(|e| {
                use super::device_registry::DeviceRegistryError as E;
                match e {
                    E::BlankName => NewDeviceError::BlankName,
                    E::InvalidAddress => NewDeviceError::InvalidAddress,
                    E::DuplicateAddress(_) => NewDeviceError::DuplicateAddress,
                    E::UnsupportedRole(_) => NewDeviceError::UnsupportedRole,
                    other => NewDeviceError::NotSaved(other.to_string()),
                }
            })?;
        self.commit(registry).map_err(NewDeviceError::NotSaved)?;
        Ok(Notice {
            text: format!("{name} added. It stays untrusted until it is paired."),
            kind: EventKind::Info,
        })
    }

    fn untrust_device(&mut self, id: &str) -> Option<Notice> {
        let id = DeviceId::new(id)?;
        let mut registry = self.registry.clone();
        let removed = registry
            .remove(&id)
            .map_err(|e| e.to_string())
            .and_then(|_| self.commit(registry));
        if removed.is_ok() && self.state.selected_device == id.as_str() {
            self.state.selected_device = self.registry.devices()[0].device.id.as_str().to_owned();
        }
        Some(match removed {
            Ok(()) => Notice {
                text: "Device removed from trusted devices.".to_owned(),
                kind: EventKind::Info,
            },
            Err(why) => Notice {
                text: format!("The device was not removed: {why}."),
                kind: EventKind::Err,
            },
        })
    }

    fn toggle_device(&mut self, _id: &str) -> Option<Notice> {
        Some(unavailable("Connecting to a device"))
    }

    fn pair_device(&mut self, _id: &str) -> Option<Notice> {
        Some(unavailable("Pairing"))
    }

    // There are no jobs, so these have nothing to act on.
    fn set_paused(&mut self, _job_id: &str, _paused: bool) -> Option<Notice> {
        None
    }

    fn interrupt_job(&mut self, _job_id: &str) -> Option<Notice> {
        None
    }

    fn cancel_job(&mut self, _job_id: &str) -> Option<Notice> {
        None
    }

    fn validate_checkpoint(&mut self, _id: &str) {}

    fn reset_checkpoint_validation(&mut self) {}

    fn verify_job(&mut self, _id: &str) {}

    fn start_queued(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn retry_job(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn move_queued(&mut self, _id: &str, _later: bool) {}

    fn retry_item(&mut self, _job: &str, _item: &str) -> Option<Notice> {
        None
    }

    fn resume_from(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn focus_job(&mut self, _id: &str) {}

    fn set_parallel(&mut self, jobs: u8) {
        self.state.set_parallel(jobs);
    }

    // Only simulated time has a speed.
    fn set_speed(&mut self, _speed: u32) {}

    // There are no packages.
    fn validate_package(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn delete_package(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn import_package(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn export_package(&mut self, _id: &str, _to: &str, _verify: bool) -> Option<Notice> {
        None
    }

    fn start_diagnostics(&mut self, device: &str) {
        if device != self.registry.devices()[0].device.id.as_str() {
            self.pending.push(Notice {
                text: "Diagnostics can only read this computer.".to_owned(),
                kind: EventKind::Warn,
            });
            return;
        }
        self.state.diagnostics = Diagnostics {
            device: device.to_owned(),
            status: RunStatus::Running,
            completed: 0,
            checks: CHECKS
                .iter()
                .map(|title| DiagnosticCheck {
                    title: (*title).to_owned(),
                    outcome: CheckOutcome::Note,
                    detail: String::new(),
                })
                .collect(),
        };
        self.diagnosing = Some(read(&self.adapter));
    }

    fn reset_diagnostics(&mut self) {
        self.diagnosing = None;
        self.state.diagnostics = Diagnostics {
            device: String::new(),
            status: RunStatus::Idle,
            completed: 0,
            checks: Vec::new(),
        };
    }

    // Discovery and validation have no backend here yet: they stay not run
    // (`ROADMAP.md` item 16).
    fn start_discovery(&mut self) {}

    fn ignore_found(&mut self, _id: &str) {}

    fn grant_elevation(&mut self) -> Notice {
        unavailable("Administrator access")
    }

    fn start_scan(&mut self, device: &str) {
        let local = self.registry.devices()[0].device.id.clone();
        if device != local.as_str() {
            self.pending.push(Notice {
                text: "Only this computer can be scanned.".to_owned(),
                kind: EventKind::Warn,
            });
            return;
        }
        self.state.scan = Scan {
            device: device.to_owned(),
            status: RunStatus::Running,
            ..no_scan()
        };
        self.scanning = Some(scan_on_thread(&self.adapter, local, self.snapshot.clone()));
    }

    fn reset_scan(&mut self) {
        self.scanning = None;
        self.state.scan = no_scan();
    }

    fn mark_source_changed(&mut self) {}

    fn revalidate_scan(&mut self) -> Notice {
        let local = self.state.devices[0].id.clone();
        self.start_scan(&local);
        Notice {
            text: "Scanning again\u{2026}".to_owned(),
            kind: EventKind::Info,
        }
    }

    // There are no scanned items, so no selection, dependencies or conflicts.
    fn toggle_item(&mut self, _id: &str) {}

    fn set_selected(&mut self, _ids: &[String], _on: bool) {}

    fn select_recommended(&mut self) -> Notice {
        unavailable("Scanning")
    }

    fn clear_selection(&mut self) {}

    fn set_dependency(&mut self, _id: &str, _decision: Decision) {}

    fn approve_dependencies(&mut self, _ids: &[String]) {}

    fn reset_dependencies(&mut self) {}

    fn set_conflict(&mut self, _id: &str, _choice: ConflictResolution, _to: Option<&str>) {}

    fn resolve_safest(&mut self, _destination: Option<&str>) {}

    fn reset_conflicts(&mut self) {}

    fn start_job(
        &mut self,
        _source: &str,
        _destination: &str,
        _transfer: &str,
    ) -> Result<Notice, StartBlocker> {
        Err(StartBlocker::Unavailable)
    }

    fn set_method(&mut self, _id: &str, _method: Option<Method>) {}

    fn apply_recommended_methods(&mut self) -> Notice {
        unavailable("Scanning")
    }

    fn start_validation(&mut self, _destination: Option<&str>) {}

    fn reset_validation(&mut self) {}

    // Preferences and notifications.
    fn set_do_not_disturb(&mut self, on: bool) {
        self.state.do_not_disturb = on;
    }

    fn set_setting(&mut self, setting: Setting, label: &str) -> bool {
        self.state.set_setting(setting, label)
    }

    fn set_flag(&mut self, flag: SettingFlag, on: bool) {
        self.state.settings.set_flag(flag, on);
    }

    fn set_store_path(&mut self, path: String) {
        self.state.settings.store_path = path;
    }

    fn reset_settings(&mut self) {
        self.state.reset_settings();
    }

    fn restore_settings(&mut self, settings: Settings) {
        self.state.restore_settings(settings);
    }

    fn set_notification_read(&mut self, id: &str, unread: bool) {
        self.state.set_notification_read(id, unread);
    }

    fn mark_all_notifications_read(&mut self) {
        self.state.mark_all_notifications_read();
    }

    fn toggle_notification_pin(&mut self, id: &str) {
        self.state.toggle_notification_pin(id);
    }

    fn delete_notification(&mut self, id: &str) {
        self.state.delete_notification(id);
    }

    fn apply_plugin_action(&mut self, _id: &str, _action: &PluginAction) -> Option<Notice> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::inventory::{
        ApplicationInfo, ComponentValue, EnvironmentComponent, Freshness,
    };
    use crate::platform::abstraction::PlatformCapability;
    use crate::platform::abstraction::fixture::FixtureAdapter;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// An adapter that reports nothing, as on an unsupported platform.
    fn open(folder: &Path) -> LocalWorkspace {
        open_with(folder, FixtureAdapter::default())
    }

    fn open_with(folder: &Path, adapter: FixtureAdapter) -> LocalWorkspace {
        LocalWorkspace::new("THIS-PC", DeviceStore::new(folder), Arc::new(adapter))
    }

    fn fixture() -> FixtureAdapter {
        let disk = Disk {
            name: "C:".to_owned(),
            kind: DiskKind::Ssd,
            capacity_bytes: 500 << 30,
            used_bytes: 200 << 30,
            system: true,
        };
        FixtureAdapter {
            diagnostics: Some(Findings {
                found: DeviceCapabilities {
                    os: "Windows 11 Pro".to_owned(),
                    os_build: Some("26100".to_owned()),
                    cpu: Some("Test CPU".to_owned()),
                    // 16 GB less what firmware holds back.
                    memory_bytes: Some((16 << 30) - (100 << 20)),
                    gpu: None,
                    disks: vec![disk],
                    agent_version: None,
                },
                unreadable: vec!["graphics adapter".to_owned()],
            }),
            ..FixtureAdapter::default()
        }
    }

    /// Advances until neither read is under way, and returns what was raised.
    fn settle(ws: &mut LocalWorkspace) -> Vec<Notice> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut raised = ws.advance(1);
        while ws.reading.is_some() || ws.diagnosing.is_some() || ws.scanning.is_some() {
            assert!(Instant::now() < deadline, "the read never ended");
            std::thread::yield_now();
            raised.extend(ws.advance(1));
        }
        raised
    }

    #[test]
    fn this_computer_is_read_in_the_background() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), fixture());
        assert_eq!(ws.state().devices[0].os, "Not read yet");
        assert!(settle(&mut ws).is_empty());
        let this = &ws.state().devices[0];
        assert_eq!(this.os, "Windows 11 Pro");
        assert_eq!(this.build, "26100");
        assert_eq!(this.free_gb, Some(300));
        let [details] = ws.state().details.as_slice() else {
            panic!("details: {:?}", ws.state().details);
        };
        assert_eq!(details.id, this.id);
        assert_eq!(
            (details.cpu.as_str(), details.ram.as_str()),
            ("Test CPU", "16 GB")
        );
        assert_eq!((details.gpu.as_str(), details.apps), ("\u{2014}", None));
        let [volume] = details.volumes.as_slice() else {
            panic!("volumes: {:?}", details.volumes);
        };
        assert_eq!((volume.size_gb, volume.used_gb), (500, 200));
        // Reading stores nothing.
        assert_eq!(fs::read_dir(dir.path()).expect("list").count(), 0);
    }

    #[test]
    fn a_computer_that_cannot_be_read_is_reported_and_stays_unknown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        let raised = settle(&mut ws);
        assert_eq!(raised.len(), 1);
        assert_eq!(raised[0].kind, EventKind::Err);
        assert_eq!(ws.state().devices[0].os, "Not read yet");
        assert!(ws.state().details.is_empty());
    }

    #[test]
    fn diagnostics_report_what_was_read_and_pass_nothing_unchecked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), fixture());
        settle(&mut ws);
        ws.start_diagnostics("local");
        let run = &ws.state().diagnostics;
        assert_eq!((run.status, run.completed), (RunStatus::Running, 0));
        assert_eq!(run.checks.len(), 5);
        settle(&mut ws);
        let run = &ws.state().diagnostics;
        assert_eq!((run.status, run.completed), (RunStatus::Done, 6));
        let summary = run.summary();
        assert_eq!((summary.passed, summary.warnings), (0, 1));
        let shown: Vec<_> = run.checks.iter().map(|c| c.detail.as_str()).collect();
        assert_eq!(
            shown,
            [
                "Windows 11 Pro, build 26100.",
                "Test CPU",
                "16 GB",
                "\u{2014}",
                "C: 300 GB free of 500 GB",
                "graphics adapter",
            ]
        );
    }

    #[test]
    fn a_run_that_was_reset_does_not_report() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), fixture());
        settle(&mut ws);
        ws.start_diagnostics("local");
        ws.reset_diagnostics();
        settle(&mut ws);
        // The reader may still be running: give its result time to arrive.
        std::thread::sleep(Duration::from_millis(50));
        ws.advance(1);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        assert!(ws.state().diagnostics.checks.is_empty());
    }

    #[test]
    fn diagnostics_that_cannot_run_are_not_shown_as_finished() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        settle(&mut ws);
        ws.start_diagnostics("local");
        assert_eq!(settle(&mut ws)[0].kind, EventKind::Err);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);

        ws.start_diagnostics("manual-1");
        assert_eq!(ws.advance(1)[0].kind, EventKind::Warn);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
    }

    fn entry(address: &str) -> NewDevice {
        NewDevice {
            name: " Laptop ".to_owned(),
            address: address.to_owned(),
            connection: "Wi-Fi".to_owned(),
            role: DeviceRole::Destination,
        }
    }

    #[test]
    fn a_new_installation_shows_only_this_computer_and_nothing_made_up() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ws = open(dir.path());
        let state = ws.state();
        let [this] = state.devices.as_slice() else {
            panic!("one device: {:?}", state.devices);
        };
        assert_eq!(this.name, "THIS-PC");
        assert_eq!(state.selected_device, this.id);
        assert!(this.online && this.trusted);
        assert_eq!(this.free_gb, None);
        assert!(state.jobs.is_empty() && state.packages.is_empty() && state.items.is_empty());
        assert!(state.notifications.is_empty() && state.metrics.cpu.samples.is_empty());
        // Looking writes nothing.
        assert_eq!(fs::read_dir(dir.path()).expect("list").count(), 0);
    }

    #[test]
    fn what_is_stored_about_a_device_is_shown_and_the_rest_is_unknown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        ws.add_device(entry("192.168.1.30")).expect("added");
        let remote = &ws.state().devices[1];
        assert_eq!(
            (remote.agent.as_str(), remote.build.as_str()),
            ("\u{2014}", "\u{2014}")
        );
        assert_eq!(remote.free_gb, None);

        let mut registry = ws.registry.clone();
        let id = DeviceId::new(remote.id.clone()).expect("id");
        let disk = |name: &str, used_bytes, system| Disk {
            name: name.to_owned(),
            kind: DiskKind::Ssd,
            capacity_bytes: 100 << 30,
            used_bytes,
            system,
        };
        let capabilities = DeviceCapabilities {
            os: "Windows 11 Pro".to_owned(),
            os_build: Some("26100".to_owned()),
            cpu: None,
            memory_bytes: None,
            gpu: None,
            disks: vec![disk("D:", 10 << 30, false), disk("C:", 90 << 30, true)],
            agent_version: Some("0.1.0".to_owned()),
        };
        registry
            .record_capabilities(&id, capabilities)
            .expect("recorded");
        ws.commit(registry).expect("stored");

        let ws = open(dir.path());
        let remote = &ws.state().devices[1];
        assert_eq!(remote.os, "Windows 11 Pro");
        assert_eq!(remote.build, "26100");
        assert_eq!(remote.agent, "v0.1.0");
        assert_eq!(remote.free_gb, Some(10), "the system disk's only");
        // Its details come from the same record; this computer has none unread.
        let [details] = ws.state().details.as_slice() else {
            panic!("details: {:?}", ws.state().details);
        };
        assert_eq!(details.id, remote.id);
        assert_eq!(details.volumes.len(), 2);
    }

    #[test]
    fn an_added_device_is_stored_untrusted_and_offline() {
        let dir = tempfile::tempdir().expect("tempdir");
        open(dir.path())
            .add_device(entry("192.168.1.30"))
            .expect("added");
        let ws = open(dir.path());
        let added = &ws.state().devices[1];
        assert_eq!(added.name, "Laptop");
        assert_eq!(added.address, "192.168.1.30");
        assert_eq!(added.connection, "Wi-Fi");
        assert_eq!(added.role, DeviceRole::Destination);
        assert!(!added.online && !added.trusted);
    }

    #[test]
    fn a_refused_entry_says_why_and_adds_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        ws.add_device(entry("192.168.1.30")).expect("added");
        assert_eq!(
            ws.add_device(entry("192.168.1.30")),
            Err(NewDeviceError::DuplicateAddress)
        );
        assert_eq!(
            ws.add_device(entry("127.0.0.1")),
            Err(NewDeviceError::InvalidAddress)
        );
        let storage = NewDevice {
            role: DeviceRole::Storage,
            ..entry("192.168.1.31")
        };
        assert_eq!(ws.add_device(storage), Err(NewDeviceError::UnsupportedRole));
        let unknown = NewDevice {
            connection: "Pigeon".to_owned(),
            ..entry("192.168.1.31")
        };
        assert!(matches!(
            ws.add_device(unknown),
            Err(NewDeviceError::NotSaved(_))
        ));
        assert_eq!(ws.state().devices.len(), 2);
    }

    #[test]
    fn removing_a_device_is_stored_and_this_computer_stays() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        ws.add_device(entry("192.168.1.30")).expect("added");
        let added = ws.state().devices[1].id.clone();
        let this = ws.state().devices[0].id.clone();
        ws.select_device(&added);
        let notice = ws.untrust_device(&added).expect("notice");
        assert_eq!(notice.kind, EventKind::Info);
        assert_eq!(ws.state().selected_device, this);
        assert_eq!(open(dir.path()).state().devices.len(), 1);
        let refused = ws.untrust_device(&this).expect("notice");
        assert_eq!(refused.kind, EventKind::Err);
        assert_eq!(ws.state().devices.len(), 1);
    }

    #[test]
    fn an_unreadable_device_file_is_reported_and_never_replaced() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = DeviceStore::new(dir.path()).path().to_owned();
        fs::write(&file, b"not json").expect("write");
        let mut ws = open(dir.path());
        assert_eq!(ws.state().unread_notifications, 1);
        assert_eq!(ws.state().notifications[0].priority, Priority::High);
        let raised = ws.advance(1);
        assert_eq!(raised.len(), 1);
        assert_eq!(raised[0].kind, EventKind::Err);
        assert!(ws.advance(1).is_empty(), "reported once");
        assert_eq!(ws.state().tick, 2);
        assert!(matches!(
            ws.add_device(entry("192.168.1.30")),
            Err(NewDeviceError::NotSaved(_))
        ));
        assert_eq!(ws.state().devices.len(), 1);
        assert_eq!(fs::read(&file).expect("read"), b"not json");
    }

    #[test]
    fn a_device_that_cannot_be_stored_is_not_shown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("later-a-file");
        let mut ws = open(&folder);
        fs::write(&folder, b"").expect("write");
        assert!(matches!(
            ws.add_device(entry("192.168.1.30")),
            Err(NewDeviceError::NotSaved(_))
        ));
        assert_eq!(ws.state().devices.len(), 1);
    }

    #[test]
    fn a_migration_cannot_be_started() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open(dir.path());
        assert_eq!(
            ws.start_job("local", "manual-1", "LAN"),
            Err(StartBlocker::Unavailable)
        );
        assert!(ws.state().jobs.is_empty());
    }

    fn scannable() -> FixtureAdapter {
        let app = |key: &str| ApplicationInfo {
            key: key.to_owned(),
            name: key.to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        };
        let variable = EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            key: "editor".to_owned(),
            name: "EDITOR".to_owned(),
            version: None,
            value: Some(ComponentValue::Text("s3cret-value".to_owned())),
            sensitive: true,
            freshness: Freshness::Current,
        };
        FixtureAdapter {
            applications: Some(Findings {
                found: vec![app("a"), app("b")],
                unreadable: vec!["one entry".to_owned()],
            }),
            environment: Some(Findings::complete(vec![variable])),
            ..fixture()
        }
    }

    fn rows(ws: &LocalWorkspace) -> Vec<(Option<u32>, &str)> {
        ws.state()
            .scan
            .categories
            .iter()
            .map(|c| (c.count, c.detail.as_str()))
            .collect()
    }

    #[test]
    fn a_scan_runs_in_the_background_and_counts_what_it_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        settle(&mut ws);
        assert_eq!(ws.state().details[0].apps, None);
        ws.start_scan("local");
        assert_eq!(ws.state().scan.status, RunStatus::Running);
        assert!(ws.state().scan.categories.is_empty());
        assert!(settle(&mut ws).is_empty());
        let scan = &ws.state().scan;
        assert_eq!((scan.status, scan.completed), (RunStatus::Done, 2));
        assert_eq!(scan.snapshot, "SNAP-1");
        // The fixture has no clock.
        assert_eq!(scan.taken, "\u{2014}");
        assert_eq!(
            rows(&ws)[..2],
            [
                (
                    Some(2),
                    "Installed programs. Entries that could not be read: 1"
                ),
                (Some(1), "Variables of this user"),
            ]
        );
        assert_eq!(rows(&ws)[2].0, None);
        assert_eq!(ws.state().details[0].apps, Some(2));
        assert_eq!(ws.state().devices[0].snapshot, "SNAP-1 \u{b7} \u{2014}");
        // No value reaches the view (`SECURITY.md` §15).
        assert!(!format!("{:?}", ws.state()).contains("s3cret"));

        // A later change to the devices keeps what the snapshot said.
        ws.add_device(entry("192.168.1.30")).expect("added");
        assert_eq!(ws.state().details[0].apps, Some(2));
    }

    /// The fixture, except that an area fails to read while its flag is set.
    #[derive(Clone)]
    struct Failing {
        inner: FixtureAdapter,
        applications: Arc<AtomicBool>,
        environment: Arc<AtomicBool>,
    }

    impl Failing {
        fn new() -> Self {
            Self {
                inner: scannable(),
                applications: Arc::default(),
                environment: Arc::default(),
            }
        }

        fn open(&self, folder: &Path) -> LocalWorkspace {
            let adapter = Arc::new(self.clone());
            let mut ws = LocalWorkspace::new("THIS-PC", DeviceStore::new(folder), adapter);
            settle(&mut ws);
            ws
        }
    }

    fn denied(capability: PlatformCapability) -> PlatformError {
        PlatformError::Failed {
            capability,
            message: "access denied".to_owned(),
        }
    }

    impl PlatformAdapter for Failing {
        fn supports(&self, capability: PlatformCapability) -> bool {
            self.inner.supports(capability)
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            if self.applications.load(Ordering::SeqCst) {
                return Err(denied(PlatformCapability::DiscoverApplications));
            }
            self.inner.discover_applications()
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            if self.environment.load(Ordering::SeqCst) {
                return Err(denied(PlatformCapability::InspectEnvironment));
            }
            self.inner.inspect_environment()
        }

        fn collect_system_diagnostics(
            &self,
        ) -> Result<Findings<DeviceCapabilities>, PlatformError> {
            self.inner.collect_system_diagnostics()
        }
    }

    fn scan(ws: &mut LocalWorkspace) -> Vec<Notice> {
        ws.start_scan("local");
        settle(ws)
    }

    #[test]
    fn an_area_that_cannot_be_read_has_no_count_and_says_why() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.environment.store(true, Ordering::SeqCst);
        let mut ws = adapter.open(dir.path());
        assert!(scan(&mut ws).is_empty());
        assert_eq!(ws.state().scan.completed, 1);
        let (count, detail) = rows(&ws)[1];
        assert_eq!(count, None);
        assert!(
            detail.starts_with("Could not be read: ") && detail.contains("access denied"),
            "{detail}"
        );
    }

    #[test]
    fn a_failed_rescan_does_not_show_the_earlier_count() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        assert_eq!(rows(&ws)[0].0, Some(2));
        adapter.applications.store(true, Ordering::SeqCst);
        assert!(scan(&mut ws).is_empty());
        assert_eq!(rows(&ws)[0].0, None);
        assert_eq!(ws.state().details[0].apps, None);
        assert_eq!(rows(&ws)[1].0, Some(1));
    }

    #[test]
    fn a_scan_that_read_nothing_is_not_shown_as_finished() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.applications.store(true, Ordering::SeqCst);
        adapter.environment.store(true, Ordering::SeqCst);
        let mut ws = adapter.open(dir.path());
        let raised = scan(&mut ws);
        assert_eq!(raised.len(), 1);
        assert_eq!(raised[0].kind, EventKind::Err);
        assert!(
            raised[0].text.contains("access denied"),
            "{}",
            raised[0].text
        );
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
        assert_eq!(ws.state().devices[0].snapshot, "No snapshot yet");

        // The next scan that reads something is the first.
        adapter.applications.store(false, Ordering::SeqCst);
        adapter.environment.store(false, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(ws.state().scan.snapshot, "SNAP-1");

        // Nor is a platform that supports neither.
        let mut ws = open_with(dir.path(), fixture());
        settle(&mut ws);
        assert_eq!(scan(&mut ws)[0].kind, EventKind::Err);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
    }

    #[test]
    fn a_scan_that_was_reset_does_not_report_and_other_devices_are_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        settle(&mut ws);
        ws.start_scan("local");
        ws.reset_scan();
        std::thread::sleep(Duration::from_millis(50));
        ws.advance(1);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
        assert_eq!(ws.state().devices[0].snapshot, "No snapshot yet");

        ws.start_scan("manual-1");
        assert_eq!(ws.advance(1)[0].kind, EventKind::Warn);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
    }

    #[test]
    fn a_scan_counts_only_for_the_device_it_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        ws.start_scan("local");
        settle(&mut ws);
        let scan = &ws.state().scan;
        assert_eq!(scan.of(Some("local")), *scan);
        let other = scan.of(Some("manual-1"));
        assert_eq!(other.status, RunStatus::Idle);
        assert!(other.categories.is_empty() && other.snapshot.is_empty());
    }
}
