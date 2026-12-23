//! The [`Workspace`] of real data (`ROADMAP.md` item 16): this computer, read through the
//! platform adapter on a worker thread, and the devices stored on it. It never falls back to sample data: what has not been read is shown as
//! unknown, and an action without a backend says so or does nothing.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;
use std::time::SystemTime;

use super::connection_monitor::FINGERPRINT_LEN;
use super::device_registry::{ConnectionKind, DeviceRegistry, ManualDevice, RegisteredDevice};
use super::device_store::DeviceStore;
use super::discovery_service::{DeviceScan, DiscoveryService, DiscoveryServiceError};
use super::workspace::{
    AgentSummary, CatalogItem, CategoryKind, CheckOutcome, ConflictResolution, DISCOVERY_STEPS,
    Decision, DeviceDetails, DeviceKind, DeviceRole, DeviceSummary, DiagnosticCheck, Diagnostics,
    EventKind, FoundDevice, JobRun, Method, Metric, Metrics, NewDevice, NewDeviceError, Notice,
    Notification, NotificationKind, PackageRequest, PackageSummary, PackageValidation,
    PairingRequest, PluginAction, Priority, RunStatus, Scan, ScanCategory, Setting, SettingFlag,
    Settings, StartBlocker, Support, TargetPage, Validation, ValidationCheck, ValidationOutcome,
    Volume, Workspace, WorkspaceState, format_size,
};
use crate::application::use_cases::plan_migration::{Selection, plan_migration};
use crate::application::use_cases::scan_device::{reread_snapshot, scan_snapshot};
use crate::domain::entities::backup::{BackupLocation, BackupPolicy};
use crate::domain::entities::configuration::{Configuration, Left, Skipped};
use crate::domain::entities::device::DestinationBlocker;
use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole as Role, TrustState};
use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
use crate::domain::entities::inventory::{ComponentKind, Freshness};
use crate::domain::entities::migration_candidate::{AreaGap, area_gap};
use crate::domain::entities::migration_item::{ItemId, MethodChoice};
use crate::domain::entities::migration_item::{MigrationMethod, SupportLevel};
use crate::domain::entities::migration_plan::MigrationPlan;
use crate::domain::entities::migration_plan::PlanBlocker;
use crate::domain::entities::package_manifest::PackageLimits;
use crate::domain::entities::scan_snapshot::{Findings, ProblemScope, ScanArea, ScanSnapshot};
use crate::domain::errors::MigrationItemError;
use crate::infrastructure::networking::discovery::FoundDevice as Announcement;
use crate::infrastructure::networking::pairing_session::{
    PAIRING_PORT, PAIRING_TIMEOUT, PairingListener, PairingOffer, pair_as_client, readable,
};
use crate::infrastructure::networking::presence::{PRESENCE_PORT, PRESENCE_TIMEOUT, Responder};
use crate::infrastructure::networking::secure_channel::server_config;
use crate::infrastructure::security::device_identity::DeviceIdentity;
use crate::infrastructure::security::identity_store::IdentityStore;
use crate::infrastructure::security::package_crypto::Passphrase;
use crate::migration::packages::{PackageBuildError, build_package};
use crate::migration::packages::{
    PackageContents, PackageWriteError, WrittenPackage, read_package, write_into_store,
};
use crate::migration::packages::{
    PackageReadError, StoredPackage, check_stored, copy_package, delete_package, list_packages,
};
use crate::migration::strategies::offered_items;
use crate::platform::abstraction::{PlatformAdapter, PlatformError};

const UNKNOWN: &str = "—";
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// The connection choices of Add device, as the page words them.
const CONNECTIONS: [(&str, ConnectionKind); 4] = [
    ("LAN", ConnectionKind::Lan),
    ("Wi-Fi", ConnectionKind::WiFi),
    ("Direct", ConnectionKind::Direct),
    ("Network Drive", ConnectionKind::NetworkDrive),
];

/// What a read of this computer returns.
type Read = Result<Findings<DeviceCapabilities>, PlatformError>;

/// A package being copied out of the store. The result is `None` when the user
/// cancels, and holds the copy's folder or why there is none.
struct Export {
    id: String,
    name: String,
    result: Receiver<Option<Result<PathBuf, String>>>,
}

/// A package being checked on a thread of its own.
struct Check {
    id: String,
    name: String,
    result: Receiver<Result<usize, PackageReadError>>,
}

pub struct LocalWorkspace {
    adapter: Arc<dyn PlatformAdapter>,
    /// The read of this computer under way, and the diagnostics run. Dropping one
    /// drops its result, so a run that was reset cannot report.
    reading: Option<Receiver<Read>>,
    diagnosing: Option<Receiver<Read>>,
    /// The source scan under way, and the last one's snapshot of this computer, which
    /// the next one refreshes.
    /// The scan under way, and whether it reads every area again.
    scanning: Option<(Receiver<ScanSnapshot>, bool)>,
    /// The user cleared the scan cache and no scan has read everything since.
    reread: bool,
    snapshot: Option<ScanSnapshot>,
    /// What the pages call the last snapshot: its number here and when it was taken.
    scans: u32,
    taken: String,
    /// The package being written for the validation run, and the one it wrote. Each is
    /// removed from the store on a reset, a new run, or closing (Q-023).
    writing: Option<Receiver<Result<Written, String>>>,
    written: Option<Written>,
    /// The network scan, started on the first use so that nothing touches the network
    /// before the user asks.
    discovery: Option<Box<dyn DeviceScan>>,
    /// The name the user was last told this computer is announced under.
    announced_as: String,
    /// A host was ignored this session, so an empty result may only be missing it.
    ignored_hosts: bool,
    /// Where pairing attempts are taken while this computer may be found, and what
    /// takes them.
    listen_on: SocketAddr,
    listener: Option<PairingListener>,
    /// Where paired devices ask whether this computer is here, while it may be found,
    /// and what answers them: with the devices it answers, which are fixed at its start.
    presence_on: SocketAddr,
    presence: Option<(Responder, Vec<DeviceId>)>,
    /// This installation's identity, once something has needed it.
    identity: Option<Arc<DeviceIdentity>>,
    /// The offer `state.pairing_request` shows, with the discovered host it was asked
    /// of; `None` when the other computer asked.
    offer: Option<(PairingOffer, Option<String>)>,
    /// The session the user started, and where each host of the last scan answers.
    pairing: Option<Pairing>,
    announced_at: HashMap<String, SocketAddr>,
    state: WorkspaceState,
    registry: DeviceRegistry,
    store: DeviceStore,
    /// Why the stored devices could not be read. While set, nothing is saved: a save
    /// would replace the file, and the devices in it, with the ones shown.
    unreadable: Option<String>,
    /// The store may hold other packages than the ones listed.
    library_stale: bool,
    /// Each writer thread holds a clone, also after its run was abandoned.
    writers: Arc<()>,
    listing: Option<Receiver<Result<Vec<StoredPackage>, PackageReadError>>>,
    checking: Option<Check>,
    exporting: Option<Export>,
    /// The name of the package imported, or why none was; `None` when the user
    /// cancels.
    importing: Option<Receiver<Option<Result<String, String>>>>,
    /// Raised by the next [`Workspace::advance`].
    pending: Vec<Notice>,
}

impl LocalWorkspace {
    /// This computer is named as `adapter` names it. What it is made of is read in the
    /// background and shown by a later [`Workspace::advance`].
    pub fn new(store: DeviceStore, adapter: Arc<dyn PlatformAdapter>) -> Self {
        let local_name = local_name(adapter.computer_name());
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
            reread: false,
            snapshot: None,
            discovery: None,
            announced_as: String::new(),
            ignored_hosts: false,
            listen_on: SocketAddr::from((Ipv4Addr::UNSPECIFIED, PAIRING_PORT)),
            listener: None,
            presence_on: SocketAddr::from((Ipv4Addr::UNSPECIFIED, PRESENCE_PORT)),
            presence: None,
            identity: None,
            offer: None,
            pairing: None,
            announced_at: HashMap::new(),
            scans: 0,
            taken: String::new(),
            writing: None,
            written: None,
            library_stale: true,
            writers: Arc::new(()),
            listing: None,
            checking: None,
            exporting: None,
            importing: None,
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
            if details.apps.is_some() {
                details.software = snapshot
                    .applications()
                    .iter()
                    .map(|a| a.item_id().as_str().to_owned())
                    .collect();
            }
        }
    }

    /// Takes in a finished scan of this computer.
    fn collect_scan(&mut self) {
        let Some((receiver, all)) = &self.scanning else {
            return;
        };
        let all = *all;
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
        // The areas with methods to offer. With neither read it is not a finished
        // scan: it would read as one that found nothing to migrate.
        let offers = |c: &ScanCategory| {
            matches!(
                c.kind,
                CategoryKind::Applications | CategoryKind::Environment
            )
        };
        if !categories.iter().any(|c| offers(c) && c.count.is_some()) {
            let why: Vec<_> = categories
                .iter()
                .filter(|c| offers(c))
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
        // Cleared while this one ran, the request is for the next.
        self.reread &= !all;
        self.show_items(&snapshot);
        self.snapshot = Some(snapshot);
        self.show_devices();
    }

    /// Moves a running network scan on, and takes in its result once it has finished.
    fn collect_discovery(&mut self, seconds: u64) {
        if self.state.discovery.status != RunStatus::Running {
            return;
        }
        let Some(result) = self.discovery.as_mut().and_then(|scan| scan.finished()) else {
            // The last step is the result's: time alone does not finish a scan.
            let step = usize::try_from(seconds).unwrap_or(usize::MAX);
            let done = self.state.discovery.completed.saturating_add(step);
            self.state.discovery.completed = done.min(DISCOVERY_STEPS - 1);
            return;
        };
        match result {
            Ok(found) => {
                self.state.found_nothing = found.is_empty() && !self.ignored_hosts;
                self.announced_at = found
                    .iter()
                    .map(|h| (h.instance.clone(), SocketAddr::new(h.address, h.port)))
                    .collect();
                self.state.found = found.into_iter().map(announced).collect();
                self.state.discovery.status = RunStatus::Done;
                self.state.discovery.completed = DISCOVERY_STEPS;
            }
            Err(e) => {
                self.state.discovery = JobRun::default();
                self.pending.push(scan_failed(&e));
            }
        }
    }

    /// Offers what `snapshot` found, keeping the choices already made for what is
    /// still there.
    fn show_items(&mut self, snapshot: &ScanSnapshot) {
        self.reset_validation();
        let mut items = match items(snapshot) {
            Ok(items) => items,
            Err(e) => {
                self.pending.push(Notice {
                    text: format!("The scanned items could not be listed: {e}."),
                    kind: EventKind::Err,
                });
                // Not a list of what is gone: the error says all there is to say.
                self.state.items.clear();
                return;
            }
        };
        for item in &mut items {
            if let Some(old) = self.state.items.iter().find(|i| i.id == item.id) {
                // A choice made while the item was recommended does not stand once it
                // no longer is, such as a variable that now looks like a secret.
                if old.recommended.is_some() && item.recommended.is_none() {
                    continue;
                }
                item.selected = old.selected && !item.locked();
                item.method = old
                    .method
                    .filter(|m| item.selected && item.methods.contains(m));
            }
        }
        // What was chosen and no longer is: confirming the rest would migrate less
        // than the user chose.
        let dropped = self
            .state
            .items
            .iter()
            .filter(|old| old.selected)
            .filter(|old| !items.iter().any(|i| i.id == old.id && i.selected))
            .count();
        if dropped > 0 {
            self.pending.push(Notice {
                text: format!(
                    "No longer selected after the scan: {dropped}. Not found again, or no \
                     longer recommended. Review the selection."
                ),
                kind: EventKind::Warn,
            });
        }
        self.state.items = items;
    }

    fn validation_checks(
        &self,
        destination: Option<&str>,
        include_secrets: bool,
        backup: Option<&BackupPolicy>,
    ) -> (
        Vec<ValidationCheck>,
        Option<(PackageContents, MigrationPlan)>,
    ) {
        use ValidationOutcome::{Failed, Passed, Warning};
        let fail = |title, detail: &str| (vec![check(title, Failed, detail.to_owned())], None);
        let registered = |id: &str| DeviceId::new(id).and_then(|id| self.registry.get(&id));
        let Some(destination) = destination.and_then(registered) else {
            return fail(CONTENTS, "Choose a destination.");
        };
        // This computer is the registry's first device.
        let (Some(source), Some(snapshot), RunStatus::Done) = (
            self.registry.devices().first(),
            &self.snapshot,
            self.state.scan.status,
        ) else {
            return fail(CONTENTS, "Scan this computer first.");
        };
        let selection: Vec<_> = self
            .state
            .items
            .iter()
            .filter(|i| i.selected)
            .filter_map(|i| {
                Some(Selection {
                    id: ItemId::new(i.id.as_str())?,
                    choice: i.method.map(choice),
                })
            })
            .collect();
        if selection
            .iter()
            .all(|s| s.choice == Some(MethodChoice::Skip))
        {
            return fail(CONTENTS, "Nothing is selected to package.");
        }
        let plan = offered_items(snapshot)
            .map_err(|e| e.to_string())
            .and_then(|offered| {
                let (source, destination) = (source.device.clone(), destination.device.clone());
                plan_migration(source, destination, &offered, &selection).map_err(|e| e.to_string())
            });
        // Secrets need both the run's authorization and the app-wide permission.
        let allowed = self.state.settings.export_secrets;
        let plan = plan.map(|mut plan| {
            plan.include_secrets = include_secrets && allowed;
            if let Some(backup) = backup {
                plan.backup = backup.clone();
            }
            plan
        });
        let plan = match plan {
            Ok(plan) => plan,
            Err(why) => return fail(CONTENTS, &why),
        };
        // Refused here, not when the restore reaches its first overwrite.
        if plan.backup.before_overwrite && plan.backup.location != BackupLocation::Destination {
            return fail(
                CONTENTS,
                "Backups can only be kept on the destination PC for now. Choose it on Backup \
                 Configuration.",
            );
        }
        let devices = device_check(&plan.blockers(snapshot));
        let package = match build_package(&plan, snapshot) {
            Ok(package) => package,
            Err(e) => {
                let why = self.build_problem(&e, include_secrets);
                return (vec![check(CONTENTS, Failed, why), devices], None);
            }
        };
        let bytes: u64 = package.manifest.entries.iter().map(|e| e.size).sum();
        let secrets = match package
            .manifest
            .entries
            .iter()
            .filter(|e| e.encrypted)
            .count()
        {
            0 => String::new(),
            n => format!(" Secrets included, to be encrypted: {n}."),
        };
        let free_gb = self
            .state
            .devices
            .iter()
            .find(|d| d.id == destination.device.id.as_str())
            .and_then(|d| d.free_gb);
        let checks = vec![
            check(
                CONTENTS,
                Passed,
                format!(
                    "Items: {}. Files to package: {}. Manual steps are a checklist only.{secrets}",
                    package.manifest.items.len(),
                    package.manifest.entries.len()
                ),
            ),
            devices,
            space_check(free_gb, bytes.div_ceil(1 << 20)),
            check(PACKAGE_FILE, Warning, "Writing the package.".to_owned()),
            check(
                "Destination compatibility",
                Warning,
                "Not checked: this version does not compare the destination.".to_owned(),
            ),
        ];
        (checks, Some((package, plan)))
    }

    /// Why the package could not be built, naming the items.
    fn build_problem(&self, error: &PackageBuildError, include_secrets: bool) -> String {
        let name = |id: &ItemId| {
            let item = self.state.items.iter().find(|i| i.id == id.as_str());
            item.map_or(id.as_str(), |i| i.name.as_str()).to_owned()
        };
        match error {
            PackageBuildError::Snapshot(blockers) => {
                let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
                for blocker in blockers {
                    let (reason, id) = match blocker {
                        PlanBlocker::Freshness(id, _) => {
                            ("Kept from an earlier scan, so scan again or deselect", id)
                        }
                        PlanBlocker::SecretNotAuthorized(id) if include_secrets => (
                            "May hold a secret, and \"Allow exporting secrets\" is off in \
                             Settings, so turn it on or deselect",
                            id,
                        ),
                        PlanBlocker::SecretNotAuthorized(id) => (
                            "May hold a secret, and private keys and saved credentials are \
                             not included in this package, so include them or deselect",
                            id,
                        ),
                        PlanBlocker::NotInSnapshot(id) => ("Not found by the last scan", id),
                        other => return format!("The plan cannot be packaged: {other:?}."),
                    };
                    match groups.iter_mut().find(|g| g.0 == reason) {
                        Some(group) => group.1.push(name(id)),
                        None => groups.push((reason, vec![name(id)])),
                    }
                }
                groups
                    .iter()
                    .map(|(reason, names)| format!("{reason}: {}.", some_of(names)))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            PackageBuildError::NoMethod(id) => format!("{}: no method is chosen.", name(id)),
            PackageBuildError::UnsupportedMethod(id) => {
                format!("{}: its method cannot be packaged yet.", name(id))
            }
            PackageBuildError::IncompleteRead(id) => format!(
                "{}: part of it could not be read, so it cannot be copied. Scan again, or \
                 skip it.",
                name(id)
            ),
            PackageBuildError::UnsupportedValue(id) => {
                format!(
                    "{}: its value is not text and cannot be packaged.",
                    name(id)
                )
            }
        }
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
        self.collect_package();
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

    /// Starts writing `contents`, or says why it cannot be written.
    fn write(
        &mut self,
        contents: PackageContents,
        plan: MigrationPlan,
        package: PackageRequest<'_>,
    ) -> Result<(), String> {
        let settings = &self.state.settings;
        if settings.store_path.trim().is_empty() {
            return Err("Choose a package store in Settings > Storage first.".to_owned());
        }
        if !settings.store_path_ok() {
            return Err("The package store in Settings > Storage is not a full path.".to_owned());
        }
        if package.name.is_empty() {
            return Err("The package has no name.".to_owned());
        }
        let passphrase = if contents.manifest.entries.iter().any(|e| e.encrypted) {
            let passphrase = Passphrase::new(package.passphrase.to_owned());
            Some(passphrase.map_err(|e| format!("The secrets cannot be encrypted: {e}."))?)
        } else {
            None
        };
        let store = PathBuf::from(settings.store_path.trim());
        let name = package.name.to_owned();
        let (send, receive) = mpsc::channel();
        let writer = Arc::clone(&self.writers);
        std::thread::spawn(move || {
            // Nobody listening drops the package, which removes it.
            let _ = send.send(write_checked(
                &store,
                &name,
                &contents,
                plan,
                passphrase.as_ref(),
            ));
            // Held until what `send` handed back has removed its folder.
            drop(writer);
        });
        self.writing = Some(receive);
        Ok(())
    }

    fn collect_package(&mut self) {
        let Some(receive) = &self.writing else {
            return;
        };
        let result = match receive.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The writer stopped.".to_owned()),
        };
        self.writing = None;
        let (outcome, detail) = match result {
            Ok(written) => {
                let detail = written.describe();
                self.written = Some(written);
                self.state.validation.written = true;
                (ValidationOutcome::Passed, detail)
            }
            Err(why) => (ValidationOutcome::Failed, why),
        };
        let run = &mut self.state.validation;
        set_package_check(&mut run.checks, outcome, detail);
        run.status = RunStatus::Done;
        run.completed = run.checks.len();
    }

    /// What was listed belongs to another store.
    fn forget_library(&mut self) {
        self.listing = None;
        self.checking = None;
        self.state.packages.clear();
        self.library_stale = true;
    }

    fn store_dir(&self) -> Option<&Path> {
        let path = &self.state.settings.store_path;
        (!path.is_empty()).then(|| Path::new(path))
    }

    /// Whether a package folder may be half there: a run is being written, or an
    /// abandoned one has not removed its folder yet.
    fn is_writing(&self) -> bool {
        self.writing.is_some() || Arc::strong_count(&self.writers) > 1
    }

    /// Lists the store again when it may have changed. Not while a package is being
    /// written: half of one would be listed as damaged.
    fn collect_library(&mut self) {
        self.collect_check();
        if let Some(receive) = &self.listing {
            match receive.try_recv() {
                Ok(found) => {
                    self.listing = None;
                    match found {
                        _ if self.is_writing() => self.library_stale = true,
                        Ok(found) => self.show_packages(found),
                        Err(why) => self.pending.push(Notice {
                            text: format!("The packages could not be listed: {why}."),
                            kind: EventKind::Err,
                        }),
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.listing = None,
            }
        }
        if !self.library_stale || self.is_writing() {
            return;
        }
        self.library_stale = false;
        let Some(store) = self.store_dir().map(Path::to_path_buf) else {
            return;
        };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            // The receiver is gone when the store was changed meanwhile.
            let _ = send.send(list_packages(&store));
        });
        self.listing = Some(receive);
    }

    /// The store's packages, without the one the current validation run still owns.
    fn show_packages(&mut self, found: Vec<StoredPackage>) {
        let run = self.written.as_ref().map(Written::location);
        let listed: Vec<_> = found
            .into_iter()
            .filter(|p| run.as_deref() != Some(p.dir.display().to_string().as_str()))
            .map(|p| self.summary(p))
            .collect();
        self.state.packages = listed;
    }

    fn summary(&self, package: StoredPackage) -> PackageSummary {
        let stem = package.folder.rsplit_once('.').map_or("", |(stem, _)| stem);
        let time = package
            .modified
            .and_then(|at| self.adapter.local_time(at).ok());
        let created = time.map_or_else(
            || UNKNOWN.to_owned(),
            |t| {
                let month = MONTHS.get(usize::from(t.month).wrapping_sub(1));
                format!(
                    "{} {} {} {:02}:{:02}",
                    t.day,
                    month.unwrap_or(&UNKNOWN),
                    t.year,
                    t.hour,
                    t.minute
                )
            },
        );
        let (items, size_mb, validation, hash) = match package.contents {
            Ok((items, bytes)) => (
                u32::try_from(items).unwrap_or(u32::MAX),
                bytes.div_ceil(1 << 20),
                Validation::Unverified,
                UNKNOWN.to_owned(),
            ),
            Err(why) => (0, 0, Validation::Failed, format!("Damaged: {why}.")),
        };
        let mut summary = PackageSummary {
            name: readable(stem).unwrap_or_else(|| "Unnamed".to_owned()),
            id: package.folder,
            // The manifest does not say which computer made the package.
            source: "Not recorded".to_owned(),
            size_mb,
            created,
            items,
            validation,
            compatibility: "Not checked".to_owned(),
            location: readable(&package.dir.display().to_string()).unwrap_or_default(),
            hash,
        };
        // A check holds while the folder is the one that was checked.
        let checked = self.state.packages.iter().find(|old| {
            old.id == summary.id && old.created == summary.created && old.size_mb == size_mb
        });
        if let Some(old) = checked
            && summary.validation == Validation::Unverified
        {
            summary.validation = old.validation;
            summary.hash.clone_from(&old.hash);
        }
        summary
    }

    fn collect_import(&mut self) {
        let Some(importing) = &self.importing else {
            return;
        };
        let result = match importing.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Some(Err("the copy stopped".to_owned())),
        };
        self.importing = None;
        let (text, kind) = match result {
            None => return,
            Some(Ok(name)) => (
                format!("{name} imported. It is Unverified until validated."),
                EventKind::Info,
            ),
            Some(Err(why)) => (
                format!("The package could not be imported: {why}."),
                EventKind::Err,
            ),
        };
        self.library_stale = true;
        self.pending.push(Notice { text, kind });
    }

    /// One folder dialog at a time.
    fn busy_with_a_folder(&self) -> Option<Notice> {
        (self.exporting.is_some() || self.importing.is_some()).then(|| Notice {
            text: "Another export or import is still open.".to_owned(),
            kind: EventKind::Warn,
        })
    }

    fn collect_export(&mut self) {
        let Some(export) = &self.exporting else {
            return;
        };
        let result = match export.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Some(Err("the copy stopped".to_owned())),
        };
        let Some(Export { name, .. }) = self.exporting.take() else {
            return;
        };
        self.library_stale |= result.is_some();
        let (text, kind) = match result {
            None => return,
            Some(Ok(dir)) => {
                let at = readable(&dir.display().to_string()).unwrap_or_default();
                (format!("{name} exported to {at}."), EventKind::Info)
            }
            Some(Err(why)) => (
                format!("{name} could not be exported: {why}."),
                EventKind::Err,
            ),
        };
        self.pending.push(Notice { text, kind });
    }

    fn collect_check(&mut self) {
        let Some(check) = &self.checking else {
            return;
        };
        let result = match check.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.checking = None;
                return;
            }
        };
        let Some(Check { id, name, .. }) = self.checking.take() else {
            return;
        };
        let (validation, hash, text, kind) = match result {
            Ok(0) => (
                Validation::Valid,
                "Every file matches its hash".to_owned(),
                format!("{name} passed the integrity check."),
                EventKind::Info,
            ),
            Ok(encrypted) => (
                Validation::Unverified,
                format!("{encrypted} encrypted file(s) not checked"),
                format!(
                    "{name}: the unencrypted files match, but {encrypted} encrypted file(s) \
                     were not checked, because this page does not ask for the passphrase."
                ),
                EventKind::Warn,
            ),
            Err(why) => (
                Validation::Failed,
                format!("Damaged: {why}."),
                format!("{name} failed the integrity check: {why}."),
                EventKind::Err,
            ),
        };
        if let Some(package) = self.state.packages.iter_mut().find(|p| p.id == id) {
            package.validation = validation;
            package.hash = hash;
        }
        self.pending.push(Notice { text, kind });
    }

    /// The validated run for `destination`: its plan and its package's full path. A
    /// run whose checks failed is given too, so a job's start checks everything
    /// first. The run stays; `hand_over` ends it once the job is saved.
    #[cfg_attr(not(test), expect(dead_code, reason = "start_job calls it"))]
    fn validated(&self, destination: &str) -> Option<(MigrationPlan, String)> {
        let written = self.written.as_ref()?;
        (written.plan.destination.id.as_str() == destination)
            .then(|| (written.plan.clone(), written.location()))
    }

    /// The saved job owns the package at `location` now: the run ends and the folder
    /// stays on the disk. `false` when the run does not hold that package.
    #[cfg_attr(not(test), expect(dead_code, reason = "start_job calls it"))]
    fn hand_over(&mut self, location: &str) -> bool {
        let Some(mut written) = self.written.take_if(|w| w.location() == location) else {
            return false;
        };
        // Dropping it no longer removes the folder.
        written.package = None;
        self.state.validation = no_validation();
        self.library_stale = true;
        true
    }

    /// Removes the package of the run that ended. One still being written removes itself.
    fn discard_package(&mut self) {
        self.writing = None;
        // What could not be removed is listed with the other packages.
        self.library_stale = true;
        if let Some(mut written) = self.written.take()
            && let at = written.location()
            && let Err(why) = written.remove()
        {
            self.pending.push(Notice {
                text: format!("The unused package at {at} could not be removed: {why}."),
                kind: EventKind::Err,
            });
        }
    }

    /// This installation's identity, kept beside the stored devices and made on first
    /// use.
    fn identity(&mut self, name: &str) -> Result<Arc<DeviceIdentity>, String> {
        if let Some(identity) = &self.identity {
            return Ok(identity.clone());
        }
        let folder = self
            .store
            .path()
            .parent()
            .ok_or("there is no data folder")?;
        let identity = IdentityStore::new(folder)
            .and_then(|mut store| store.load_or_create(name))
            .map_err(|e| e.to_string())?
            // Stored with the name the PC had when the identity was made.
            .named(name);
        Ok(self.identity.insert(Arc::new(identity)).clone())
    }

    /// The paired devices: trusted, and known by their certificate's fingerprint.
    fn paired(&self) -> Vec<DeviceId> {
        let paired = |d: &&RegisteredDevice| {
            let id = d.device.id.as_str();
            d.device.trust == TrustState::Trusted
                && id.len() == FINGERPRINT_LEN
                && id.bytes().all(|b| b.is_ascii_hexdigit())
        };
        // The first device is this computer.
        let remote = self.registry.devices().iter().skip(1);
        remote.filter(paired).map(|d| d.device.id.clone()).collect()
    }

    /// Answers the paired devices, and nobody else, in place of any earlier answering.
    fn answer_presence(&mut self) -> Result<(), String> {
        // The earlier one holds the port.
        self.presence = None;
        let name = self.registry.devices()[0].device.name.clone();
        let identity = self.identity(&name)?;
        let paired = self.paired();
        let config = server_config(&identity, &paired).map_err(|e| e.to_string())?;
        let socket = TcpListener::bind(self.presence_on).map_err(|e| e.to_string())?;
        let responder = Responder::start(socket, Arc::new(config), PRESENCE_TIMEOUT)
            .map_err(|e| e.to_string())?;
        self.presence = Some((responder, paired));
        Ok(())
    }

    /// Starts taking pairing attempts.
    fn listen(&mut self, name: &str) -> Result<(), String> {
        let identity = self.identity(name)?;
        let socket = TcpListener::bind(self.listen_on).map_err(|e| e.to_string())?;
        let listener =
            PairingListener::start(socket, identity, PAIRING_TIMEOUT).map_err(|e| e.to_string())?;
        self.listener = Some(listener);
        Ok(())
    }

    /// Shows the next offer: the answer to the user's own Pair device before anyone
    /// else's request. A request that arrives while another is shown or being made is
    /// dropped: it would be stale by the time the user came to it.
    fn collect_pairing(&mut self) {
        let incoming = self.listener.as_ref().and_then(PairingListener::next_offer);
        if self.state.pairing_request.is_some() {
            return;
        }
        let (offer, host) = match &self.pairing {
            None => match incoming {
                Some(offer) => (offer, None),
                None => return,
            },
            Some(pairing) => {
                let result = match pairing.result.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Err("the session stopped".to_owned()),
                };
                let (host, name) = (pairing.host.clone(), pairing.name.clone());
                self.pairing = None;
                match result {
                    Ok(offer) => (offer, Some(host)),
                    Err(why) => {
                        self.pending.push(unpaired(&name, &why));
                        return;
                    }
                }
            }
        };
        self.state.pairing_request = Some(PairingRequest {
            name: offer.peer_name.clone(),
            address: offer.peer_address.to_string(),
            code: offer.code.display_form(),
            incoming: host.is_none(),
        });
        self.offer = Some((offer, host));
    }

    /// The network service, started on first use.
    /// Says so when the network has given this computer's announcement another name:
    /// that is the one the other PC's user has to look for.
    fn collect_rename(&mut self) {
        if !self.state.discoverable {
            return;
        }
        let Some(now) = self.discovery.as_mut().and_then(|scan| scan.announced_as()) else {
            return;
        };
        if now == self.announced_as {
            return;
        }
        let name = &self.registry.devices()[0].device.name;
        // Made from network text: shown cleaned.
        let shown = readable(&now).unwrap_or_else(|| "Unnamed".to_owned());
        self.pending.push(Notice {
            text: format!(
                "Another device already uses the name {name}, so this PC is announced as \
                 {shown}."
            ),
            kind: EventKind::Warn,
        });
        self.announced_as = now;
    }

    fn network(&mut self) -> Result<&mut Box<dyn DeviceScan>, DiscoveryServiceError> {
        Ok(match &mut self.discovery {
            Some(scan) => scan,
            none => none.insert(Box::new(DiscoveryService::new()?)),
        })
    }

    /// Stores `registry`, then shows it. Nothing changes if it cannot be stored.
    fn commit(&mut self, registry: DeviceRegistry) -> Result<(), String> {
        if self.unreadable.is_some() {
            return Err("the stored devices could not be read".to_owned());
        }
        self.store.save(&registry).map_err(|e| e.to_string())?;
        self.registry = registry;
        self.show_devices();
        if self.presence.as_ref().is_some_and(|p| p.1 != self.paired())
            && let Err(why) = self.answer_presence()
        {
            self.pending.push(Notice {
                text: format!("Paired devices cannot see that this PC is online: {why}."),
                kind: EventKind::Err,
            });
        }
        Ok(())
    }
}

/// Closing while a package is being written waits for it: the writer's thread would end
/// with the process and leave the folder behind.
impl Drop for LocalWorkspace {
    fn drop(&mut self) {
        if let Some(writing) = self.writing.take() {
            // The package received is dropped here, which removes it.
            let _ = writing.recv();
        }
    }
}

/// A session the user started with a discovered host.
struct Pairing {
    host: String,
    name: String,
    result: Receiver<Result<PairingOffer, String>>,
}

fn unpaired(name: &str, why: &str) -> Notice {
    Notice {
        text: format!("Could not pair with {name}: {why}."),
        kind: EventKind::Err,
    }
}

const PACKAGE_FILE: &str = "Package file, hashes and encryption";

fn set_package_check(checks: &mut [ValidationCheck], outcome: ValidationOutcome, detail: String) {
    if let Some(found) = checks.iter_mut().find(|c| c.title == PACKAGE_FILE) {
        *found = check(PACKAGE_FILE, outcome, detail);
    }
}

/// A written package that is removed with its holder.
struct Written {
    package: Option<WrittenPackage>,
    /// What the package was built from: a job takes this, never a plan built again.
    plan: MigrationPlan,
    files: usize,
    encrypted: usize,
}

impl Written {
    fn remove(&mut self) -> Result<(), PackageWriteError> {
        if let Some(package) = &self.package {
            // Kept when this fails, so that dropping tries once more.
            package.remove()?;
            self.package = None;
        }
        Ok(())
    }

    fn location(&self) -> String {
        let dir = self.package.as_ref().map(|p| p.dir().display().to_string());
        dir.unwrap_or_default()
    }

    fn describe(&self) -> String {
        format!(
            "Written as one uncompressed folder and read back: {}. Files matching their \
             hashes: {}. Encrypted: {}; the others are not.",
            self.location(),
            self.files,
            self.encrypted
        )
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        // Closing has no one left to tell.
        let _ = self.remove();
    }
}

/// Copies the package the user picked into `store`, read back, and names it.
fn import_into(store: &Path, from: &Path) -> Result<String, String> {
    let name = from
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("package");
    std::fs::create_dir_all(store).map_err(|e| format!("the store cannot be made: {e}"))?;
    let real = |path: &Path| path.canonicalize().ok();
    if from.parent().and_then(real) == real(store) {
        return Err("it is in the store already".to_owned());
    }
    copy_package(from, store, name, true).map_err(|e| e.to_string())?;
    Ok(readable(name).unwrap_or_else(|| "Unnamed".to_owned()))
}

/// Writes the package, then reads it back: the run passes what is on the disk, not what
/// was meant to be written.
fn write_checked(
    store: &Path,
    name: &str,
    contents: &PackageContents,
    plan: MigrationPlan,
    passphrase: Option<&Passphrase>,
) -> Result<Written, String> {
    let package = write_into_store(store, name, contents, passphrase)
        .map_err(|e| format!("The package could not be written: {e}."))?;
    let written = Written {
        package: Some(package.clone()),
        plan,
        files: contents.files.len(),
        encrypted: contents
            .manifest
            .entries
            .iter()
            .filter(|e| e.encrypted)
            .count(),
    };
    let sizes = contents.manifest.entries.iter().map(|e| e.size);
    let limits = PackageLimits {
        max_entries: contents.manifest.entries.len(),
        max_entry_size: sizes.clone().max().unwrap_or(0),
        max_total_size: sizes.sum(),
    };
    let read = read_package(package.dir(), &limits, passphrase)
        .map_err(|e| format!("The written package could not be read back: {e}."))?;
    if read != *contents {
        return Err("The written package differs from what was to be written.".to_owned());
    }
    Ok(written)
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

/// The findings of `snapshot` as the pages list them, with the methods the strategy
/// registry offers. Nothing is selected, and no method is chosen.
fn items(snapshot: &ScanSnapshot) -> Result<Vec<CatalogItem>, MigrationItemError> {
    // The registry offers one item per finding, in this order.
    let applications = snapshot.applications().iter().map(|a| {
        (
            "Applications",
            a.version.clone(),
            a.publisher.clone(),
            a.size_bytes.map(|bytes| bytes.div_ceil(1 << 20)),
            a.freshness,
        )
    });
    let components = snapshot.environment().iter().map(|c| {
        let category = match c.kind {
            ComponentKind::EnvironmentVariable => "Environment variables",
            ComponentKind::Runtime => "Runtimes",
            ComponentKind::PackageManager => "Package managers",
        };
        (category, c.version.clone(), None, None, c.freshness)
    });
    let configuration = snapshot
        .configuration()
        .filter(|(found, _)| found.has_settings())
        .map(|(_, freshness)| ("Development tools", None, None, None, freshness));
    Ok(offered_items(snapshot)?
        .iter()
        .zip(applications.chain(components).chain(configuration))
        .map(
            |(item, (category, version, publisher, size_mb, freshness))| CatalogItem {
                id: item.id().as_str().to_owned(),
                name: item.name().to_owned(),
                version: or_unknown(version),
                category: category.to_owned(),
                size_mb,
                publisher: or_unknown(publisher),
                support: match item.support() {
                    SupportLevel::Full => Support::Full,
                    SupportLevel::Partial => Support::Partial,
                    SupportLevel::Unsupported => Support::None,
                },
                methods: item.methods().iter().copied().filter_map(method).collect(),
                recommended: item.recommended().and_then(method),
                note: match freshness {
                    Freshness::Current => item.note().to_owned(),
                    Freshness::Unverified => format!(
                        "From an earlier scan: it could not be read again. {}",
                        item.note()
                    ),
                    Freshness::Stale => format!(
                        "The source changed after this was read: scan again. {}",
                        item.note()
                    ),
                },
                risk: None,
                selected: false,
                method: None,
            },
        )
        .collect())
}

/// A strategy's method as the pages name it. The registry offers no other ones yet.
fn method(method: MigrationMethod) -> Option<Method> {
    match method {
        MigrationMethod::FileBased => Some(Method::Copy),
        MigrationMethod::ConfigurationExportImport => Some(Method::Export),
        MigrationMethod::ApplicationSpecific => Some(Method::Dump),
        MigrationMethod::ReinstallWithConfiguration => Some(Method::Reinstall),
        MigrationMethod::Manual => Some(Method::Guided),
        MigrationMethod::PackageBased
        | MigrationMethod::DependencyReconstruction
        | MigrationMethod::PluginProvided => None,
    }
}

fn scan_failed(error: &DiscoveryServiceError) -> Notice {
    Notice {
        text: format!("The network could not be scanned: {error}."),
        kind: EventKind::Err,
    }
}

fn announced_label(name: &str) -> &str {
    // An mDNS label holds 63 bytes (RFC 6763 4.1.1); pairing sends the whole name.
    &name[..name.floor_char_boundary(63)]
}

/// What this computer is called: the OS's name without control or direction
/// characters, or words that name no other machine when there is none.
fn local_name(found: Option<String>) -> String {
    found
        .as_deref()
        .and_then(readable)
        .unwrap_or_else(|| "This PC".to_owned())
}

/// A host as it announced itself: a name and an address, neither of them checked
/// (`SECURITY.md` §5.2).
fn announced(host: Announcement) -> FoundDevice {
    FoundDevice {
        id: host.instance.clone(),
        // Unverified network text: shown cleaned, and left out by its raw name.
        name: readable(&host.instance).unwrap_or_else(|| "Unnamed".to_owned()),
        os: UNKNOWN.to_owned(),
        connection: "Local network".to_owned(),
        address: host.address.to_string(),
        agent: UNKNOWN.to_owned(),
        compatible: None,
    }
}

/// The first validation check's title.
const CONTENTS: &str = "Package contents";

fn check(title: &str, outcome: ValidationOutcome, detail: String) -> ValidationCheck {
    ValidationCheck {
        title: title.to_owned(),
        outcome,
        detail,
    }
}

fn no_validation() -> PackageValidation {
    PackageValidation {
        status: RunStatus::Idle,
        completed: 0,
        checks: Vec::new(),
        destination: None,
        written: false,
    }
}

/// The first few of `names`, and how many more there are.
fn some_of(names: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Whether a job between these devices may be created, by the plan's own rules.
fn device_check(blockers: &[PlanBlocker]) -> ValidationCheck {
    let why: Vec<_> = blockers
        .iter()
        .filter_map(|blocker| match blocker {
            PlanBlocker::SameDevice => Some("this computer cannot be its own destination"),
            PlanBlocker::SourceNotASource
            | PlanBlocker::SourceOffline
            | PlanBlocker::SourceNotTrusted => Some("this computer is not ready as the source"),
            PlanBlocker::Destination(DestinationBlocker::NotADestination) => {
                Some("it is not set up as a destination")
            }
            PlanBlocker::Destination(DestinationBlocker::Offline) => Some("it is offline"),
            PlanBlocker::Destination(DestinationBlocker::NotTrusted) => Some("it is not paired"),
            _ => None,
        })
        .collect();
    let (outcome, detail) = if why.is_empty() {
        (ValidationOutcome::Passed, "Paired and online.".to_owned())
    } else {
        let detail = format!("A migration cannot start: {}.", why.join("; "));
        (ValidationOutcome::Failed, detail)
    };
    check("Destination device", outcome, detail)
}

/// Whether the package fits. Free space is known in whole GB, rounded down, so a
/// package that only just does not fit that figure may still fit the disk.
fn space_check(free_gb: Option<u64>, need_mb: u64) -> ValidationCheck {
    use ValidationOutcome::{Failed, Passed, Warning};
    let need = format_size(need_mb);
    let (outcome, detail) = match free_gb {
        None => (
            Warning,
            "Not checked: the destination's free space is not known.".to_owned(),
        ),
        Some(free) if need_mb <= free.saturating_mul(1024) => {
            (Passed, format!("{free} GB free. The package needs {need}."))
        }
        Some(free) if need_mb < free.saturating_add(1).saturating_mul(1024) => (
            Warning,
            format!(
                "Less than {} GB free. The package needs {need}: it may not fit.",
                free + 1
            ),
        ),
        Some(free) => (Failed, format!("{free} GB free. The package needs {need}.")),
    };
    check("Destination free space", outcome, detail)
}

/// The method the pages show, as the plan takes it: [`method`] the other way.
fn choice(method: Method) -> MethodChoice {
    MethodChoice::Migrate(match method {
        Method::Copy => MigrationMethod::FileBased,
        Method::Export => MigrationMethod::ConfigurationExportImport,
        Method::Dump => MigrationMethod::ApplicationSpecific,
        Method::Reinstall => MigrationMethod::ReinstallWithConfiguration,
        Method::Guided => MigrationMethod::Manual,
        Method::Skip => return MethodChoice::Skip,
    })
}

/// Scans this computer on a thread of its own.
fn scan_on_thread(
    adapter: &Arc<dyn PlatformAdapter>,
    device: DeviceId,
    previous: Option<ScanSnapshot>,
    all: bool,
) -> Receiver<ScanSnapshot> {
    let (send, receive) = mpsc::channel();
    let adapter = Arc::clone(adapter);
    std::thread::spawn(move || {
        let scan = if all { reread_snapshot } else { scan_snapshot };
        let _ = send.send(scan(adapter.as_ref(), device, previous.as_ref()));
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
    match area_gap(snapshot, area) {
        // What an earlier scan found is not what is there now.
        Some(AreaGap::Unsupported | AreaGap::Failed) => None,
        Some(AreaGap::Incomplete) | None => Some(found),
    }
}

/// What a category's row says under its title: what was read, and what is missing.
fn detail(snapshot: &ScanSnapshot, area: ScanArea, read: &str) -> String {
    match area_gap(snapshot, area) {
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
        category(
            CategoryKind::DevTools,
            "Development tools and runtimes",
            read_count(snapshot, ScanArea::Configuration, || {
                snapshot.configuration().map_or(0, |(c, _)| c.files.len())
            }),
            detail(
                snapshot,
                ScanArea::Configuration,
                &git_settings(snapshot.configuration().map(|(c, _)| c)),
            ),
        ),
        // Said, so that its absence does not read as nothing to migrate.
        category(
            CategoryKind::UserFolders,
            "Everything else",
            None,
            "Not scanned by this version: other development tools, settings and user files"
                .to_owned(),
        ),
    ]
}

/// Entries left out that a row names; the rest are counted.
const NAMED_LEFT_OUT: usize = 3;

/// Characters of a left-out path that a row shows.
const SHOWN_PATH: usize = 60;

/// What the tools row says: which tool was read, what may hold a secret, what was left
/// out and why, and what would make Git read other files. The names are the source's
/// own text, so they are cleaned before they are shown.
fn git_settings(found: Option<&Configuration>) -> String {
    let mut parts = vec!["Git user settings only".to_owned()];
    let Some(found) = found else {
        return parts.remove(0);
    };
    let secret = found.files.iter().filter(|f| f.sensitive).count();
    if secret > 0 {
        parts.push(format!("Files that may hold a secret: {secret}"));
    }
    if !found.redirected.is_empty() {
        parts.push(format!(
            "Set on this computer, so Git may use other files: {}",
            found.redirected.join(", ")
        ));
    }
    if !found.skipped.is_empty() {
        // What the user may have expected to move is named first.
        let mut left: Vec<&Skipped> = found.skipped.iter().collect();
        left.sort_by_key(|s| matches!(s.why, Left::Credentials | Left::NotListed));
        let mut named: Vec<String> = left
            .into_iter()
            .take(NAMED_LEFT_OUT)
            .map(|skipped| {
                let path = readable(&skipped.path).map_or_else(
                    || UNKNOWN.to_owned(),
                    |path| match path.char_indices().nth(SHOWN_PATH) {
                        Some((end, _)) => format!("{}…", &path[..end]),
                        None => path,
                    },
                );
                format!("{path} ({})", left_out(skipped.why))
            })
            .collect();
        let more = found.skipped.len().saturating_sub(NAMED_LEFT_OUT);
        if more > 0 {
            named.push(format!("{more} more"));
        }
        parts.push(format!("Not collected: {}", named.join(", ")));
    }
    parts.join(". ")
}

fn left_out(why: Left) -> &'static str {
    match why {
        Left::Credentials => "credential store, never opened",
        Left::NotListed => "not a settings file",
        Left::OutsideFolder => "included from elsewhere",
        Left::Link => "a link",
        Left::TooLarge => "too large",
        Left::Unreadable => "could not be read",
        Left::Missing => "included but not there",
        Left::TooManyIncludes => "too many includes",
    }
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
        software: Vec::new(),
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
    // No folder is written to until the user names one; the sample's is made up.
    let settings = Settings {
        store_path: String::new(),
        ..Settings::default()
    };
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
        validation: no_validation(),
        items: Vec::new(),
        dependencies: Vec::new(),
        simulated: false,
        dependencies_checked: false,
        conflicts: Vec::new(),
        conflicts_checked: false,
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
        found_nothing: false,
        discoverable: false,
        pairing_request: None,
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
        self.collect_discovery(seconds);
        self.collect_pairing();
        self.collect_rename();
        self.collect_library();
        self.collect_export();
        self.collect_import();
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
        // The run may be for the device being removed.
        self.reset_validation();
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

    fn start_pairing(&mut self, id: &str) -> Option<Notice> {
        // One at a time: the running session or the shown request is finished first.
        if let Some(running) = &self.pairing {
            return Some(Notice {
                text: format!("Still connecting to {}.", running.name),
                kind: EventKind::Info,
            });
        }
        // The request covers the page, so there is no button to have pressed.
        if self.state.pairing_request.is_some() {
            return None;
        }
        let address = *self.announced_at.get(id)?;
        let name = self.state.found.iter().find(|f| f.id == id)?.name.clone();
        let local = self.registry.devices()[0].device.name.clone();
        let identity = match self.identity(&local) {
            Ok(identity) => identity,
            Err(why) => return Some(unpaired(&name, &why)),
        };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let result = pair_as_client(address, &identity).map_err(|e| e.to_string());
            // Nobody listens once the workspace is closed.
            let _ = send.send(result);
        });
        self.pairing = Some(Pairing {
            host: id.to_owned(),
            name: name.clone(),
            result: receive,
        });
        Some(Notice {
            text: format!("Connecting to {name}\u{2026}"),
            kind: EventKind::Info,
        })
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
    fn validate_package(&mut self, id: &str) -> Option<Notice> {
        let package = self.state.packages.iter().find(|p| p.id == id)?;
        if self.checking.is_some() {
            return Some(Notice {
                text: "Another package is still being checked.".to_owned(),
                kind: EventKind::Warn,
            });
        }
        let (name, dir) = (package.name.clone(), self.store_dir()?.join(id));
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            // Nobody waits any more when the store was changed meanwhile.
            let _ = send.send(check_stored(&dir));
        });
        self.checking = Some(Check {
            id: id.to_owned(),
            name,
            result: receive,
        });
        None
    }

    fn delete_package(&mut self, id: &str) -> Option<Notice> {
        let at = self.state.packages.iter().position(|p| p.id == id)?;
        let store = self.store_dir()?.to_path_buf();
        let name = self.state.packages[at].name.clone();
        let location = self.state.packages[at].location.clone();
        if self.exporting.as_ref().is_some_and(|e| e.id == id) {
            return Some(Notice {
                text: format!("{name} is being exported, so it is not deleted."),
                kind: EventKind::Warn,
            });
        }
        let (text, kind) = match delete_package(&store, id) {
            Ok(true) => (
                format!("{name} deleted from the package store."),
                EventKind::Info,
            ),
            Ok(false) => (
                format!(
                    "{name} deleted, but files MigrateX did not write are still in {location}."
                ),
                EventKind::Warn,
            ),
            Err(why) => (
                format!("{name} could not be deleted: {why}."),
                EventKind::Err,
            ),
        };
        if kind != EventKind::Err {
            self.state.packages.remove(at);
            // Its result would report on a package that is gone.
            self.checking.take_if(|check| check.id == id);
        }
        self.library_stale = true;
        Some(Notice { text, kind })
    }

    fn import_package(&mut self, _id: &str) -> Option<Notice> {
        None
    }

    fn choose_import(&mut self) -> Option<Notice> {
        if let Some(busy) = self.busy_with_a_folder() {
            return Some(busy);
        }
        let Some(store) = self.store_dir().map(Path::to_path_buf) else {
            return Some(Notice {
                text: "Choose a package store in Settings first.".to_owned(),
                kind: EventKind::Warn,
            });
        };
        let adapter = Arc::clone(&self.adapter);
        // Upgraded once the user has picked: an open dialog holds no listing back.
        let writers = Arc::downgrade(&self.writers);
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let title = "Choose a .mxpkg folder to import";
            let result = match adapter.choose_folder(title) {
                Ok(None) => None,
                Ok(Some(from)) => {
                    let _writing = writers.upgrade();
                    Some(import_into(&store, &from))
                }
                Err(why) => Some(Err(why.to_string())),
            };
            // Nobody waits any more when the app is closing.
            let _ = send.send(result);
        });
        self.importing = Some(receive);
        None
    }

    /// Asks for a folder and copies the package there. The only target of a real
    /// workspace is a folder the user picks, so `to` says nothing.
    fn export_package(&mut self, id: &str, _to: &str, verify: bool) -> Option<Notice> {
        let package = self.state.packages.iter().find(|p| p.id == id)?;
        if let Some(busy) = self.busy_with_a_folder() {
            return Some(busy);
        }
        let name = package.name.clone();
        let from = self.store_dir()?.join(id);
        let stem = id.rsplit_once('.').map_or(id, |(stem, _)| stem).to_owned();
        let adapter = Arc::clone(&self.adapter);
        // The folder picked may be the store, where half a copy must not be listed.
        let writers = Arc::downgrade(&self.writers);
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let title = "Choose a folder for the exported package";
            let result = match adapter.choose_folder(title) {
                Ok(None) => None,
                Ok(Some(into)) => {
                    let _writing = writers.upgrade();
                    Some(copy_package(&from, &into, &stem, verify).map_err(|e| e.to_string()))
                }
                Err(why) => Some(Err(why.to_string())),
            };
            // Nobody waits any more when the app is closing.
            let _ = send.send(result);
        });
        self.exporting = Some(Export {
            id: id.to_owned(),
            name,
            result: receive,
        });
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

    fn start_discovery(&mut self) {
        if self.state.discovery.status == RunStatus::Running {
            return;
        }
        let started = self.network().and_then(|scan| {
            let timeout = Duration::from_secs(DISCOVERY_STEPS as u64);
            scan.start(timeout)
        });
        match started {
            Ok(()) => {
                self.state.found.clear();
                self.state.found_nothing = false;
                self.state.discovery.status = RunStatus::Running;
                self.state.discovery.completed = 0;
            }
            Err(e) => self.pending.push(scan_failed(&e)),
        }
    }

    fn set_discoverable(&mut self, on: bool) -> Option<Notice> {
        if self.state.discoverable == on {
            return None;
        }
        let name = self.registry.devices()[0].device.name.clone();
        let label = announced_label(&name).to_owned();
        // Listening first: what is announced must be there to connect to.
        let done = match on {
            true => self.listen(&name).and_then(|()| self.answer_presence()),
            false => Ok(()),
        }
        .and_then(|()| {
            self.network()
                .and_then(|scan| scan.announce(on.then_some(label.as_str())))
                .map_err(|e| e.to_string())
        });
        if done.is_err() || !on {
            self.listener = None;
            self.presence = None;
            // A request the other computer made ends with the listener.
            if matches!(self.offer, Some((_, None))) {
                self.offer = None;
                self.state.pairing_request = None;
            }
        }
        match done {
            Ok(()) => {
                self.state.discoverable = on;
                self.announced_as = label.clone();
                Some(Notice {
                    text: match on {
                        true => format!(
                            "{label} is announced on the local network and takes pairing \
                             requests."
                        ),
                        false => format!("{label} is no longer announced."),
                    },
                    kind: EventKind::Info,
                })
            }
            Err(e) => Some(Notice {
                text: format!("This PC could not be announced: {e}."),
                kind: EventKind::Err,
            }),
        }
    }

    fn answer_pairing(&mut self, matches: bool) -> Option<Notice> {
        self.state.pairing_request = None;
        let (offer, host) = self.offer.take()?;
        let name = offer.peer_name;
        if !matches {
            return Some(Notice {
                text: format!("{name} was not paired."),
                kind: EventKind::Info,
            });
        }
        let address = match offer.peer_address {
            IpAddr::V4(address) => Some(address),
            IpAddr::V6(_) => None,
        };
        let mut registry = self.registry.clone();
        // The user pairs from the source toward the destination they found: the one
        // asked is the destination, the one asking the source.
        let role = match host {
            Some(_) => Role::Destination,
            None => Role::Source,
        };
        let stored = registry
            .pair(offer.peer_id, &name, address, role)
            .map_err(|e| e.to_string())
            .and_then(|()| self.commit(registry));
        // A device entered by hand may have just become the paired one.
        if !self
            .state
            .devices
            .iter()
            .any(|d| d.id == self.state.selected_device)
        {
            self.state.selected_device = self.registry.devices()[0].device.id.as_str().to_owned();
        }
        if stored.is_ok()
            && let Some(host) = host
        {
            self.state.found.retain(|f| f.id != host);
        }
        Some(match stored {
            Ok(()) => Notice {
                text: format!("{name} is paired."),
                kind: EventKind::Ok,
            },
            Err(why) => Notice {
                text: format!("{name} could not be paired: {why}."),
                kind: EventKind::Err,
            },
        })
    }

    fn ignore_found(&mut self, id: &str) {
        if let Some(scan) = &mut self.discovery {
            scan.ignore(id);
            self.ignored_hosts = true;
        }
        self.state.found.retain(|f| f.id != id);
    }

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
        // The run was made from the earlier scan.
        self.reset_validation();
        self.state.scan = Scan {
            device: device.to_owned(),
            status: RunStatus::Running,
            ..no_scan()
        };
        let all = self.reread;
        let previous = self.snapshot.clone();
        self.scanning = Some((scan_on_thread(&self.adapter, local, previous, all), all));
    }

    fn reset_scan(&mut self) {
        self.reset_validation();
        self.scanning = None;
        self.state.scan = no_scan();
    }

    fn clear_scan_cache(&mut self) {
        self.reread = true;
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

    // Item selection. There are no dependencies or conflicts to work out yet.
    fn toggle_item(&mut self, id: &str) {
        self.reset_validation();
        self.state.toggle_item(id);
    }

    fn set_selected(&mut self, ids: &[String], on: bool) {
        self.reset_validation();
        self.state.set_selected(ids, on);
    }

    /// Selects what has a recommended method. A value that may hold a secret has none
    /// (`SECURITY.md` §7.2), nor has an application only reinstalled by hand.
    fn select_recommended(&mut self) -> Notice {
        self.reset_validation();
        for item in &mut self.state.items {
            if item.recommended.is_some() && !item.locked() {
                item.selected = true;
            }
        }
        Notice {
            text: "Items with a recommended method selected. Secrets and applications \
                   stay unselected."
                .to_owned(),
            kind: EventKind::Info,
        }
    }

    fn clear_selection(&mut self) {
        self.reset_validation();
        self.state.clear_selection();
    }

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
        // To start: `validated`, save the job with its package, then `hand_over`.
        Err(StartBlocker::Unavailable)
    }

    fn set_method(&mut self, id: &str, method: Option<Method>) {
        self.reset_validation();
        self.state.set_method(id, method);
    }

    fn apply_recommended_methods(&mut self) -> Notice {
        self.reset_validation();
        self.state.apply_recommended_methods();
        Notice {
            text: "Recommended methods applied to unset items. Review each row before \
                   continuing."
                .to_owned(),
            kind: EventKind::Info,
        }
    }

    /// Builds the package, then writes it to the store and reads it back on a thread of
    /// its own (Q-023). What a package file cannot show is a warning, not a pass.
    fn start_validation(&mut self, destination: Option<&str>, package: PackageRequest<'_>) {
        // The earlier run's package goes first, so this one can take its name.
        self.reset_validation();
        let (mut checks, contents) =
            self.validation_checks(destination, package.include_secrets, package.backup);
        let mut writing = None;
        if let Some((contents, plan)) = contents {
            match self.write(contents, plan, package) {
                Ok(()) => writing = checks.iter().position(|c| c.title == PACKAGE_FILE),
                Err(why) => set_package_check(&mut checks, ValidationOutcome::Failed, why),
            }
        }
        self.state.validation = PackageValidation {
            status: match writing {
                Some(_) => RunStatus::Running,
                None => RunStatus::Done,
            },
            completed: writing.unwrap_or(checks.len()),
            checks,
            destination: destination.map(str::to_owned),
            written: false,
        };
    }

    fn reset_validation(&mut self) {
        self.discard_package();
        self.state.validation = no_validation();
    }

    // Preferences and notifications.
    fn set_do_not_disturb(&mut self, on: bool) {
        self.state.do_not_disturb = on;
    }

    fn set_setting(&mut self, setting: Setting, label: &str) -> bool {
        self.state.set_setting(setting, label)
    }

    fn set_flag(&mut self, flag: SettingFlag, on: bool) {
        // The run was made under the old permission.
        if flag == SettingFlag::ExportSecrets {
            self.reset_validation();
        }
        self.state.settings.set_flag(flag, on);
    }

    fn set_store_path(&mut self, path: String) {
        // The run's package is in the old store.
        self.reset_validation();
        self.state.settings.store_path = path;
        self.forget_library();
    }

    fn reset_settings(&mut self) {
        self.reset_validation();
        self.state.reset_settings();
        // Nor is the sample's folder a default to return to.
        self.state.settings.store_path.clear();
        self.forget_library();
    }

    fn restore_settings(&mut self, settings: Settings) {
        self.reset_validation();
        self.state.restore_settings(settings);
        self.forget_library();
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
    use crate::application::services::workspace::start_blocker;
    use crate::domain::entities::configuration::ConfigFile;
    use crate::domain::entities::configuration::GIT_ITEM_NAME;
    use crate::domain::entities::inventory::{
        ApplicationInfo, ComponentValue, EnvironmentComponent,
    };
    use crate::domain::entities::package_manifest::{
        EntryPath, ManifestEntry, PackageManifest, SUPPORTED_FORMAT_VERSION, Sha256Digest,
    };
    use crate::domain::entities::scan_snapshot::Fingerprint;
    use crate::infrastructure::networking::discovery::Discovery;
    use crate::infrastructure::networking::presence::probe;
    use crate::infrastructure::networking::secure_channel::client_config;
    use crate::infrastructure::security::pairing::PairingCode;
    use crate::migration::packages::{PackageContents, PackageFile, write_into_store};
    use crate::platform::abstraction::PlatformCapability;
    use crate::platform::abstraction::UserProfile;
    use crate::platform::abstraction::fixture::FixtureAdapter;
    use sha2::{Digest, Sha256};
    use std::fs;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// An adapter that reports nothing, as on an unsupported platform.
    fn open(folder: &Path) -> LocalWorkspace {
        open_with(folder, FixtureAdapter::default())
    }

    /// Ticks until the store is listed and no check is running.
    fn settle_store(ws: &mut LocalWorkspace) -> Vec<String> {
        let mut said = Vec::new();
        for _ in 0..1000 {
            said.extend(ws.advance(0).into_iter().map(|n| n.text));
            if !ws.library_stale
                && ws.listing.is_none()
                && ws.checking.is_none()
                && ws.exporting.is_none()
                && ws.importing.is_none()
            {
                return said;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the store was not listed");
    }

    /// A package of one plain file, as an earlier run would have left it.
    fn stored(store: &Path, name: &str, encrypted: bool) -> PathBuf {
        let path = EntryPath::new("environments/0.json").expect("path");
        let digest = Sha256Digest::from_bytes(Sha256::digest(b"plain").into());
        let entry = ManifestEntry {
            path: path.clone(),
            size: 5,
            sha256: digest,
            item: ItemId::new("var:a").expect("item"),
            encrypted,
        };
        let contents = PackageContents {
            manifest: PackageManifest {
                format_version: SUPPORTED_FORMAT_VERSION,
                items: vec![entry.item.clone()],
                entries: vec![entry],
            },
            files: vec![PackageFile {
                path,
                bytes: b"plain".to_vec(),
            }],
        };
        let secret = Passphrase::new("correct horse battery".to_owned()).expect("passphrase");
        let written = write_into_store(store, name, &contents, Some(&secret)).expect("write");
        written.dir().to_path_buf()
    }

    fn open_with(folder: &Path, adapter: FixtureAdapter) -> LocalWorkspace {
        let store = DeviceStore::new(folder);
        in_folder(folder, LocalWorkspace::new(store, Arc::new(adapter)))
    }

    /// Keeps the packages of a test in its own folder, never in the default store.
    fn in_folder(folder: &Path, mut ws: LocalWorkspace) -> LocalWorkspace {
        // A loopback port of its own: no test listens on the network.
        ws.listen_on = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        ws.presence_on = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        ws.state.settings.store_path = folder.join("packages").display().to_string();
        ws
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

    #[test]
    fn the_tools_row_names_what_git_settings_were_left_and_why() {
        assert_eq!(git_settings(None), "Git user settings only");
        assert_eq!(
            git_settings(Some(&Configuration::default())),
            "Git user settings only"
        );
        let skipped = |path: &str, why| Skipped {
            path: path.to_owned(),
            why,
        };
        let file = |name: &str, sensitive| ConfigFile {
            path: EntryPath::new(name).expect("path"),
            bytes: b"s3cret".to_vec(),
            sensitive,
        };
        let found = Configuration {
            files: vec![file("a", true), file("b", false)],
            skipped: vec![
                skipped("one\u{202e}\n", Left::Credentials),
                skipped("two", Left::NotListed),
                skipped("\u{200b}", Left::OutsideFolder),
                skipped("four", Left::Link),
                skipped("five", Left::Missing),
            ],
            redirected: vec!["HOME".to_owned(), "XDG_CONFIG_HOME".to_owned()],
        };
        assert_eq!(
            git_settings(Some(&found)),
            format!(
                "Git user settings only. Files that may hold a secret: 1. Set on this \
                 computer, so Git may use other files: HOME, XDG_CONFIG_HOME. Not \
                 collected: {UNKNOWN} (included from elsewhere), four (a link), five \
                 (included but not there), 2 more"
            )
        );
        let long = Configuration {
            skipped: vec![skipped(&"é".repeat(SHOWN_PATH + 1), Left::Missing)],
            ..Configuration::default()
        };
        assert!(git_settings(Some(&long)).contains(&format!("{}… (", "é".repeat(SHOWN_PATH))));
        let three = Configuration {
            skipped: found.skipped[..3].to_vec(),
            ..Configuration::default()
        };
        assert!(!git_settings(Some(&three)).contains("more"));
    }

    #[test]
    fn a_scan_counts_the_git_files_it_read() {
        let home = tempfile::tempdir().expect("profile");
        std::fs::write(
            home.path().join(".gitconfig"),
            "[github]\n token = s3cret-value\n",
        )
        .expect("file");
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = FixtureAdapter {
            profile: Some(UserProfile {
                folder: home.path().to_owned(),
                variables: Vec::new(),
            }),
            ..scannable()
        };
        let mut ws = open_with(dir.path(), adapter);
        settle(&mut ws);
        ws.start_scan("local");
        assert!(settle(&mut ws).is_empty());
        let scan = &ws.state().scan;
        assert_eq!(scan.completed, 3);
        let row = &scan.categories[2];
        assert_eq!(
            (row.title.as_str(), row.count, row.detail.as_str()),
            (
                "Development tools and runtimes",
                Some(1),
                "Git user settings only. Files that may hold a secret: 1"
            )
        );
        assert!(!format!("{:?}", ws.state().scan).contains("s3cret-value"));
    }

    #[test]
    fn git_settings_are_listed_as_not_yet_supported() {
        let home = tempfile::tempdir().expect("profile");
        std::fs::write(
            home.path().join(".gitconfig"),
            "[github]\n token = s3cret-value\n",
        )
        .expect("file");
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = FixtureAdapter {
            profile: Some(UserProfile {
                folder: home.path().to_owned(),
                variables: Vec::new(),
            }),
            ..scannable()
        };
        let mut ws = open_with(dir.path(), adapter);
        settle(&mut ws);
        scan(&mut ws);
        let git = item(&ws, GIT_ITEM_NAME);
        assert_eq!(git.category, "Development tools");
        assert_eq!(git.support, Support::None);
        assert!(git.methods.is_empty() && git.recommended.is_none());
        assert!(git.note.contains(".gitconfig"), "{}", git.note);
        assert!(!format!("{:?}", ws.state().items).contains("s3cret-value"));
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
        renamed: Arc<AtomicBool>,
        inner: FixtureAdapter,
        applications: Arc<AtomicBool>,
        environment: Arc<AtomicBool>,
        /// The variable is read as one that holds no secret.
        plain: Arc<AtomicBool>,
        /// The first application is no longer installed.
        gone: Arc<AtomicBool>,
        /// Every area's fingerprint says nothing changed since the last read.
        unchanged: Arc<AtomicBool>,
    }

    impl Failing {
        fn new() -> Self {
            Self {
                renamed: Default::default(),
                inner: scannable(),
                applications: Arc::default(),
                environment: Arc::default(),
                plain: Arc::default(),
                gone: Arc::default(),
                unchanged: Arc::default(),
            }
        }

        fn open(&self, folder: &Path) -> LocalWorkspace {
            let adapter = Arc::new(self.clone());
            let ws = LocalWorkspace::new(DeviceStore::new(folder), adapter);
            let mut ws = in_folder(folder, ws);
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
        fn area_fingerprint(&self, _: ScanArea) -> Result<Option<Fingerprint>, PlatformError> {
            let same = self.unchanged.load(Ordering::SeqCst);
            Ok(same.then(|| Fingerprint::new(b"same".to_vec())))
        }

        fn computer_name(&self) -> Option<String> {
            if self.renamed.load(Ordering::SeqCst) {
                return Some("NEW-NAME".to_owned());
            }
            self.inner.computer_name()
        }

        fn supports(&self, capability: PlatformCapability) -> bool {
            self.inner.supports(capability)
        }

        fn user_profile(&self) -> Result<UserProfile, PlatformError> {
            self.inner.user_profile()
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            if self.applications.load(Ordering::SeqCst) {
                return Err(denied(PlatformCapability::DiscoverApplications));
            }
            let mut found = self.inner.discover_applications()?;
            // An area with something unread is always read again.
            if self.unchanged.load(Ordering::SeqCst) {
                found.unreadable.clear();
            }
            if self.gone.load(Ordering::SeqCst) {
                found.found.remove(0);
                // With an entry unread, the missing one would be kept as unverified.
                found.unreadable.clear();
            }
            Ok(found)
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            if self.environment.load(Ordering::SeqCst) {
                return Err(denied(PlatformCapability::InspectEnvironment));
            }
            let mut found = self.inner.inspect_environment()?;
            if self.plain.load(Ordering::SeqCst) {
                for variable in &mut found.found {
                    variable.sensitive = false;
                }
            }
            Ok(found)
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
    fn restoring_defaults_brings_no_store_folder_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = Failing::new().open(dir.path());
        ws.reset_settings();
        assert_eq!(ws.state().settings.store_path, "");
    }

    /// Reading everything again loses no more than an ordinary rescan does.
    #[test]
    fn an_area_that_fails_a_full_reread_keeps_its_items_and_their_selection() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        let ids: Vec<String> = ws.state().items.iter().map(|i| i.id.clone()).collect();
        ws.set_selected(&ids, true);
        let selected = |ws: &LocalWorkspace| -> Vec<String> {
            let items = ws.state().items.iter().filter(|i| i.selected);
            items.map(|i| i.id.clone()).collect()
        };
        let had = selected(&ws);

        ws.clear_scan_cache();
        adapter.applications.store(true, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(ws.state().scan.status, RunStatus::Done);
        assert_eq!(selected(&ws), had);
    }

    #[test]
    fn a_cleared_scan_cache_reads_every_area_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.unchanged.store(true, Ordering::SeqCst);
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        let ids: Vec<String> = ws.state().items.iter().map(|i| i.id.clone()).collect();
        ws.set_selected(&ids, true);
        let had = ws.state().items.len();

        // Unchanged by its fingerprint, so the uninstall goes unseen.
        adapter.gone.store(true, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(ws.state().items.len(), had);

        ws.clear_scan_cache();
        assert_eq!(ws.state().items.len(), had, "the shown scan stays");
        // A scan that reads nothing does not use the request up.
        adapter.applications.store(true, Ordering::SeqCst);
        adapter.environment.store(true, Ordering::SeqCst);
        scan(&mut ws);
        adapter.applications.store(false, Ordering::SeqCst);
        adapter.environment.store(false, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(ws.state().items.len(), had - 1);
        assert!(ws.state().items.iter().any(|i| i.selected), "kept");

        // Read once: unchanged areas are reused again.
        adapter.gone.store(false, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(ws.state().items.len(), had - 1);
    }

    /// The scan under way was started from the old snapshot, so it is not the one
    /// asked for.
    #[test]
    fn a_cache_cleared_during_a_scan_applies_to_the_next_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.unchanged.store(true, Ordering::SeqCst);
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        let had = ws.state().items.len();
        adapter.gone.store(true, Ordering::SeqCst);

        ws.start_scan("local");
        ws.clear_scan_cache();
        settle(&mut ws);
        assert_eq!(ws.state().items.len(), had);
        scan(&mut ws);
        assert_eq!(ws.state().items.len(), had - 1);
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

        // Nor is one that read only the settings files.
        let home = tempfile::tempdir().expect("profile");
        let only_settings = FixtureAdapter {
            profile: Some(UserProfile {
                folder: home.path().to_owned(),
                variables: Vec::new(),
            }),
            ..fixture()
        };
        let mut other = open_with(dir.path(), only_settings);
        settle(&mut other);
        other.start_scan("local");
        assert_eq!(settle(&mut other).len(), 1);
        assert_eq!(other.state().scan.status, RunStatus::Idle);

        // Nor is a platform that supports neither.
        let mut ws = open_with(dir.path(), fixture());
        settle(&mut ws);
        assert_eq!(scan(&mut ws)[0].kind, EventKind::Err);
        assert_eq!(ws.state().scan.status, RunStatus::Idle);
    }

    fn item<'a>(ws: &'a LocalWorkspace, name: &str) -> &'a CatalogItem {
        ws.state()
            .items
            .iter()
            .find(|i| i.name == name)
            .expect(name)
    }

    #[test]
    fn the_scan_offers_what_it_found_with_nothing_chosen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        settle(&mut ws);
        scan(&mut ws);
        assert_eq!(ws.state().items.len(), 3);
        assert!(
            ws.state()
                .items
                .iter()
                .all(|i| !i.selected && i.method.is_none())
        );
        // Nothing rates risk, and these report no size: unknown, not low and not zero.
        assert!(
            ws.state()
                .items
                .iter()
                .all(|i| i.risk.is_none() && i.size_mb.is_none())
        );
        let secret = item(&ws, "EDITOR");
        assert_eq!(secret.category, "Environment variables");
        assert_eq!(
            (secret.recommended, &secret.methods[..]),
            (None, &[Method::Export][..])
        );
        // Every id the details name is an item, and only the applications'.
        let software = &ws.state().details[0].software;
        assert_eq!(software.len(), 2);
        assert!(software.iter().all(|id| {
            ws.state()
                .items
                .iter()
                .any(|i| &i.id == id && i.category == "Applications")
        }));
        assert!(!format!("{:?}", ws.state().items).contains("s3cret-value"));
    }

    #[test]
    fn a_size_in_bytes_is_shown_rounded_up_to_mb() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut adapter = scannable();
        let found = adapter.applications.as_mut().expect("applications");
        found.found[0].size_bytes = Some(3 * (1 << 20) + 1);
        let name = found.found[0].name.clone();
        let mut ws = open_with(dir.path(), adapter);
        settle(&mut ws);
        scan(&mut ws);
        assert_eq!(item(&ws, &name).size_mb, Some(4));
    }

    #[test]
    fn secrets_are_never_selected_for_the_user() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        settle(&mut ws);
        scan(&mut ws);
        ws.select_recommended();
        assert!(!item(&ws, "EDITOR").selected);
        assert!(ws.state().items.iter().all(|i| i.method.is_none()));
    }

    #[test]
    fn choices_survive_a_rescan_and_end_with_a_reset() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), scannable());
        settle(&mut ws);
        scan(&mut ws);
        let id = item(&ws, "EDITOR").id.clone();
        // A method is only for a selected item, and one that was offered.
        ws.set_method(&id, Some(Method::Export));
        assert_eq!(item(&ws, "EDITOR").method, None);
        ws.toggle_item(&id);
        ws.set_method(&id, Some(Method::Copy));
        assert_eq!(item(&ws, "EDITOR").method, None);
        ws.set_method(&id, Some(Method::Export));
        ws.revalidate_scan();
        settle(&mut ws);
        let kept = item(&ws, "EDITOR");
        assert_eq!((kept.selected, kept.method), (true, Some(Method::Export)));
        assert_eq!(ws.state().items.len(), 3);
        // A reset forgets the scan, not what was found and chosen.
        ws.reset_scan();
        assert!(item(&ws, "EDITOR").selected);
    }

    #[test]
    fn a_rescan_that_reads_nothing_keeps_the_choices() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        let id = item(&ws, "EDITOR").id.clone();
        ws.toggle_item(&id);
        adapter.applications.store(true, Ordering::SeqCst);
        adapter.environment.store(true, Ordering::SeqCst);
        scan(&mut ws);
        assert!(item(&ws, "EDITOR").selected);
        let software = &ws.state().details[0].software;
        assert_eq!(software.len(), 2);
        assert!(
            software
                .iter()
                .all(|id| ws.state().items.iter().any(|i| &i.id == id))
        );
    }

    #[test]
    fn what_a_failed_rescan_kept_says_it_is_from_an_earlier_scan() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        assert!(!item(&ws, "a").note.starts_with("From an earlier scan"));
        adapter.applications.store(true, Ordering::SeqCst);
        scan(&mut ws);
        assert!(item(&ws, "a").note.starts_with("From an earlier scan"));
        assert!(!item(&ws, "EDITOR").note.starts_with("From an earlier scan"));
    }

    #[test]
    fn a_choice_does_not_carry_over_to_a_value_that_became_a_secret() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        adapter.plain.store(true, Ordering::SeqCst);
        scan(&mut ws);
        ws.select_recommended();
        ws.apply_recommended_methods();
        assert_eq!(item(&ws, "EDITOR").method, Some(Method::Export));
        adapter.plain.store(false, Ordering::SeqCst);
        let raised = scan(&mut ws);
        assert_eq!(raised.len(), 1);
        assert_eq!(raised[0].kind, EventKind::Warn);
        assert!(
            raised[0].text.contains("after the scan: 1."),
            "{}",
            raised[0].text
        );
        let secret = item(&ws, "EDITOR");
        assert_eq!((secret.selected, secret.method), (false, None));
    }

    #[test]
    fn a_rescan_reports_a_selected_item_it_no_longer_finds() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let mut ws = adapter.open(dir.path());
        scan(&mut ws);
        let id = item(&ws, "a").id.clone();
        ws.toggle_item(&id);
        // Found again and still selected: nothing to say.
        assert!(scan(&mut ws).is_empty());
        adapter.gone.store(true, Ordering::SeqCst);
        let raised = scan(&mut ws);
        assert_eq!(raised.len(), 1);
        assert!(
            raised[0].text.contains("after the scan: 1."),
            "{}",
            raised[0].text
        );
        // Said once.
        assert!(scan(&mut ws).is_empty());
    }

    type Answer = Result<Vec<Announcement>, DiscoveryServiceError>;

    /// A network scan the test finishes by hand.
    #[derive(Clone, Default)]
    struct FakeScan {
        /// How many scans were started.
        started: Arc<AtomicUsize>,
        answer: Arc<Mutex<Option<Answer>>>,
        ignored: Arc<Mutex<Vec<String>>>,
        refuses: Arc<AtomicBool>,
        /// The name announced now.
        announced: Arc<Mutex<Option<String>>>,
        /// The name the network gave instead.
        renamed: Arc<Mutex<Option<String>>>,
    }

    impl FakeScan {
        fn open(&self, folder: &Path) -> LocalWorkspace {
            let mut ws = open_with(folder, fixture());
            settle(&mut ws);
            ws.discovery = Some(Box::new(self.clone()));
            ws
        }

        fn answers(&self, answer: Result<Vec<Announcement>, DiscoveryServiceError>) {
            *self.answer.lock().expect("answer") = Some(answer);
        }
    }

    impl DeviceScan for FakeScan {
        fn start(&mut self, timeout: Duration) -> Result<(), DiscoveryServiceError> {
            assert_eq!(timeout, Duration::from_secs(DISCOVERY_STEPS as u64));
            if self.refuses.load(Ordering::SeqCst) {
                return Err(DiscoveryServiceError::ScanRunning);
            }
            self.started.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn finished(&mut self) -> Option<Result<Vec<Announcement>, DiscoveryServiceError>> {
            let answer = self.answer.lock().expect("answer").take()?;
            // Ignored hosts are left out, as the real service leaves them out.
            let ignored = self.ignored.lock().expect("ignored").clone();
            Some(answer.map(|mut found| {
                found.retain(|host| !ignored.contains(&host.instance));
                found
            }))
        }

        fn ignore(&mut self, instance: &str) {
            self.ignored
                .lock()
                .expect("ignored")
                .push(instance.to_owned());
        }

        fn announce(&mut self, name: Option<&str>) -> Result<(), DiscoveryServiceError> {
            if self.refuses.load(Ordering::SeqCst) {
                return Err(DiscoveryServiceError::ScanRunning);
            }
            *self.announced.lock().expect("announced") = name.map(str::to_owned);
            Ok(())
        }

        fn announced_as(&mut self) -> Option<String> {
            let renamed = self.renamed.lock().expect("renamed").clone();
            renamed.or_else(|| self.announced.lock().expect("announced").clone())
        }
    }

    /// The address the workspace under test listens on.
    fn listening(ws: &mut LocalWorkspace) -> SocketAddr {
        let taken = TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
        let address = taken.local_addr().expect("address");
        drop(taken);
        ws.listen_on = address;
        address
    }

    fn free_port() -> SocketAddr {
        let taken = TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
        taken.local_addr().expect("address")
    }

    /// Q-021: paired devices are answered while the switch is on, and nobody else.
    #[test]
    fn presence_is_answered_to_paired_devices_while_the_switch_is_on() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let address = listening(&mut ws);
        let presence = free_port();
        ws.presence_on = presence;
        ws.set_discoverable(true);
        let peer = DeviceIdentity::generate("Laptop").expect("identity");
        let theirs = pair_as_client(address, &peer).expect("session");
        let asked = |peer: &DeviceIdentity| {
            let config = client_config(peer, &theirs.peer_id).expect("config");
            probe(presence, Arc::new(config), PRESENCE_TIMEOUT)
        };
        assert!(asked(&peer).is_err(), "not paired yet");

        requested(&mut ws);
        // Anyone on the network can hold a connection open while the port reopens.
        let _held = std::net::TcpStream::connect(presence).expect("connected");
        std::thread::sleep(Duration::from_millis(200));
        ws.answer_pairing(true);
        asked(&peer).expect("paired");
        let stranger = DeviceIdentity::generate("Stranger").expect("identity");
        assert!(asked(&stranger).is_err());

        // Trust decides, not presence in the list.
        let paired = ws.registry.clone();
        let mut device = paired.devices()[1].clone();
        device.device.trust = TrustState::Untrusted;
        let mut registry = DeviceRegistry::new("Me", None);
        registry
            .load_stored(vec![device], paired.next_manual())
            .expect("loaded");
        ws.commit(registry).expect("saved");
        assert!(asked(&peer).is_err(), "not trusted");
        ws.commit(paired).expect("saved");
        asked(&peer).expect("trusted again");

        let id = ws.state().devices[1].id.clone();
        ws.untrust_device(&id);
        assert!(asked(&peer).is_err(), "removed");

        ws.set_discoverable(false);
        TcpListener::bind(presence).expect("the port is free");
    }

    /// Both ports or neither.
    #[test]
    fn a_taken_presence_port_keeps_the_switch_off() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let address = listening(&mut ws);
        let held = TcpListener::bind(("127.0.0.1", 0)).expect("held");
        ws.presence_on = held.local_addr().expect("address");

        assert_eq!(
            ws.set_discoverable(true).expect("notice").kind,
            EventKind::Err
        );
        assert!(!ws.state().discoverable);
        assert_eq!(*scan.announced.lock().expect("announced"), None);
        TcpListener::bind(address).expect("the pairing port is closed again");
    }

    #[test]
    fn a_rename_by_the_network_is_told_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        listening(&mut ws);
        ws.set_discoverable(true);
        assert!(ws.advance(1).is_empty(), "announced under its own name");

        *scan.renamed.lock().expect("renamed") = Some("Desk\u{202e} (2)".to_owned());
        let notices = ws.advance(1);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, EventKind::Warn);
        assert!(
            notices[0].text.ends_with("announced as Desk (2)."),
            "{}",
            notices[0].text
        );
        assert!(ws.advance(1).is_empty(), "told once");

        // Switched off and on: announced afresh, so a new rename is told again.
        ws.set_discoverable(false);
        assert!(ws.advance(1).is_empty(), "nothing while off");
        ws.set_discoverable(true);
        assert_eq!(ws.advance(1).len(), 1);
    }

    fn requested(ws: &mut LocalWorkspace) -> PairingRequest {
        let started = Instant::now();
        loop {
            ws.advance(0);
            if let Some(request) = ws.state().pairing_request.clone() {
                return request;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "no request");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Trust is stored only when the user says the codes match (`SECURITY.md` §5.2).
    #[test]
    fn an_incoming_pairing_is_trusted_only_once_confirmed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let address = listening(&mut ws);
        ws.set_discoverable(true);
        let peer = DeviceIdentity::generate("Laptop").expect("identity");
        let peer_id = peer.device_id().as_str().to_owned();

        let theirs = pair_as_client(address, &peer).expect("session");
        let request = requested(&mut ws);
        assert_eq!(request.name, "Laptop");
        assert_eq!(request.address, "127.0.0.1");
        assert_eq!(request.code, theirs.code.display_form());
        let notice = ws.answer_pairing(false).expect("notice");
        assert_eq!(notice.text, "Laptop was not paired.");
        assert_eq!(ws.state().devices.len(), 1);
        assert_eq!(ws.answer_pairing(true), None, "answered already");

        let theirs = pair_as_client(address, &peer).expect("session");
        assert_eq!(requested(&mut ws).code, theirs.code.display_form());
        let notice = ws.answer_pairing(true).expect("notice");
        assert_eq!(notice.kind, EventKind::Ok, "{}", notice.text);
        assert_eq!(ws.state().pairing_request, None);
        let paired = |ws: &LocalWorkspace| {
            let device = &ws.registry.devices()[1];
            assert_eq!(device.device.id.as_str(), peer_id);
            assert_eq!(device.device.trust, TrustState::Trusted);
            assert_eq!(device.device.role, Role::Source);
            // A loopback address is not another device's, so it is not stored.
            assert_eq!(device.address, None);
        };
        paired(&ws);
        // The trust and this computer's identity outlive the session.
        drop(ws);
        paired(&scan.open(dir.path()));
        assert!(dir.path().join("identity.state").exists());
    }

    /// A second computer cannot take the place of the request on screen, nor queue up
    /// behind it.
    #[test]
    fn a_request_on_screen_is_not_replaced_or_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let address = listening(&mut ws);
        ws.set_discoverable(true);
        let identity = |name| DeviceIdentity::generate(name).expect("identity");
        pair_as_client(address, &identity("First")).expect("session");
        let shown = requested(&mut ws);
        pair_as_client(address, &identity("Second")).expect("session");
        let pause = || std::thread::sleep(Duration::from_millis(200));
        pause();
        ws.advance(0);
        assert_eq!(ws.state().pairing_request.as_ref(), Some(&shown));
        ws.answer_pairing(false);
        ws.advance(0);
        assert_eq!(ws.state().pairing_request, None);
    }

    /// A computer added by hand that then pairs is one device, in a file that still
    /// opens.
    #[test]
    fn pairing_a_device_added_by_hand_keeps_the_file_readable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        ws.add_device(entry("192.168.1.20")).expect("added");
        let entered = ws.state().devices[1].id.clone();
        ws.select_device(&entered);
        // The address is a network one, which a loopback test cannot connect from.
        let offer = PairingOffer {
            peer_address: IpAddr::from([192, 168, 1, 20]),
            peer_id: DeviceId::new("ab12").expect("id"),
            peer_name: "Laptop".to_owned(),
            code: PairingCode::generate().expect("code"),
        };
        ws.offer = Some((offer, None));
        assert_eq!(ws.answer_pairing(true).expect("notice").kind, EventKind::Ok);
        assert_eq!(ws.state().selected_device, ws.state().devices[0].id);
        let reopened = scan.open(dir.path());
        assert_eq!(reopened.state().devices.len(), 2);
        assert_eq!(reopened.state().devices[1].id, "ab12");
    }

    /// A listener standing in for another PC, announced to `ws` by a scan.
    fn found_peer(ws: &mut LocalWorkspace, scan: &FakeScan) -> PairingListener {
        let identity = DeviceIdentity::generate("Desktop").expect("identity");
        let socket = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = socket.local_addr().expect("address").port();
        let listener =
            PairingListener::start(socket, Arc::new(identity), PAIRING_TIMEOUT).expect("listener");
        ws.start_discovery();
        let mut announced = host("Desk\u{202e}top");
        announced.address = IpAddr::from([127, 0, 0, 1]);
        announced.port = port;
        scan.answers(Ok(vec![announced]));
        ws.advance(1);
        listener
    }

    /// Pair device connects to what the scan found, and the confirmed peer is the
    /// destination.
    #[test]
    fn pairing_a_found_host_trusts_it_as_the_destination() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let listener = found_peer(&mut ws, &scan);
        let found = ws.state().found[0].clone();
        assert_eq!(found.name, "Desktop", "cleaned for display");

        let notice = ws.start_pairing(&found.id).expect("notice");
        assert_eq!(notice.kind, EventKind::Info, "{}", notice.text);
        let again = ws.start_pairing(&found.id).expect("notice");
        assert_eq!(again.text, "Still connecting to Desktop.");
        let request = requested(&mut ws);
        assert!(!request.incoming);
        assert_eq!(request.name, "Desktop");
        assert_eq!(
            ws.start_pairing(&found.id),
            None,
            "the request is on screen"
        );
        let started = Instant::now();
        let theirs = loop {
            if let Some(offer) = listener.next_offer() {
                break offer;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "no offer");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(request.code, theirs.code.display_form());
        assert_eq!(ws.state().devices.len(), 1, "nothing before the answer");
        std::thread::sleep(Duration::from_millis(200));
        assert!(listener.next_offer().is_none(), "one session only");

        // Turning the switch on and off leaves the user's own request on screen.
        listening(&mut ws);
        ws.set_discoverable(true);
        ws.set_discoverable(false);
        assert_eq!(ws.state().pairing_request, Some(request));

        assert_eq!(ws.answer_pairing(true).expect("notice").kind, EventKind::Ok);
        assert!(ws.state().found.is_empty());
        let device = &ws.registry.devices()[1];
        assert_eq!(device.device.trust, TrustState::Trusted);
        assert_eq!(device.device.role, Role::Destination);
    }

    #[test]
    fn a_host_that_does_not_answer_is_reported_and_not_paired() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let listener = found_peer(&mut ws, &scan);
        drop(listener);
        let id = ws.state().found[0].id.clone();
        ws.start_pairing(&id).expect("notice");
        let started = Instant::now();
        let notices = loop {
            let notices = ws.advance(0);
            if !notices.is_empty() {
                break notices;
            }
            assert!(started.elapsed() < Duration::from_secs(30), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(
            notices[0].text.starts_with("Could not pair with Desktop:"),
            "{}",
            notices[0].text
        );
        assert_eq!(ws.state().pairing_request, None);
        assert_eq!(ws.state().found.len(), 1);
        assert!(ws.start_pairing(&id).is_some(), "it can be tried again");
    }

    #[test]
    fn turning_the_switch_off_closes_the_port_and_drops_the_request() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let address = listening(&mut ws);
        ws.set_discoverable(true);
        let peer = DeviceIdentity::generate("Laptop").expect("identity");
        pair_as_client(address, &peer).expect("session");
        requested(&mut ws);

        ws.set_discoverable(false);
        assert_eq!(ws.state().pairing_request, None);
        assert_eq!(ws.answer_pairing(true), None);
        assert_eq!(ws.state().devices.len(), 1);
        assert!(pair_as_client(address, &peer).is_err());

        // A port someone else holds keeps the switch off and announces nothing.
        let _held = TcpListener::bind(address).expect("free");
        let notice = ws.set_discoverable(true).expect("notice");
        assert_eq!(notice.kind, EventKind::Err);
        assert!(!ws.state().discoverable);
        assert_eq!(*scan.announced.lock().expect("announced"), None);
        drop(_held);

        // Nor does a port stay open when the announcement fails.
        scan.refuses.store(true, Ordering::SeqCst);
        assert_eq!(
            ws.set_discoverable(true).expect("notice").kind,
            EventKind::Err
        );
        TcpListener::bind(address).expect("closed again");
    }

    /// Q-021: announced only while the user has the switch on, and off at every start.
    #[test]
    fn this_computer_is_announced_only_while_allowed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        let announced = || scan.announced.lock().expect("announced").clone();
        assert!(!ws.state().discoverable);
        ws.start_discovery();
        assert_eq!(announced(), None, "a scan announces nothing");

        let notice = ws.set_discoverable(true).expect("notice");
        assert_eq!(announced().as_deref(), Some("THIS-PC"));
        assert!(ws.state().discoverable);
        assert!(
            notice.text.contains("takes pairing requests"),
            "{}",
            notice.text
        );
        assert_eq!(ws.set_discoverable(true), None);

        ws.set_discoverable(false);
        assert_eq!(announced(), None);
        assert!(!ws.state().discoverable);

        scan.refuses.store(true, Ordering::SeqCst);
        let notice = ws.set_discoverable(true).expect("notice");
        assert_eq!(notice.kind, EventKind::Err);
        assert!(!ws.state().discoverable);
    }

    /// An mDNS label holds 63 bytes: a longer name is announced cut at a character, and
    /// the cut is not mistaken for another device holding the name.
    #[test]
    fn a_long_computer_name_is_announced_cut_to_a_label() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        // 22 Thai characters are 66 bytes.
        let adapter = FixtureAdapter {
            name: Some("\u{e01}".repeat(22)),
            ..fixture()
        };
        let mut ws = open_with(dir.path(), adapter);
        settle(&mut ws);
        ws.discovery = Some(Box::new(scan.clone()));
        ws.start_discovery();

        let notice = ws.set_discoverable(true).expect("notice");
        let cut = "\u{e01}".repeat(21);
        assert_eq!(
            *scan.announced.lock().expect("announced"),
            Some(cut.clone())
        );
        assert!(notice.text.contains(&cut), "{}", notice.text);
        assert!(ws.advance(1).iter().all(|n| n.kind != EventKind::Warn));
    }

    fn host(name: &str) -> Announcement {
        Announcement {
            instance: name.to_owned(),
            address: std::net::IpAddr::from([192, 0, 2, 7]),
            port: 47_821,
        }
    }

    #[test]
    fn a_network_scan_shows_what_announced_itself_and_vouches_for_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        ws.start_discovery();
        ws.start_discovery();
        assert_eq!(scan.started.load(Ordering::SeqCst), 1);
        // However long it takes, only the result finishes it.
        assert!(ws.advance(100).is_empty());
        assert_eq!(ws.state().discovery.status, RunStatus::Running);
        assert_eq!(ws.state().discovery.completed, DISCOVERY_STEPS - 1);

        scan.answers(Ok(vec![host("OTHER-PC")]));
        assert!(ws.advance(0).is_empty());
        let state = ws.state();
        assert_eq!(state.discovery.status, RunStatus::Done);
        assert_eq!(state.discovery.completed, DISCOVERY_STEPS);
        assert!(!state.found_nothing);
        assert_eq!(
            state.found,
            [FoundDevice {
                id: "OTHER-PC".to_owned(),
                name: "OTHER-PC".to_owned(),
                os: UNKNOWN.to_owned(),
                connection: "Local network".to_owned(),
                address: "192.0.2.7".to_owned(),
                agent: UNKNOWN.to_owned(),
                compatible: None,
            }]
        );

        // Ignored, it is gone, but the scan did find it.
        ws.ignore_found("OTHER-PC");
        assert_eq!(*scan.ignored.lock().expect("ignored"), ["OTHER-PC"]);
        assert!(ws.state().found.is_empty() && !ws.state().found_nothing);

        // The next scan starts from an empty list, and an ignored host that is all
        // that answers is not "nothing".
        scan.answers(Ok(vec![host("THIRD-PC")]));
        ws.start_discovery();
        ws.advance(0);
        assert_eq!(ws.state().found.len(), 1);
        ws.start_discovery();
        assert!(ws.state().found.is_empty());
        scan.answers(Ok(vec![host("OTHER-PC")]));
        ws.advance(0);
        assert!(ws.state().found.is_empty() && !ws.state().found_nothing);
    }

    #[test]
    fn a_network_scan_that_no_host_answers_says_so() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        scan.answers(Ok(Vec::new()));
        ws.start_discovery();
        ws.advance(0);
        assert!(ws.state().found_nothing);
        ws.start_discovery();
        assert!(!ws.state().found_nothing);
    }

    /// The real scan, on this machine's interfaces: it needs multicast, as the
    /// discovery service's own tests do.
    #[test]
    fn a_network_scan_finds_an_announced_device() {
        let advertiser = Discovery::new().expect("daemon");
        let _ad = advertiser
            .advertise("Local Workspace PC", 5_360)
            .expect("advertise");
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = open_with(dir.path(), fixture());
        settle(&mut ws);
        ws.start_discovery();
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while ws.state().discovery.status == RunStatus::Running {
            assert!(std::time::Instant::now() < deadline, "the scan never ended");
            std::thread::sleep(Duration::from_millis(100));
            assert!(ws.advance(0).is_empty(), "the scan failed");
        }
        assert!(
            ws.state()
                .found
                .iter()
                .any(|f| f.name == "Local Workspace PC"),
            "not found (does this environment allow multicast?): {:?}",
            ws.state().found
        );
    }

    #[test]
    fn a_network_scan_that_fails_says_so_and_is_not_finished() {
        let dir = tempfile::tempdir().expect("tempdir");
        let scan = FakeScan::default();
        let mut ws = scan.open(dir.path());
        ws.start_discovery();
        scan.answers(Err(DiscoveryServiceError::Thread("no network".to_owned())));
        let raised = ws.advance(1);
        assert_eq!(raised.len(), 1);
        assert_eq!(raised[0].kind, EventKind::Err);
        assert!(raised[0].text.contains("no network"), "{}", raised[0].text);
        assert_eq!(ws.state().discovery.status, RunStatus::Idle);

        scan.refuses.store(true, Ordering::SeqCst);
        ws.start_discovery();
        assert_eq!(ws.advance(1)[0].kind, EventKind::Err);
        assert_eq!(ws.state().discovery.status, RunStatus::Idle);
    }

    /// A workspace that has scanned, with a destination stored.
    fn with_destination(adapter: &Failing, folder: &Path) -> (LocalWorkspace, String) {
        let mut ws = adapter.open(folder);
        ws.add_device(entry("192.168.1.20")).expect("added");
        scan(&mut ws);
        let destination = ws.state().devices[1].id.clone();
        (ws, destination)
    }

    #[test]
    fn the_stores_packages_are_listed_checked_and_deleted() {
        let folder = tempfile::tempdir().expect("temp");
        let store = folder.path().join("packages");
        let good = stored(&store, "good", false);
        std::fs::create_dir(store.join("half.mxpkg")).expect("folder");
        let mut ws = open(folder.path());
        settle_store(&mut ws);

        let listed: Vec<_> = ws
            .state()
            .packages
            .iter()
            .map(|p| (p.name.as_str(), p.validation, p.items))
            .collect();
        assert_eq!(
            listed,
            [
                ("good", Validation::Unverified, 1),
                ("half", Validation::Failed, 0)
            ]
        );
        assert_eq!(ws.state().packages[0].source, "Not recorded");

        assert_eq!(ws.validate_package("good.mxpkg"), None);
        let said = settle_store(&mut ws);
        assert_eq!(said, ["good passed the integrity check."]);
        assert_eq!(ws.state().packages[0].validation, Validation::Valid);
        // The result is kept when the store is listed again.
        ws.library_stale = true;
        settle_store(&mut ws);
        assert_eq!(ws.state().packages[0].validation, Validation::Valid);

        // A file that only the passphrase can check is not called checked.
        stored(&store, "sealed", true);
        ws.library_stale = true;
        settle_store(&mut ws);
        ws.validate_package("sealed.mxpkg");
        let said = settle_store(&mut ws);
        assert!(
            said[0].contains("1 encrypted file(s) were not checked"),
            "{said:?}"
        );
        let sealed = ws.state().packages.iter().find(|p| p.name == "sealed");
        assert_eq!(sealed.expect("listed").validation, Validation::Unverified);
        ws.delete_package("sealed.mxpkg").expect("notice");
        // Deleted while it is checked: nothing more is said about it.
        stored(&store, "gone", false);
        ws.library_stale = true;
        settle_store(&mut ws);
        ws.validate_package("gone.mxpkg");
        ws.delete_package("gone.mxpkg").expect("notice");
        assert!(settle_store(&mut ws).is_empty());

        std::fs::write(good.join("environments/0.json"), b"PLAIN").expect("change");
        ws.validate_package("good.mxpkg");
        settle_store(&mut ws);
        assert_eq!(ws.state().packages[0].validation, Validation::Failed);

        let notice = ws.delete_package("good.mxpkg").expect("notice");
        assert_eq!(notice.text, "good deleted from the package store.");
        ws.delete_package("half.mxpkg").expect("notice");
        settle_store(&mut ws);
        assert!(ws.state().packages.is_empty());
        assert!(!good.exists() && !store.join("half.mxpkg").exists());
    }

    /// The run's package belongs to the run: it is not listed, so not deleted from
    /// under it. Another store's packages are listed as soon as it is chosen.
    #[test]
    fn the_runs_own_package_is_not_listed_and_a_new_store_is() {
        let folder = tempfile::tempdir().expect("temp");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, folder.path());
        pair(&mut ws);
        pick(&mut ws, "EDITOR", Method::Export);
        validate(&mut ws, &destination);
        assert!(ws.state().validation.written);
        stored(&folder.path().join("packages"), "older", false);
        ws.library_stale = true;
        settle_store(&mut ws);
        let names: Vec<_> = ws.state().packages.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, ["older"]);
        assert_eq!(ws.delete_package("work.mxpkg"), None);

        let other = folder.path().join("other");
        stored(&other, "elsewhere", false);
        ws.set_store_path(other.display().to_string());
        assert!(ws.state().packages.is_empty());
        settle_store(&mut ws);
        assert_eq!(ws.state().packages[0].name, "elsewhere");
    }

    #[test]
    fn a_package_is_exported_to_the_folder_the_user_picks() {
        let folder = tempfile::tempdir().expect("temp");
        let drive = folder.path().join("drive");
        std::fs::create_dir(&drive).expect("drive");
        stored(&folder.path().join("packages"), "work", true);
        let picking = |folder_picked| FixtureAdapter {
            folder: folder_picked,
            ..fixture()
        };

        // Cancelling the dialog does and says nothing.
        let mut ws = open_with(folder.path(), picking(None));
        settle_store(&mut ws);
        assert_eq!(ws.export_package("work.mxpkg", "", true), None);
        assert!(settle_store(&mut ws).is_empty());

        let mut ws = open_with(folder.path(), picking(Some(drive.clone())));
        settle_store(&mut ws);
        ws.export_package("work.mxpkg", "", true);
        let refused = ws.delete_package("work.mxpkg").expect("notice");
        assert_eq!(
            refused.text,
            "work is being exported, so it is not deleted."
        );
        let said = settle_store(&mut ws);
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("work exported to "), "{said:?}");
        assert!(drive.join("work.mxpkg/manifest.json").exists());
        assert!(
            folder
                .path()
                .join("packages/work.mxpkg/manifest.json")
                .exists()
        );

        // Exported into the store itself, the copy is listed.
        let store = folder.path().join("packages");
        let mut ws = open_with(folder.path(), picking(Some(store)));
        settle_store(&mut ws);
        ws.export_package("work.mxpkg", "", true);
        settle_store(&mut ws);
        assert_eq!(ws.state().packages.len(), 2);
    }

    #[test]
    fn a_package_the_user_picks_is_copied_into_the_store() {
        let folder = tempfile::tempdir().expect("temp");
        let drive = folder.path().join("drive");
        stored(&drive, "brought", true);
        let store = folder.path().join("packages");
        let import = |picked: Option<PathBuf>| {
            let adapter = FixtureAdapter {
                folder: picked,
                ..fixture()
            };
            let mut ws = open_with(folder.path(), adapter);
            settle_store(&mut ws);
            assert_eq!(ws.choose_import(), None);
            let said = settle_store(&mut ws);
            let names = ws.state().packages.iter();
            let listed: Vec<_> = names.map(|p| (p.name.clone(), p.validation)).collect();
            (said, listed)
        };

        // Cancelling the dialog does and says nothing.
        assert_eq!(import(None), (vec![], vec![]));
        let (said, listed) = import(Some(drive.join("brought.mxpkg")));
        assert_eq!(
            said,
            ["brought imported. It is Unverified until validated."]
        );
        assert_eq!(listed, [("brought".to_owned(), Validation::Unverified)]);
        assert!(drive.join("brought.mxpkg/manifest.json").exists(), "a copy");

        let (said, _) = import(Some(store.join("brought.mxpkg")));
        assert!(said[0].ends_with("it is in the store already."), "{said:?}");
        let (said, listed) = import(Some(drive.clone()));
        assert!(
            said[0].starts_with("The package could not be imported"),
            "{said:?}"
        );
        assert_eq!(listed.len(), 1, "nothing added");

        let mut ws = open(folder.path());
        ws.set_store_path(String::new());
        let refused = ws.choose_import().expect("notice");
        assert_eq!(refused.text, "Choose a package store in Settings first.");
    }

    /// The abandoned writer's half a folder is not listed as a damaged package.
    #[test]
    fn a_run_abandoned_while_writing_lists_nothing() {
        let folder = tempfile::tempdir().expect("temp");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, folder.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.set_flag(SettingFlag::ExportSecrets, true);
        let request = PackageRequest {
            include_secrets: true,
            name: "work",
            passphrase: "correct horse battery",
            backup: None,
        };
        ws.start_validation(Some(&destination), request);
        assert!(ws.writing.is_some());
        // The folder is there before the key is derived from the passphrase.
        let started = Instant::now();
        while !folder.path().join("packages/work.mxpkg").exists() {
            assert!(started.elapsed() < Duration::from_secs(30), "never begun");
            std::thread::yield_now();
        }
        ws.reset_validation();
        settle_store(&mut ws);
        assert!(ws.state().packages.is_empty(), "{:?}", ws.state().packages);
    }

    /// Pairing does not exist yet, so the test stores the trust a pairing would.
    fn pair(ws: &mut LocalWorkspace) {
        let mut device = ws.registry.devices()[1].clone();
        let id = device.device.id.clone();
        device.device.trust = TrustState::Trusted;
        ws.registry.remove(&id).expect("stored");
        let next = ws.registry.next_manual();
        ws.registry.load_stored(vec![device], next).expect("loaded");
        ws.registry
            .set_status(&id, ConnectionStatus::Online)
            .expect("known");
    }

    fn pick(ws: &mut LocalWorkspace, name: &str, method: Method) -> String {
        let id = item(ws, name).id.clone();
        ws.toggle_item(&id);
        ws.set_method(&id, Some(method));
        id
    }

    fn validate(ws: &mut LocalWorkspace, destination: &str) -> Vec<(ValidationOutcome, String)> {
        validate_with(ws, destination, false)
    }

    fn validate_with(
        ws: &mut LocalWorkspace,
        destination: &str,
        include_secrets: bool,
    ) -> Vec<(ValidationOutcome, String)> {
        let request = PackageRequest {
            include_secrets,
            name: "work",
            passphrase: "correct horse battery",
            backup: None,
        };
        ws.start_validation(Some(destination), request);
        let started = Instant::now();
        while ws.state().validation.status == RunStatus::Running {
            assert!(started.elapsed() < Duration::from_secs(30), "never written");
            std::thread::sleep(Duration::from_millis(5));
            ws.advance(0);
        }
        let run = &ws.state().validation;
        assert_eq!(run.status, RunStatus::Done);
        assert_eq!(run.completed, run.checks.len());
        assert_eq!(run.destination.as_deref(), Some(destination));
        run.checks
            .iter()
            .map(|c| (c.outcome, c.detail.clone()))
            .collect()
    }

    #[test]
    fn the_written_plan_carries_the_backup_choices() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        let chosen = BackupPolicy {
            before_overwrite: false,
            restore_point: false,
            ..BackupPolicy::default()
        };
        let request = PackageRequest {
            include_secrets: false,
            name: "work",
            passphrase: "",
            backup: Some(&chosen),
        };
        ws.start_validation(Some(&destination), request);
        let started = Instant::now();
        while ws.state().validation.status == RunStatus::Running {
            assert!(started.elapsed() < Duration::from_secs(30), "never written");
            std::thread::sleep(Duration::from_millis(5));
            ws.advance(0);
        }
        let written = ws.written.as_ref().expect("written");
        assert_eq!(written.plan.backup, chosen);
    }

    /// Refused at Validate, before a job could reach its first overwrite without a
    /// backup.
    #[test]
    fn backups_kept_anywhere_but_the_destination_fail_validation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        let elsewhere = BackupPolicy {
            before_overwrite: true,
            location: BackupLocation::Storage(DeviceId::new("external-drive").expect("id")),
            ..BackupPolicy::default()
        };
        let request = PackageRequest {
            include_secrets: false,
            name: "work",
            passphrase: "",
            backup: Some(&elsewhere),
        };
        ws.start_validation(Some(&destination), request);
        let checks = &ws.state().validation.checks;
        let refused = checks
            .iter()
            .any(|c| c.outcome == ValidationOutcome::Failed && c.detail.contains("destination PC"));
        assert!(refused, "{checks:?}");
        assert!(ws.written.is_none() && ws.writing.is_none());
    }

    #[test]
    fn this_computer_is_named_as_the_adapter_names_it() {
        assert_eq!(local_name(Some(" PC\u{202e}-1 ".to_owned())), "PC-1");
        assert_eq!(local_name(Some("\u{7}".to_owned())), "This PC");
        assert_eq!(local_name(None), "This PC");
    }

    /// Stored devices go by id, so a renamed PC is still the same one.
    #[test]
    fn a_renamed_computer_keeps_its_stored_devices_and_is_listed_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        let first = ws.identity("THIS-PC").expect("identity");
        drop(ws);
        adapter.renamed.store(true, Ordering::SeqCst);
        let mut ws = adapter.open(dir.path());
        // Pairing sends the identity's name; the key stays, or pairings would break.
        let again = ws.identity("NEW-NAME").expect("identity");
        assert_eq!(again.name(), "NEW-NAME");
        assert_eq!(again.device_id(), first.device_id());
        let names: Vec<&str> = ws.state().devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert_eq!(names[0], "NEW-NAME");
        assert!(ws.state().devices.iter().any(|d| d.id == destination));
    }

    #[test]
    fn validation_passes_only_what_it_checked() {
        use ValidationOutcome::{Passed, Warning};
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "a", Method::Guided);
        pick(&mut ws, "EDITOR", Method::Export);
        let checks = validate(&mut ws, &destination);
        let outcomes: Vec<_> = checks.iter().map(|c| c.0).collect();
        // Added by hand, so not paired; and nothing is known of its disk.
        assert_eq!(
            outcomes,
            [Passed, ValidationOutcome::Failed, Warning, Passed, Warning]
        );
        assert!(
            checks[1].1.ends_with("it is offline; it is not paired."),
            "{}",
            checks[1].1
        );
        assert!(
            checks[0].1.starts_with("Items: 2. Files to package: 1."),
            "{}",
            checks[0].1
        );
        assert!(!format!("{checks:?}").contains("s3cret-value"));
        assert_eq!(
            start_blocker(ws.state(), Some(&destination)),
            Some(StartBlocker::ValidationFailed)
        );

        pair(&mut ws);
        assert_eq!(validate(&mut ws, &destination)[1].0, Passed);
        // Nothing failed and the package was read back, so the file no longer blocks.
        assert!(ws.state().validation.written);
        // Nothing else blocks, and what was never checked still does, each on its own.
        assert_eq!(
            start_blocker(ws.state(), Some(&destination)),
            Some(StartBlocker::DependenciesNotChecked)
        );
        let mut state = ws.state().clone();
        state.dependencies_checked = true;
        assert_eq!(
            start_blocker(&state, Some(&destination)),
            Some(StartBlocker::ConflictsNotChecked)
        );

        let this = ws.state().devices[0].id.clone();
        let own = validate(&mut ws, &this)[1].clone();
        assert_eq!(own.0, ValidationOutcome::Failed);
        assert!(own.1.contains("cannot be its own destination"), "{}", own.1);
    }

    fn packages(folder: &Path) -> Vec<String> {
        let Ok(found) = std::fs::read_dir(folder.join("packages")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = found
            .map(|e| e.expect("entry").file_name().into_string().expect("name"))
            .collect();
        names.sort();
        names
    }

    fn files_under(dir: &Path) -> Vec<Vec<u8>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).expect("list") {
            let path = entry.expect("entry").path();
            match path.is_dir() {
                true => found.extend(files_under(&path)),
                false => found.push(std::fs::read(path).expect("read")),
            }
        }
        found
    }

    #[test]
    fn a_job_is_given_the_validated_run_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.set_flag(SettingFlag::ExportSecrets, true);
        validate_with(&mut ws, &destination, true);

        assert!(ws.validated("another").is_none());
        let (plan, package) = ws.validated(&destination).expect("validated");
        assert_eq!(plan.destination.id.as_str(), destination);
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].name(), "EDITOR");
        assert!(plan.include_secrets, "the run's authorization");
        assert!(Path::new(&package).is_absolute(), "{package}");
        // Until the job is saved the run keeps both, and another path ends nothing.
        assert!(!ws.hand_over("another"));
        assert!(ws.state().validation.written);

        assert!(ws.hand_over(&package));
        assert!(!ws.state().validation.written);
        assert!(ws.validated(&destination).is_none());
        assert!(!ws.hand_over(&package), "only once");

        // The job's package outlives the run and the app; the next run of the same
        // name takes another folder, which goes when it is abandoned.
        validate_with(&mut ws, &destination, true);
        assert_eq!(packages(dir.path()).len(), 2);
        drop(ws);
        assert_eq!(packages(dir.path()), ["work.mxpkg"]);
        assert!(Path::new(&package).is_dir());
    }

    #[test]
    fn a_change_after_validation_leaves_no_plan_to_take() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        let id = ws
            .state()
            .items
            .iter()
            .find(|i| i.selected)
            .map(|i| i.id.clone())
            .expect("selected");
        let changes: [&dyn Fn(&mut LocalWorkspace); 7] = [
            &|ws| ws.set_method(&id, Some(Method::Skip)),
            &|ws| ws.toggle_item(&id),
            &|ws| ws.set_selected(std::slice::from_ref(&id), false),
            &|ws| ws.clear_selection(),
            &|ws| ws.set_flag(SettingFlag::ExportSecrets, false),
            &|ws| {
                ws.apply_recommended_methods();
            },
            &|ws| ws.restore_settings(ws.state().settings.clone()),
        ];
        for (n, change) in changes.iter().enumerate() {
            ws.clear_selection();
            ws.set_flag(SettingFlag::ExportSecrets, true);
            pick(&mut ws, "EDITOR", Method::Export);
            validate_with(&mut ws, &destination, true);
            assert!(ws.written.is_some(), "{n}");
            change(&mut ws);
            assert!(ws.validated(&destination).is_none(), "{n}");
        }

        // A new scan, before it has finished, and then the destination's removal.
        ws.set_flag(SettingFlag::ExportSecrets, true);
        validate_with(&mut ws, &destination, true);
        let this = ws.state().devices[0].id.clone();
        ws.start_scan(&this);
        assert!(ws.validated(&destination).is_none(), "scanning");
        scan(&mut ws);
        validate_with(&mut ws, &destination, true);
        assert!(ws.written.is_some());
        ws.untrust_device(&destination);
        assert!(ws.validated(&destination).is_none(), "removed");
    }

    /// Q-023: one folder for the run, gone when the run is replaced or abandoned.
    #[test]
    fn validation_keeps_one_package_in_the_store() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.set_flag(SettingFlag::ExportSecrets, true);

        let checks = validate_with(&mut ws, &destination, true);
        assert_eq!(checks[3].0, ValidationOutcome::Passed, "{}", checks[3].1);
        assert!(checks[3].1.contains("Encrypted: 1;"), "{}", checks[3].1);
        assert!(ws.state().validation.written);
        assert_eq!(packages(dir.path()), ["work.mxpkg"]);
        let files = files_under(&dir.path().join("packages"));
        for secret in ["s3cret-value", "correct horse battery"] {
            let hit = |f: &Vec<u8>| f.windows(secret.len()).any(|w| w == secret.as_bytes());
            assert!(!files.iter().any(hit), "{secret}");
        }

        // The next run replaces it under the same name.
        validate_with(&mut ws, &destination, true);
        assert_eq!(packages(dir.path()), ["work.mxpkg"]);

        ws.reset_validation();
        assert!(packages(dir.path()).is_empty());

        validate_with(&mut ws, &destination, true);
        ws.set_store_path(dir.path().join("elsewhere").display().to_string());
        assert!(packages(dir.path()).is_empty());

        ws = in_folder(dir.path(), ws);
        validate_with(&mut ws, &destination, true);
        assert_eq!(packages(dir.path()), ["work.mxpkg"]);
        drop(ws);
        assert!(packages(dir.path()).is_empty());
    }

    /// A run reset while the package is being written leaves nothing behind.
    #[test]
    fn a_package_nobody_waits_for_is_removed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        let request = PackageRequest {
            include_secrets: false,
            name: "work",
            passphrase: "",
            backup: None,
        };
        ws.start_validation(Some(&destination), request);
        assert_eq!(ws.state().validation.status, RunStatus::Running);
        assert!(!ws.state().validation.written);
        ws.reset_validation();

        // The writer may still be creating the folder, so wait for it to go.
        let started = Instant::now();
        std::thread::sleep(Duration::from_millis(200));
        while !packages(dir.path()).is_empty() {
            assert!(started.elapsed() < Duration::from_secs(30), "left behind");
            std::thread::sleep(Duration::from_millis(20));
        }
        ws.advance(0);
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
    }

    #[test]
    fn closing_waits_for_the_writer_and_removes_its_package() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.set_flag(SettingFlag::ExportSecrets, true);
        // An encrypted entry makes the writer derive a key, so it is still at work.
        adapter.plain.store(false, Ordering::SeqCst);
        scan(&mut ws);
        pick(&mut ws, "EDITOR", Method::Export);
        let request = PackageRequest {
            include_secrets: true,
            name: "work",
            passphrase: "correct horse battery",
            backup: None,
        };
        ws.start_validation(Some(&destination), request);
        assert_eq!(ws.state().validation.status, RunStatus::Running);

        drop(ws);

        // The store exists by now only because the writer finished.
        assert!(dir.path().join("packages").exists());
        assert!(packages(dir.path()).is_empty());
    }

    #[test]
    fn a_package_that_cannot_be_written_fails_the_check() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.set_flag(SettingFlag::ExportSecrets, true);
        let refused = |ws: &mut LocalWorkspace, name, passphrase, why: &str| {
            let request = PackageRequest {
                include_secrets: true,
                name,
                passphrase,
                backup: None,
            };
            ws.start_validation(Some(&destination), request);
            let run = &ws.state().validation;
            assert_eq!(run.status, RunStatus::Done);
            assert!(!run.written);
            assert_eq!(run.checks[3].outcome, ValidationOutcome::Failed);
            assert!(
                run.checks[3].detail.contains(why),
                "{}",
                run.checks[3].detail
            );
            assert!(packages(dir.path()).is_empty());
        };

        refused(&mut ws, "work", "short", "cannot be encrypted");
        refused(&mut ws, "", "correct horse battery", "has no name");
        ws.set_store_path(String::new());
        refused(
            &mut ws,
            "work",
            "correct horse battery",
            "Choose a package store",
        );
        ws.set_store_path("relative".to_owned());
        refused(&mut ws, "work", "correct horse battery", "not a full path");
    }

    /// A secret is packaged only with both the run's authorization and the app-wide
    /// permission, and its value reaches no check.
    #[test]
    fn a_secret_needs_both_authorizations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        let contents = |ws: &mut LocalWorkspace, include| {
            let checks = validate_with(ws, &destination, include);
            assert!(!format!("{checks:?}").contains("s3cret-value"));
            checks[0].clone()
        };

        let (outcome, why) = contents(&mut ws, true);
        assert_eq!(outcome, ValidationOutcome::Failed);
        assert!(why.contains("is off in Settings"), "{why}");

        ws.set_flag(SettingFlag::ExportSecrets, true);
        let (outcome, why) = contents(&mut ws, false);
        assert_eq!(outcome, ValidationOutcome::Failed);
        assert!(why.contains("not included in this package"), "{why}");

        let (outcome, detail) = contents(&mut ws, true);
        assert_eq!(outcome, ValidationOutcome::Passed);
        assert!(
            detail.ends_with("Secrets included, to be encrypted: 1."),
            "{detail}"
        );

        // Withdrawing the permission ends the run made under it.
        ws.set_flag(SettingFlag::ExportSecrets, false);
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
        ws.set_flag(SettingFlag::ExportSecrets, true);
        contents(&mut ws, true);
        ws.reset_settings();
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
    }

    #[test]
    fn free_space_is_only_judged_as_far_as_it_is_known() {
        use ValidationOutcome::{Failed, Passed, Warning};
        let outcome = |free, need| space_check(free, need).outcome;
        assert_eq!(outcome(None, 1), Warning);
        assert_eq!(outcome(Some(1), 1024), Passed);
        // Under the next whole GB, the disk may still hold it.
        assert_eq!(outcome(Some(0), 1), Warning);
        assert_eq!(outcome(Some(1), 2047), Warning);
        assert_eq!(outcome(Some(1), 2048), Failed);
        assert_eq!(outcome(Some(0), 1024), Failed);
    }

    #[test]
    fn a_long_list_of_names_is_cut_short() {
        let names: Vec<_> = ["a", "b", "c", "d", "e"].map(str::to_owned).into();
        assert_eq!(some_of(&names[..3]), "a, b, c");
        assert_eq!(some_of(&names), "a, b, c and 2 more");
    }

    #[test]
    fn validation_uses_the_stored_free_space() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        adapter.plain.store(true, Ordering::SeqCst);
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        pick(&mut ws, "EDITOR", Method::Export);
        ws.state.devices[1].free_gb = Some(1);
        assert_eq!(
            validate(&mut ws, &destination)[2].0,
            ValidationOutcome::Passed
        );
    }

    #[test]
    fn validation_fails_and_says_why() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        let why = |ws: &mut LocalWorkspace, destination: &str| {
            let checks = validate(ws, destination);
            assert_eq!(checks[0].0, ValidationOutcome::Failed);
            checks[0].1.clone()
        };
        assert_eq!(
            why(&mut ws, &destination),
            "Nothing is selected to package."
        );
        let id = item(&ws, "a").id.clone();
        ws.toggle_item(&id);
        assert_eq!(why(&mut ws, &destination), "a: no method is chosen.");
        assert_eq!(why(&mut ws, "nowhere"), "Choose a destination.");

        ws.clear_selection();
        pick(&mut ws, "EDITOR", Method::Export);
        assert_eq!(
            why(&mut ws, &destination),
            "May hold a secret, and private keys and saved credentials are not included \
             in this package, so include them or deselect: EDITOR."
        );

        ws.clear_selection();
        pick(&mut ws, "a", Method::Guided);
        adapter.applications.store(true, Ordering::SeqCst);
        scan(&mut ws);
        assert_eq!(
            why(&mut ws, &destination),
            "Kept from an earlier scan, so scan again or deselect: a."
        );

        ws.reset_scan();
        assert_eq!(why(&mut ws, &destination), "Scan this computer first.");
    }

    type Change<'a> = &'a dyn Fn(&mut LocalWorkspace);

    #[test]
    fn any_change_to_what_would_be_packaged_ends_the_validation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adapter = Failing::new();
        let (mut ws, destination) = with_destination(&adapter, dir.path());
        let id = pick(&mut ws, "a", Method::Guided);
        let ids = [id.clone()];
        let changes: [(&str, Change); 9] = [
            ("toggle", &|ws| ws.toggle_item(&id)),
            ("set selected", &|ws| ws.set_selected(&ids, true)),
            ("recommended", &|ws| {
                ws.select_recommended();
            }),
            ("clear", &|ws| ws.clear_selection()),
            ("method", &|ws| ws.set_method(&id, None)),
            ("recommended methods", &|ws| {
                ws.apply_recommended_methods();
            }),
            ("rescan", &|ws| {
                scan(ws);
            }),
            ("reset scan", &|ws| ws.reset_scan()),
            ("remove trust", &|ws| {
                ws.untrust_device(&destination);
            }),
        ];
        for (what, change) in changes {
            validate(&mut ws, &destination);
            change(&mut ws);
            assert_eq!(ws.state().validation.status, RunStatus::Idle, "{what}");
        }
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
