//! The workspace the UI prototype shows until the engine feeds it (ADR 0001): the
//! Dashboard mockup's data (`design/mockups/Dashboard.dc.html`, `this.props.s`), moved on
//! once a second as the shell mockup's `tick()` does (`Main.dc.html`). Everything here is
//! simulated, and the UI says so.

use super::device_registry::parse_manual_address;
use super::workspace::DISCOVERY_STEPS;
use super::workspace::{
    ActivityEvent, AgentSummary, BackupSummary, CHECKPOINT_CHECKS, CatalogItem, CategoryKind,
    CheckOutcome, Conflict, ConflictResolution, Decision, DepState, Dependency, DeviceDetails,
    DeviceKind, DeviceRole, DeviceSummary, DiagnosticCheck, Diagnostics, EventKind, FoundDevice,
    ImportablePackage, ItemOutcome, JobRun, JobStatus, JobSummary, Method, Metric, Metrics,
    NewDevice, NewDeviceError, Notice, Notification, NotificationKind, PackageRequest,
    PackageSummary, PackageValidation, PairingRequest, PermissionRisk, PluginAction,
    PluginPermission, PluginRuntime, PluginSummary, PluginTrust, PluginUpdate, Priority, Risk,
    RunStatus, Scan, ScanCategory, Setting, SettingFlag, Settings, StartBlocker, Support,
    TargetPage, Validation, ValidationCheck, ValidationOutcome, Volume, Workspace, WorkspaceState,
    active_conflicts, format_size, is_finished, is_recoverable, item_outcome, job_results,
    needed_dependencies, safest, start_blocker,
};

/// The job the wizard follows at first (`focusJob`): it moves 2.2% a second, others 0.8%.
const FOCUS_JOB: &str = "MX-2041";
/// Retry's toast (`retryItem`).
const RETRY_SUCCEEDED: &str = "Retry succeeded (simulated). Item re-verified.";
/// The id the mockup gives the migration the wizard starts (`startJob`).
const NEW_JOB: &str = "MX-2044";
const FOCUS_RATE: f32 = 2.2;
const RATE: f32 = 0.8;
/// The activity list keeps the newest 12 events.
const ACTIVITY_LIMIT: usize = 12;
/// The simulated clock at tick 0, in seconds after midnight: 14:32, one minute after the
/// newest fixture event. New events are stamped from it, so the timeline stays in order
/// (the mockup uses the real clock).
/// The mockup's PC: 32 GB of RAM, agent 0.9.2.
const RAM_TOTAL_GB: u32 = 32;
const AGENT_VERSION: &str = "0.9.2";
/// The wizard's destination (`w.dst`, device d3).
const DESTINATION: &str = "WORKSTATION-NEW";
const CLOCK_START: u64 = 14 * 3600 + 32 * 60;

struct DeviceFixture {
    id: &'static str,
    name: &'static str,
    kind: DeviceKind,
    role: DeviceRole,
    address: &'static str,
    connection: &'static str,
    online: bool,
    os: &'static str,
    build: &'static str,
    agent: &'static str,
    snapshot: &'static str,
    /// The first disk's size less its use, in GB.
    free_gb: u64,
    seen: &'static str,
}

struct PackageFixture {
    id: &'static str,
    name: &'static str,
    source: &'static str,
    size_mb: u64,
    created: &'static str,
    items: u32,
    validation: Validation,
    compatibility: &'static str,
    location: &'static str,
    hash: &'static str,
}

/// What Details shows about a fixture device (`selDevice`'s fields the summary rows do
/// not carry), verbatim from the mockup's device objects.
struct DetailsFixture {
    id: &'static str,
    cpu: &'static str,
    ram: &'static str,
    gpu: &'static str,
    /// (label, kind, size GB, used GB), primary first.
    volumes: &'static [(&'static str, &'static str, u64, u64)],
    apps: u32,
    /// An update waiting for a restart, `No` when none.
    pending_restart: &'static str,
}

const DETAILS: [DetailsFixture; 6] = [
    DetailsFixture {
        id: "d1",
        cpu: "Intel Core i7-8700 (6C/12T)",
        ram: "16 GB DDR4",
        gpu: "NVIDIA GTX 1060 6 GB",
        volumes: &[("C:", "SSD", 512, 318), ("D:", "HDD", 1000, 412)],
        apps: 142,
        pending_restart: "Yes (KB5034441)",
    },
    DetailsFixture {
        id: "d2",
        cpu: "Intel Core i5-1235U (10C/12T)",
        ram: "16 GB LPDDR5",
        gpu: "Intel Iris Xe",
        volumes: &[("C:", "NVMe", 512, 241)],
        apps: 98,
        pending_restart: "No",
    },
    DetailsFixture {
        id: "d3",
        cpu: "AMD Ryzen 7 7700 (8C/16T)",
        ram: "32 GB DDR5",
        gpu: "NVIDIA RTX 4070",
        volumes: &[("C:", "NVMe", 1000, 86)],
        apps: 61,
        pending_restart: "No",
    },
    DetailsFixture {
        id: "d4",
        cpu: "AMD Ryzen 9 7950X (16C/32T)",
        ram: "64 GB DDR5",
        gpu: "NVIDIA RTX 4080",
        volumes: &[("C:", "NVMe", 2000, 410)],
        apps: 74,
        pending_restart: "No",
    },
    DetailsFixture {
        id: "d5",
        cpu: "—",
        ram: "—",
        gpu: "—",
        volumes: &[("\\\\NAS-DS920\\migratex", "RAID 5", 8000, 3100)],
        apps: 0,
        pending_restart: "No",
    },
    DetailsFixture {
        id: "d6",
        cpu: "—",
        ram: "—",
        gpu: "—",
        volumes: &[("E:", "USB SSD", 1000, 214)],
        apps: 0,
        pending_restart: "No",
    },
];

struct EventFixture {
    time: &'static str,
    text: &'static str,
    kind: EventKind,
    reference: &'static str,
}

/// A fixture job (`jobs` in `Main.dc.html`), verbatim.
struct JobFixture {
    id: &'static str,
    title: &'static str,
    /// Device ids (`src`, `dst`) and when it started (`started`).
    source: &'static str,
    destination: &'static str,
    started: &'static str,
    status: JobStatus,
    pct: f32,
    checkpoint: u32,
    items: &'static [(&'static str, Method)],
    transfer: &'static str,
    elapsed: u64,
    reason: Option<&'static str>,
}

const DEVICES: [DeviceFixture; 6] = [
    DeviceFixture {
        id: "d1",
        name: "WORKSTATION-OLD",
        kind: DeviceKind::Desktop,
        role: DeviceRole::Source,
        address: "192.168.1.24",
        connection: "LAN",
        online: true,
        os: "Windows 10 Pro 22H2",
        build: "19045.4780",
        agent: "Running · v0.9.2",
        snapshot: "SNAP-0412 · today 13:48",
        free_gb: 194,
        seen: "Now",
    },
    DeviceFixture {
        id: "d2",
        name: "DEV-LAPTOP-2022",
        kind: DeviceKind::Laptop,
        role: DeviceRole::Source,
        address: "192.168.1.37",
        connection: "Wi-Fi",
        online: false,
        os: "Windows 11 Home 22H2",
        build: "22621.3880",
        agent: "On demand",
        snapshot: "SNAP-0388 · 3 Dec 09:10 (stale)",
        free_gb: 271,
        seen: "Yesterday 18:40",
    },
    DeviceFixture {
        id: "d3",
        name: "WORKSTATION-NEW",
        kind: DeviceKind::Desktop,
        role: DeviceRole::Destination,
        address: "192.168.1.41",
        connection: "LAN",
        online: true,
        os: "Windows 11 Pro 23H2",
        build: "22631.4460",
        agent: "Started for this session",
        snapshot: "SNAP-0413 · today 13:50",
        free_gb: 914,
        seen: "Now",
    },
    DeviceFixture {
        id: "d4",
        name: "STUDIO-PC",
        kind: DeviceKind::Desktop,
        role: DeviceRole::Destination,
        address: "169.254.18.5",
        connection: "Direct",
        online: true,
        os: "Windows 11 Pro 23H2",
        build: "22631.4460",
        agent: "Installed · v0.9.2",
        snapshot: "SNAP-0409 · 2 Dec 16:22",
        free_gb: 1590,
        seen: "Now",
    },
    DeviceFixture {
        id: "d5",
        name: "NAS-DS920",
        kind: DeviceKind::Server,
        role: DeviceRole::Storage,
        address: "192.168.1.5",
        connection: "Network Drive",
        online: true,
        os: "DSM 7.2 (SMB share)",
        build: "—",
        agent: "Not applicable",
        snapshot: "—",
        free_gb: 4900,
        seen: "Now",
    },
    DeviceFixture {
        id: "d6",
        name: "SAMSUNG-T7 (E:)",
        kind: DeviceKind::Drive,
        role: DeviceRole::Storage,
        address: "USB 3.2",
        connection: "External SSD",
        online: true,
        os: "exFAT volume",
        build: "—",
        agent: "Not applicable",
        snapshot: "—",
        free_gb: 786,
        seen: "Now",
    },
];

/// A host discovery answer (`found`): announced itself, not yet paired.
struct FoundFixture {
    id: &'static str,
    name: &'static str,
    os: &'static str,
    connection: &'static str,
    address: &'static str,
    agent: &'static str,
    compatible: bool,
}

const FOUND: [FoundFixture; 3] = [
    FoundFixture {
        id: "f1",
        name: "HOME-DESKTOP",
        os: "Windows 10 Home",
        connection: "LAN",
        address: "192.168.1.58",
        agent: "Not installed",
        compatible: true,
    },
    FoundFixture {
        id: "f2",
        name: "SURFACE-PRO-9",
        os: "Windows 11 Pro",
        connection: "Wi-Fi",
        address: "192.168.1.63",
        agent: "Installed · v0.9.1",
        compatible: true,
    },
    FoundFixture {
        id: "f3",
        name: "Unidentified host",
        os: "Unknown",
        connection: "LAN",
        address: "192.168.1.77",
        agent: "—",
        compatible: false,
    },
];

const PACKAGES: [PackageFixture; 5] = [
    PackageFixture {
        id: "p1",
        name: "dev-workstation-2026-11",
        source: "WORKSTATION-OLD",
        size_mb: 41200,
        created: "29 Nov 2026 22:14",
        items: 14,
        validation: Validation::Valid,
        compatibility: "Windows 11 22H2 and newer",
        location: "E:\\MigrateX\\packages",
        hash: "9f3a…c71e",
    },
    PackageFixture {
        id: "p2",
        name: "documents-only",
        source: "WORKSTATION-OLD",
        size_mb: 38900,
        created: "21 Nov 2026 10:02",
        items: 1,
        validation: Validation::Valid,
        compatibility: "Any Windows 10 or 11",
        location: "E:\\MigrateX\\packages",
        hash: "41be…0d92",
    },
    PackageFixture {
        id: "p3",
        name: "laptop-baseline-2026-10",
        source: "DEV-LAPTOP-2022",
        size_mb: 12400,
        created: "18 Oct 2026 19:40",
        items: 9,
        validation: Validation::Unverified,
        compatibility: "Not checked for current destinations",
        location: "\\\\NAS-DS920\\migratex",
        hash: "b802…5e13",
    },
    PackageFixture {
        id: "p4",
        name: "studio-pc-config",
        source: "STUDIO-PC",
        size_mb: 1100,
        created: "2 Dec 2026 16:30",
        items: 6,
        validation: Validation::Failed,
        compatibility: "Blocked: integrity check failed",
        location: "E:\\MigrateX\\packages",
        hash: "mismatch at chunk 7",
    },
    PackageFixture {
        id: "p5",
        name: "office-onboarding-2026-09",
        source: "WORKSTATION-OLD",
        size_mb: 6800,
        created: "9 Sep 2026 08:55",
        items: 5,
        validation: Validation::Valid,
        compatibility: "Windows 11 and newer",
        location: "\\\\NAS-DS920\\migratex",
        hash: "c1d7…a049",
    },
];

/// Packages a connected drive offers to import (`FOUND`): two files in the incoming
/// folder on the Samsung drive.
const IMPORTABLE: [(&str, &str, u64); 2] = [
    (
        "client-handover-2026-11",
        "SAMSUNG-T7 (E:)\\MigrateX\\incoming",
        3200,
    ),
    (
        "ci-runner-baseline",
        "SAMSUNG-T7 (E:)\\MigrateX\\incoming",
        9100,
    ),
];

/// Destination backups (`backups`).
const BACKUPS: [(&str, &str, &str); 3] = [
    (
        "MX-2039 destination backup",
        "WORKSTATION-NEW · 14.2 GB · expires in 24 days",
        "Kept",
    ),
    (
        "MX-2037 destination backup",
        "WORKSTATION-NEW · 2.1 GB · expires in 3 days",
        "Expiring soon",
    ),
    (
        "MX-2035 partial staging data",
        "WORKSTATION-NEW · 0.4 GB · from a cancelled job",
        "Orphaned",
    ),
];
const ACTIVITY: [EventFixture; 7] = [
    EventFixture {
        time: "14:31",
        text: "MX-2038 interrupted at 61%. Checkpoint cp-12 saved.",
        kind: EventKind::Err,
        reference: "MX-2038",
    },
    EventFixture {
        time: "14:20",
        text: "MX-2042 and MX-2043 added to the queue.",
        kind: EventKind::Info,
        reference: "Queue",
    },
    EventFixture {
        time: "14:02",
        text: "MX-2041 started: Dev workstation to STUDIO-PC.",
        kind: EventKind::Info,
        reference: "MX-2041",
    },
    EventFixture {
        time: "13:52",
        text: "Package laptop-baseline-2026-10 flagged as Unverified.",
        kind: EventKind::Warn,
        reference: "Packages",
    },
    EventFixture {
        time: "10:02",
        text: "MX-2040 completed. 12,480 files verified.",
        kind: EventKind::Ok,
        reference: "MX-2040",
    },
    EventFixture {
        time: "09:10",
        text: "MX-2040 started: Documents to NAS-DS920.",
        kind: EventKind::Info,
        reference: "MX-2040",
    },
    EventFixture {
        time: "Yesterday",
        text: "MX-2039 completed with 2 warnings.",
        kind: EventKind::Warn,
        reference: "MX-2039",
    },
];
const JOBS: [JobFixture; 9] = {
    use Method::{Copy, Dump, Export, Guided, Reinstall};
    [
        JobFixture {
            id: "MX-2041",
            title: "Dev workstation to STUDIO-PC",
            source: "d1",
            destination: "d4",
            started: "Today 14:02",
            status: JobStatus::Running,
            pct: 43.0,
            checkpoint: 40,
            items: &[
                ("vscode", Reinstall),
                ("git", Reinstall),
                ("docker", Reinstall),
                ("pg", Dump),
                ("docs", Copy),
            ],
            transfer: "Direct PC-to-PC",
            elapsed: 1260,
            reason: None,
        },
        JobFixture {
            id: "MX-2042",
            title: "Browser profiles to WORKSTATION-NEW",
            source: "d2",
            destination: "d3",
            started: "Queued 14:20",
            status: JobStatus::Queued,
            pct: 0.0,
            checkpoint: 0,
            items: &[("chrome", Export), ("terminal", Export)],
            transfer: "LAN",
            elapsed: 0,
            reason: None,
        },
        JobFixture {
            id: "MX-2043",
            title: "Documents archive to NAS",
            source: "d1",
            destination: "d5",
            started: "Queued 14:22",
            status: JobStatus::Queued,
            pct: 0.0,
            checkpoint: 0,
            items: &[("docs", Copy)],
            transfer: "Network Drive",
            elapsed: 0,
            reason: None,
        },
        JobFixture {
            id: "MX-2040",
            title: "Documents to NAS-DS920",
            source: "d1",
            destination: "d5",
            started: "Today 09:10",
            status: JobStatus::Completed,
            pct: 100.0,
            checkpoint: 100,
            items: &[("docs", Copy)],
            transfer: "Network Drive",
            elapsed: 2410,
            reason: None,
        },
        JobFixture {
            id: "MX-2039",
            title: "Laptop baseline to WORKSTATION-NEW",
            source: "d2",
            destination: "d3",
            started: "Yesterday 20:44",
            status: JobStatus::CompletedWithWarnings,
            pct: 100.0,
            checkpoint: 100,
            items: &[
                ("vscode", Reinstall),
                ("git", Reinstall),
                ("python", Export),
                ("chrome", Export),
            ],
            transfer: "LAN",
            elapsed: 3320,
            reason: None,
        },
        JobFixture {
            id: "MX-2038",
            title: "Studio PC config restore",
            source: "d1",
            destination: "d4",
            started: "Yesterday 16:30",
            status: JobStatus::Interrupted,
            pct: 61.0,
            checkpoint: 60,
            items: &[
                ("vscode", Reinstall),
                ("rust", Reinstall),
                ("projects", Copy),
            ],
            transfer: "Direct PC-to-PC",
            elapsed: 1980,
            reason: Some("Destination connection lost at 61% (cable unplugged)."),
        },
        JobFixture {
            id: "MX-2037",
            title: "Office onboarding",
            source: "d1",
            destination: "d3",
            started: "2 Dec 11:05",
            status: JobStatus::Completed,
            pct: 100.0,
            checkpoint: 100,
            items: &[("office", Guided), ("terminal", Export)],
            transfer: "External SSD",
            elapsed: 1150,
            reason: None,
        },
        JobFixture {
            id: "MX-2036",
            title: "Rust toolchain retry",
            source: "d1",
            destination: "d4",
            started: "1 Dec 15:48",
            status: JobStatus::Failed,
            pct: 22.0,
            checkpoint: 20,
            items: &[("rust", Reinstall)],
            transfer: "LAN",
            elapsed: 540,
            reason: Some("Build Tools installer download refused (offline mode)."),
        },
        JobFixture {
            id: "MX-2035",
            title: "Settings only",
            source: "d2",
            destination: "d3",
            started: "30 Nov 10:12",
            status: JobStatus::Cancelled,
            pct: 12.0,
            checkpoint: 10,
            items: &[("terminal", Export), ("psprofile", Export)],
            transfer: "LAN",
            elapsed: 90,
            reason: None,
        },
    ]
};
const PLUGIN_UPDATES: [(&str, &str); 1] = [("docker-image-exporter", "0.3.1-beta")];

/// One notification fixture (`notifs` in `Notifications.dc.html`), minus the derived
/// fields (`fw`, `bg`, the labels the `mk` view helper computes).
struct NotifFixture {
    id: &'static str,
    kind: NotificationKind,
    priority: Priority,
    title: &'static str,
    body: &'static str,
    time: &'static str,
    unread: bool,
    pinned: bool,
    target: (TargetPage, &'static str),
}

/// The Notifications page's rows (`notifs`), verbatim, newest last.
const NOTIFS: [NotifFixture; 10] = [
    NotifFixture {
        id: "n1",
        kind: NotificationKind::Job,
        priority: Priority::High,
        title: "Job MX-2038 interrupted",
        body: "Destination connection lost at 61%. Checkpoint cp-12 is available for recovery.",
        time: "14:31",
        unread: true,
        pinned: true,
        target: (TargetPage::Migration, "recovery"),
    },
    NotifFixture {
        id: "n2",
        kind: NotificationKind::System,
        priority: Priority::High,
        title: "Backup volume at 82% capacity",
        body: "E:\\MigrateX has 168 GB free. New migrations need up to 210 GB for backups.",
        time: "14:10",
        unread: true,
        pinned: false,
        target: (TargetPage::Settings, ""),
    },
    NotifFixture {
        id: "n3",
        kind: NotificationKind::Package,
        priority: Priority::Medium,
        title: "Package has never been validated",
        body: "laptop-baseline-2026-10 is Unverified. Validate it before using it on a new destination.",
        time: "13:52",
        unread: true,
        pinned: false,
        target: (TargetPage::Packages, ""),
    },
    NotifFixture {
        id: "n4",
        kind: NotificationKind::Device,
        priority: Priority::Medium,
        title: "DEV-LAPTOP-2022 went offline",
        body: "Last seen yesterday 18:40 over Wi-Fi. Its scan snapshot is now stale.",
        time: "Yesterday",
        unread: true,
        pinned: false,
        target: (TargetPage::Devices, "manager"),
    },
    NotifFixture {
        id: "n5",
        kind: NotificationKind::Plugin,
        priority: Priority::Low,
        title: "Plugin update available",
        body: "docker-image-exporter 0.3.1-beta. Updates are never installed without your approval.",
        time: "Yesterday",
        unread: false,
        pinned: false,
        target: (TargetPage::Plugins, ""),
    },
    NotifFixture {
        id: "n6",
        kind: NotificationKind::Job,
        priority: Priority::Medium,
        title: "MX-2039 completed with warnings",
        body: "2 warnings: Python virtualenvs skipped, Chrome extensions need sign-in.",
        time: "Yesterday",
        unread: false,
        pinned: false,
        target: (TargetPage::Reports, ""),
    },
    NotifFixture {
        id: "n7",
        kind: NotificationKind::Job,
        priority: Priority::Low,
        title: "MX-2040 completed",
        body: "38.4 GB copied and verified (12,480 files).",
        time: "Today 10:02",
        unread: false,
        pinned: false,
        target: (TargetPage::Reports, ""),
    },
    NotifFixture {
        id: "n8",
        kind: NotificationKind::Device,
        priority: Priority::Low,
        title: "WORKSTATION-NEW paired",
        body: "Trusted over LAN. Agent starts on demand only.",
        time: "2 Dec",
        unread: false,
        pinned: false,
        target: (TargetPage::Devices, "manager"),
    },
    NotifFixture {
        id: "n9",
        kind: NotificationKind::System,
        priority: Priority::Low,
        title: "Agent updated to v0.9.2",
        body: "Release notes: faster checkpoint writes, Thai path fixes.",
        time: "1 Dec",
        unread: false,
        pinned: false,
        target: (TargetPage::Settings, ""),
    },
    NotifFixture {
        id: "n10",
        kind: NotificationKind::System,
        priority: Priority::Low,
        title: "Scheduled diagnostics passed",
        body: "Read-only diagnostics on WORKSTATION-OLD found no blocking issues.",
        time: "30 Nov",
        unread: false,
        pinned: false,
        target: (TargetPage::Devices, "diagnostics"),
    },
];

macro_rules! perms {
    ($([$id:expr, $label:expr, $risk:ident, $granted:literal]),* $(,)?) => {
        vec![$(PluginPermission {
            id: $id.to_string(),
            label: $label.to_string(),
            risk: PermissionRisk::$risk,
            granted: $granted,
        }),*]
    };
}

/// The Plugin Manager's plugins (`plugins` in `Plugins.dc.html`), verbatim: four
/// installed (one disabled with both permissions ungranted, one with an update), three
/// in the marketplace. `dependencies` is the drawer's special case: `pl1` and `pl3`
/// name their detected tools, the rest get `None`.
fn plugins() -> Vec<PluginSummary> {
    vec![
        PluginSummary {
            id: "pl1".into(),
            name: "winget-installer".into(),
            description: "Reinstalls applications from winget and the local package cache.".into(),
            publisher: "MigrateX Core".into(),
            version: "1.4.2".into(),
            update: String::new(),
            runtime: PluginRuntime::NativeRust,
            trust: PluginTrust::Verified,
            channel: "Stable".into(),
            installed: true,
            enabled: true,
            pinned: true,
            permissions: perms![
                [
                    "a",
                    "Run installers with administrator approval per run",
                    High,
                    true
                ],
                ["b", "Read installed application list", Low, true],
            ],
            cpu_limit: 25,
            memory_limit_mb: 256,
            history: vec!["1.4.2".into(), "1.4.1".into(), "1.3.9".into()],
            dependencies: "winget 1.8 (detected)".into(),
        },
        PluginSummary {
            id: "pl2".into(),
            name: "vscode-extension-sync".into(),
            description: "Exports and restores VS Code settings and extensions.".into(),
            publisher: "MigrateX Core".into(),
            version: "0.8.0".into(),
            update: String::new(),
            runtime: PluginRuntime::WebAssembly,
            trust: PluginTrust::Verified,
            channel: "Stable".into(),
            installed: true,
            enabled: true,
            pinned: false,
            permissions: perms![
                ["a", "Read %APPDATA%\\Code", Low, true],
                ["b", "Write %APPDATA%\\Code", Medium, true],
            ],
            cpu_limit: 10,
            memory_limit_mb: 64,
            history: vec!["0.8.0".into(), "0.7.3".into()],
            dependencies: "None".into(),
        },
        PluginSummary {
            id: "pl3".into(),
            name: "postgres-dump".into(),
            description: "Consistent pg_dump and pg_restore with checkpointing.".into(),
            publisher: "MigrateX Core".into(),
            version: "2.1.0".into(),
            update: String::new(),
            runtime: PluginRuntime::ExternalProcess,
            trust: PluginTrust::Verified,
            channel: "Stable".into(),
            installed: true,
            enabled: true,
            pinned: true,
            permissions: perms![
                ["a", "Start pg_dump.exe and pg_restore.exe", Medium, true],
                ["b", "Connect to localhost:5432", Medium, true],
            ],
            cpu_limit: 40,
            memory_limit_mb: 512,
            history: vec!["2.1.0".into(), "2.0.4".into(), "2.0.0".into()],
            dependencies: "PostgreSQL client tools 16 (detected)".into(),
        },
        PluginSummary {
            id: "pl4".into(),
            name: "docker-image-exporter".into(),
            description: "Saves selected Docker images and volumes as archives.".into(),
            publisher: "Community \u{b7} harbor-labs".into(),
            version: "0.3.0-beta".into(),
            update: "0.3.1-beta".into(),
            runtime: PluginRuntime::ExternalProcess,
            trust: PluginTrust::Unverified,
            channel: "Beta".into(),
            installed: true,
            enabled: false,
            pinned: false,
            permissions: perms![
                ["a", "Start docker.exe", High, false],
                ["b", "Read Docker volume data", High, false],
            ],
            cpu_limit: 30,
            memory_limit_mb: 1024,
            history: vec!["0.3.0-beta".into(), "0.2.5".into()],
            dependencies: "None".into(),
        },
        PluginSummary {
            id: "pl5".into(),
            name: "jetbrains-settings".into(),
            description: "Exports IDE settings for IntelliJ, PyCharm and CLion.".into(),
            publisher: "MigrateX Core".into(),
            version: "1.0.3".into(),
            update: String::new(),
            runtime: PluginRuntime::WebAssembly,
            trust: PluginTrust::Verified,
            channel: "Stable".into(),
            installed: false,
            enabled: false,
            pinned: false,
            permissions: perms![["a", "Read %APPDATA%\\JetBrains", Low, false]],
            cpu_limit: 10,
            memory_limit_mb: 64,
            history: vec!["1.0.3".into()],
            dependencies: "None".into(),
        },
        PluginSummary {
            id: "pl6".into(),
            name: "wsl-distro-export".into(),
            description: "Exports WSL 2 distributions as tar archives.".into(),
            publisher: "MigrateX Core".into(),
            version: "0.9.0".into(),
            update: String::new(),
            runtime: PluginRuntime::ExternalProcess,
            trust: PluginTrust::Verified,
            channel: "Stable".into(),
            installed: false,
            enabled: false,
            pinned: false,
            permissions: perms![
                ["a", "Start wsl.exe", Medium, false],
                ["b", "Write archives to the package store", Low, false],
            ],
            cpu_limit: 30,
            memory_limit_mb: 512,
            history: vec!["0.9.0".into()],
            dependencies: "None".into(),
        },
        PluginSummary {
            id: "pl7".into(),
            name: "sql-server-backup".into(),
            description: "Native SQL Server backup and restore.".into(),
            publisher: "Community \u{b7} datakit".into(),
            version: "3.2.0".into(),
            update: String::new(),
            runtime: PluginRuntime::ExternalProcess,
            trust: PluginTrust::Unverified,
            channel: "Stable".into(),
            installed: false,
            enabled: false,
            pinned: false,
            permissions: perms![
                ["a", "Start sqlcmd.exe", Medium, false],
                ["b", "Network access to configured SQL hosts", High, false],
            ],
            cpu_limit: 30,
            memory_limit_mb: 512,
            history: vec!["3.2.0".into()],
            dependencies: "None".into(),
        },
    ]
}
const CPU: [f32; 30] = [
    28.214, 39.286, 37.143, 46.071, 47.5, 42.143, 40.714, 40.357, 35.357, 39.286, 34.286, 26.429,
    26.429, 23.214, 28.214, 31.786, 29.286, 22.5, 33.214, 37.857, 43.571, 44.286, 46.071, 46.429,
    44.286, 41.786, 37.143, 32.143, 38.571, 31.071,
];
const RAM: [f32; 30] = [
    61.429, 63.571, 64.286, 65.357, 65.714, 62.5, 62.857, 60.714, 63.214, 61.429, 61.786, 59.286,
    58.571, 59.286, 59.286, 58.571, 58.571, 60.357, 58.571, 63.571, 64.286, 62.143, 64.643, 65.0,
    63.214, 62.857, 63.214, 61.071, 62.857, 60.357,
];
const DISK: [f32; 30] = [
    21.786, 22.143, 19.643, 26.429, 28.571, 30.714, 18.929, 30.714, 23.929, 24.643, 13.571, 19.286,
    6.429, 3.571, 14.286, 8.929, 12.5, 16.429, 9.286, 18.214, 16.429, 23.571, 26.071, 29.643,
    31.786, 28.571, 18.214, 22.143, 16.071, 9.286,
];
const NETWORK: [f32; 30] = [
    80.0, 102.857, 91.429, 132.857, 117.143, 115.714, 121.429, 95.714, 110.0, 82.857, 75.714,
    81.429, 52.857, 47.143, 47.143, 70.0, 51.429, 80.0, 92.857, 105.714, 82.857, 114.286, 91.429,
    115.714, 122.857, 131.429, 95.714, 80.0, 77.143, 105.4,
];

/// Unread notifications in the fixture (`unread`).
/// The read-only diagnostics (`Diagnostics.dc.html` `CH`): title, outcome, and detail.
/// The first detail names the source's system; `{os}` and `{build}` stand for it.
const CHECKS: [(&str, CheckOutcome, &str); 8] = [
    (
        "Windows version and build",
        CheckOutcome::Passed,
        "{os} ({build}). Supported source for migration.",
    ),
    (
        "System drive health",
        CheckOutcome::Passed,
        "SMART status OK. Estimated health 96%, no reallocated sectors.",
    ),
    (
        "Free disk space",
        CheckOutcome::Passed,
        "Enough space to stage packages. Needs about 52 GB; 194 GB free.",
    ),
    (
        "MigrateX Agent version and protocol",
        CheckOutcome::Passed,
        "Agent v0.9.2, protocol 4. Compatible with the destination agent.",
    ),
    (
        "Registry and service inventory (HKLM)",
        CheckOutcome::Permission,
        "Read-only access to HKLM granted for this session. Values are listed, never modified.",
    ),
    (
        "Pending restart or Windows Update",
        CheckOutcome::Warning,
        "A restart is pending (KB5034441). Scan results stay accurate, but restart before restoring on this device.",
    ),
    (
        "Security software",
        CheckOutcome::Note,
        "Microsoft Defender real-time scanning is on. Hashing may be slower. No exclusions are added.",
    ),
    (
        "Network path to the other device",
        CheckOutcome::Passed,
        "Reachable at 1 Gbps, 2 ms round trip. Direct port 47600 is open.",
    ),
];
/// What the scan finds (`Main.dc.html` `catalog`): id, name, version, category, size
/// in MB, publisher, support, methods, recommended method, note.
type CatalogRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u64,
    &'static str,
    Support,
    &'static [Method],
    Option<Method>,
    &'static str,
);

const CATALOG: [CatalogRow; 17] = {
    use Method::{Copy, Dump, Export, Guided, Reinstall, Skip};
    use Support::{Full, None as Unsupported, Partial};
    [
        (
            "vscode",
            "Visual Studio Code",
            "1.92.2",
            "Application",
            412,
            "Microsoft",
            Full,
            &[Reinstall, Export, Copy, Skip],
            Some(Reinstall),
            "Reinstall with winget, then restore settings.json, keybindings and the extension list.",
        ),
        (
            "git",
            "Git for Windows",
            "2.46.0",
            "Application",
            310,
            "Git for Windows",
            Full,
            &[Reinstall, Export, Skip],
            Some(Reinstall),
            "Global .gitconfig restored. Stored credentials are never exported.",
        ),
        (
            "node",
            "Node.js (nvm-windows)",
            "20.16.0 LTS",
            "Dev environment",
            960,
            "OpenJS",
            Full,
            &[Reinstall, Export, Copy, Skip],
            Some(Reinstall),
            "Reinstall nvm-windows and the pinned Node versions. Global packages are re-resolved from the lockfile.",
        ),
        (
            "rust",
            "Rust toolchain (rustup)",
            "1.80.1 stable",
            "Dev environment",
            1900,
            "Rust Foundation",
            Full,
            &[Reinstall, Export, Skip],
            Some(Reinstall),
            "Reinstall rustup and toolchains, restore ~/.cargo/config.toml. target/ build output is excluded.",
        ),
        (
            "python",
            "Python 3.12 + virtualenvs",
            "3.12.4",
            "Dev environment",
            2300,
            "PSF",
            Partial,
            &[Reinstall, Export, Skip],
            Some(Export),
            "Virtualenvs are not relocatable. They are recreated from requirements.txt on the destination.",
        ),
        (
            "docker",
            "Docker Desktop",
            "4.33.1",
            "Application",
            1400,
            "Docker Inc.",
            Partial,
            &[Reinstall, Guided, Skip],
            Some(Reinstall),
            "Needs WSL 2. Images and volumes are not migrated unless exported separately.",
        ),
        (
            "pg",
            "PostgreSQL 16",
            "16.3",
            "Database",
            18400,
            "PostgreSQL Global Dev. Group",
            Partial,
            &[Dump, Guided, Skip],
            Some(Dump),
            "Copying the data directory is unsafe. Uses pg_dump / pg_restore from a consistent snapshot.",
        ),
        (
            "ps",
            "Adobe Photoshop 2024",
            "25.9",
            "Application",
            5200,
            "Adobe",
            Partial,
            &[Guided, Skip],
            Some(Guided),
            "Licensed software. Install from Creative Cloud and sign in to activate. Files cannot be copied.",
        ),
        (
            "office",
            "Microsoft 365 Apps",
            "16.0.17928",
            "Application",
            4300,
            "Microsoft",
            Partial,
            &[Guided, Skip],
            Some(Guided),
            "Account-based licence. Reinstall with the Office Deployment Tool and sign in.",
        ),
        (
            "chrome",
            "Google Chrome profile",
            "127.0",
            "Browser data",
            1100,
            "Google",
            Partial,
            &[Export, Copy, Skip],
            Some(Export),
            "Bookmarks, extensions and settings. Saved passwords are not exported unless you opt in on the Package step.",
        ),
        (
            "terminal",
            "Windows Terminal settings",
            "1.20",
            "Settings",
            2,
            "Microsoft",
            Full,
            &[Export, Copy, Skip],
            Some(Export),
            "settings.json and custom colour schemes.",
        ),
        (
            "psprofile",
            "PowerShell profile + environment variables",
            "38 variables",
            "Environment",
            1,
            "System",
            Full,
            &[Export, Skip],
            Some(Export),
            "PATH entries are merged, never replaced. System variables are not touched.",
        ),
        (
            "ssh",
            "SSH keys and known_hosts",
            "4 keys",
            "Secrets",
            1,
            "OpenSSH",
            Partial,
            &[Export, Skip],
            Some(Skip),
            "Private keys are never exported silently. Exporting needs explicit opt-in and a passphrase-protected package.",
        ),
        (
            "docs",
            "Documents (เอกสารงาน)",
            "12,480 files",
            "User data",
            38400,
            "User folder",
            Full,
            &[Copy, Skip],
            Some(Copy),
            "Plain file copy with SHA-256 per file. Thai file names are preserved (UTF-16).",
        ),
        (
            "projects",
            r"Projects (D:\Dev)",
            "86 repositories",
            "User data",
            112000,
            "User folder",
            Full,
            &[Copy, Skip],
            Some(Copy),
            "node_modules and target/ are excluded by default. Git history is copied as is.",
        ),
        (
            "legacy",
            "LegacyERP Client 7.1",
            "7.1.4",
            "Application",
            640,
            "Unknown vendor",
            Unsupported,
            &[],
            None,
            "Needs a hardware licence key and an installer that is no longer available. Cannot be migrated automatically.",
        ),
        (
            "nvidia",
            "NVIDIA Graphics Driver",
            "556.12",
            "Drivers",
            880,
            "NVIDIA",
            Unsupported,
            &[],
            None,
            "Drivers are hardware specific. Install the driver that matches the destination GPU.",
        ),
    ]
};

/// Categories Select recommended leaves alone (`selRec`).
/// The mockup's `D.deps`: id, name, the items that need it, on the destination, info.
/// `D.conflicts`: id, item, what exists, the resolutions offered and the rows that
/// differ; the backup size is `BackupCfg`'s estimate (`docs` 4200, `projects` 1800,
/// anything else 40 MB).
type ConflictFixture = (
    &'static str,
    &'static str,
    u64,
    &'static str,
    &'static [ConflictResolution],
    &'static [[&'static str; 3]],
);

const MERGE_KEEP_OVERWRITE: &[ConflictResolution] = &[
    ConflictResolution::Merge,
    ConflictResolution::KeepDestination,
    ConflictResolution::Overwrite,
];
const RENAME_KEEP_OVERWRITE: &[ConflictResolution] = &[
    ConflictResolution::KeepBoth,
    ConflictResolution::KeepDestination,
    ConflictResolution::Overwrite,
];

const CONFLICTS: [ConflictFixture; 7] = [
    (
        "c1",
        "git",
        40,
        "~/.gitconfig already exists on the destination (modified 2026-11-28).",
        MERGE_KEEP_OVERWRITE,
        &[
            ["user.name", "alex.chen", "Alex Chen"],
            ["core.autocrlf", "true", "input"],
            ["pull.rebase", "(unset)", "true"],
        ],
    ),
    (
        "c2",
        "vscode",
        40,
        "settings.json differs in 14 keys.",
        MERGE_KEEP_OVERWRITE,
        &[
            ["editor.fontSize", "14", "13"],
            ["workbench.colorTheme", "Default Dark+", "GitHub Dark"],
            ["files.autoSave", "off", "afterDelay"],
        ],
    ),
    (
        "c3",
        "terminal",
        40,
        "Windows Terminal settings.json exists and the default profile differs.",
        &[
            ConflictResolution::KeepDestination,
            ConflictResolution::Overwrite,
        ],
        &[["defaultProfile", "PowerShell 7", "Windows PowerShell"]],
    ),
    (
        "c4",
        "psprofile",
        40,
        "PATH has 3 entries only on the source. JAVA_HOME differs.",
        MERGE_KEEP_OVERWRITE,
        &[
            ["JAVA_HOME", r"C:\Java\jdk-17", r"C:\Java\jdk-21"],
            ["PATH", "+3 entries", "(unchanged)"],
        ],
    ),
    (
        "c5",
        "docs",
        4200,
        "312 files share a name with a different version on the destination.",
        RENAME_KEEP_OVERWRITE,
        &[
            ["รายงานประจำเดือน.xlsx", "2026-11-30", "2026-11-12"],
            ["Budget-2027.docx", "2026-12-01", "2026-10-20"],
        ],
    ),
    (
        "c6",
        "projects",
        1800,
        r"D:\Dev\migratex exists on the destination with newer commits.",
        RENAME_KEEP_OVERWRITE,
        &[["migratex (HEAD)", "a41c9e2", "f7d03bb (newer)"]],
    ),
    (
        "c7",
        "chrome",
        40,
        "Profile \"Default\" already has bookmarks (214 on destination, 342 on source).",
        MERGE_KEEP_OVERWRITE,
        &[["Bookmarks", "342", "214"], ["Extensions", "17", "8"]],
    ),
];

const DEPENDENCIES: [(&str, &str, &[&str], DepState, &str); 7] = [
    (
        "wsl2",
        "Windows Subsystem for Linux 2",
        &["docker"],
        DepState::Missing,
        "Windows feature plus 240 MB kernel. Restart required.",
    ),
    (
        "virt",
        "Virtualization platform (Hyper-V)",
        &["docker"],
        DepState::Present,
        "Enabled in firmware and Windows.",
    ),
    (
        "vsbuild",
        "Visual Studio Build Tools 2022 (MSVC)",
        &["rust"],
        DepState::Missing,
        "About 3.2 GB download. Needed to link Rust binaries.",
    ),
    (
        "vcredist",
        "Visual C++ Redistributable 2015–2022",
        &["rust", "python"],
        DepState::Outdated,
        "Destination has 14.38, source uses 14.40.",
    ),
    (
        "winget",
        "Windows Package Manager (winget)",
        &["vscode", "git", "node", "rust", "docker", "python"],
        DepState::Present,
        "Version 1.8.1911 found on destination.",
    ),
    (
        "pgext",
        "PostGIS extension 3.4",
        &["pg"],
        DepState::Missing,
        "Used by 1 database. Install before restoring spatial indexes.",
    ),
    (
        "openssh",
        "OpenSSH Client",
        &["ssh"],
        DepState::Present,
        "Optional Windows feature already enabled.",
    ),
];

const NOT_RECOMMENDED: [&str; 2] = ["Secrets", "Drivers"];

/// Migration Preview's `risk`: secrets are high; the data folders, the database and
/// Docker are medium (they write a lot or replace what is there); the rest low.
fn risk_of(id: &str, category: &str) -> Risk {
    if category == "Secrets" {
        Risk::High
    } else if ["docs", "projects", "pg", "docker"].contains(&id) {
        Risk::Medium
    } else {
        Risk::Low
    }
}
const RECOMMENDED_METHODS: &str =
    "Recommended methods applied to unset items. Review each row before continuing.";
const RECOMMENDED_SELECTED: &str =
    "Recommended items selected. Secrets stay unselected on purpose.";

/// The scan's categories (`Scanner.dc.html` `CAT`): title, entries, what is read, and
/// whether the simulated source change touches it.
const CATEGORIES: [(CategoryKind, &str, u32, &str, bool); 10] = [
    (
        CategoryKind::Applications,
        "Installed applications",
        142,
        "Programs and Features, winget and Store apps",
        true,
    ),
    (
        CategoryKind::DevTools,
        "Development tools and runtimes",
        23,
        "Node.js, Rust, Python, Git, Docker, SDKs",
        true,
    ),
    (
        CategoryKind::Services,
        "Services and startup items",
        87,
        "Names and start type only",
        false,
    ),
    (
        CategoryKind::Environment,
        "Environment variables",
        38,
        "User scope. Values with secrets are masked",
        false,
    ),
    (
        CategoryKind::Registry,
        "Registry (sampled keys)",
        412,
        "Uninstall keys and file associations, read-only",
        false,
    ),
    (
        CategoryKind::Browsers,
        "Browser profiles",
        3,
        "Chrome, Edge, Firefox. Passwords are not read",
        false,
    ),
    (
        CategoryKind::UserFolders,
        "User folders index",
        12480,
        "File names and sizes under Documents and D:\\Dev",
        false,
    ),
    (
        CategoryKind::PackageManagers,
        "Package managers",
        4,
        "winget, npm, cargo, pip",
        false,
    ),
    (
        CategoryKind::Wsl,
        "WSL distributions",
        1,
        "Ubuntu 22.04 (WSL 2)",
        false,
    ),
    (
        CategoryKind::Drivers,
        "Drivers (inventory only)",
        31,
        "Not migrated. Listed for reference",
        false,
    ),
];
const SNAPSHOT: &str = "SNAP-0412";
const SNAPSHOT_TAKEN: &str = "Today 13:48";
/// `revalidate` re-reads from the seventh category.
const REVALIDATE_FROM: usize = 6;

const ELEVATION_GRANTED: &str = "Elevation granted for this session (simulated UAC prompt).";

const UNREAD: usize = 4;
/// Package store: 1 TB, with backups and other files beside the packages (`storage`).
const CAPACITY_MB: u64 = 1_048_576;
const BACKUPS_MB: u64 = 78_400;
const OTHER_MB: u64 = 214_000;

/// The simulated workspace.
pub struct SimulatedWorkspace {
    state: WorkspaceState,
    rng: SplitMix64,
    /// The discovered host whose pairing request is shown.
    pairing: Option<String>,
    /// The last answer to a pairing request, which sample data does nothing with.
    #[cfg(test)]
    pub answered: Option<bool>,
}

/// The fixture's software rows: how many of the catalog a device has installed.
const DESTINATION_APPS: usize = 5;
const SOURCE_APPS: usize = 14;

fn list_software(state: &mut WorkspaceState) {
    for details in &mut state.details {
        let Some(device) = state.devices.iter().find(|d| d.id == details.id) else {
            continue;
        };
        let installed = match device.role {
            _ if details.apps.is_none_or(|n| n == 0) => 0,
            DeviceRole::Storage => 0,
            DeviceRole::Destination => DESTINATION_APPS,
            DeviceRole::Source => SOURCE_APPS,
        };
        details.software = state
            .items
            .iter()
            .take(installed)
            .map(|i| i.id.clone())
            .collect();
    }
}

impl SimulatedWorkspace {
    /// A workspace with nothing in it but this computer, which a workspace always knows,
    /// as a new installation has: for the UI's tests of its empty states.
    #[cfg(test)]
    pub(crate) fn emptied() -> Self {
        let mut ws = Self::new(1);
        let state = &mut ws.state;
        state.jobs.clear();
        state.devices.truncate(1);
        let this = state.devices[0].id.clone();
        state.details.retain(|d| d.id == this);
        state.packages.clear();
        state.importable.clear();
        state.exports.clear();
        state.backups.clear();
        state.activity.clear();
        state.plugin_updates.clear();
        state.notifications.clear();
        state.unread_notifications = 0;
        state.plugins.clear();
        state.background_tasks.clear();
        state.items.clear();
        state.dependencies.clear();
        state.conflicts.clear();
        state.found.clear();
        state.retried.clear();
        state.diagnostics.checks.clear();
        state.scan.categories.clear();
        state.scan.snapshot.clear();
        state.scan.taken.clear();
        state.validation.checks.clear();
        state.focus_job.clear();
        state.selected_device = this;
        state.destination.clear();
        state.storage_capacity_mb = 0;
        state.backups_mb = 0;
        state.other_mb = 0;
        ws
    }

    /// The dependencies that take a decision: missing or outdated on the destination.
    fn dependencies_mut(&mut self) -> impl Iterator<Item = &mut Dependency> {
        self.state
            .dependencies
            .iter_mut()
            .filter(|d| d.needs_decision())
    }

    /// MX-2040 holding a skipped, a failed and a guided item: the seeded jobs have none
    /// that fails, and Results needs one to retry.
    #[cfg(test)]
    pub fn with_failing_job() -> Self {
        let mut ws = Self::new(1);
        let job = ws
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2040")
            .expect("job");
        job.items = vec![
            ("docs".into(), Method::Skip),
            ("node".into(), Method::Reinstall),
            ("git".into(), Method::Guided),
        ];
        ws
    }

    /// The fixture as the Dashboard mockup shows it; `seed` drives the metric jitter.
    pub fn new(seed: u64) -> Self {
        let metric = |samples: &[f32], max: f32| Metric {
            samples: samples.to_vec(),
            max,
        };
        let state = WorkspaceState {
            jobs: JOBS
                .iter()
                .map(|j| JobSummary {
                    id: j.id.to_owned(),
                    title: j.title.to_owned(),
                    source: j.source.to_owned(),
                    destination: j.destination.to_owned(),
                    started: j.started.to_owned(),
                    status: j.status,
                    pct: j.pct,
                    checkpoint: j.checkpoint,
                    items: j.items.iter().map(|&(i, m)| (i.to_owned(), m)).collect(),
                    transfer: j.transfer.to_owned(),
                    elapsed: j.elapsed,
                    reason: j.reason.map(str::to_owned),
                })
                .collect(),
            devices: DEVICES
                .iter()
                .map(|d| DeviceSummary {
                    id: d.id.to_owned(),
                    name: d.name.to_owned(),
                    kind: d.kind,
                    role: d.role,
                    address: d.address.to_owned(),
                    connection: d.connection.to_owned(),
                    online: d.online,
                    os: d.os.to_owned(),
                    build: d.build.to_owned(),
                    agent: d.agent.to_owned(),
                    snapshot: d.snapshot.to_owned(),
                    free_gb: Some(d.free_gb),
                    seen: d.seen.to_owned(),
                    trusted: true,
                })
                .collect(),
            details: DETAILS
                .iter()
                .map(|d| DeviceDetails {
                    id: d.id.to_owned(),
                    cpu: d.cpu.to_owned(),
                    ram: d.ram.to_owned(),
                    gpu: d.gpu.to_owned(),
                    volumes: d
                        .volumes
                        .iter()
                        .map(|(label, kind, size, used)| Volume {
                            label: (*label).to_owned(),
                            kind: (*kind).to_owned(),
                            size_gb: *size,
                            used_gb: *used,
                        })
                        .collect(),
                    apps: Some(d.apps),
                    software: Vec::new(),
                    pending_restart: d.pending_restart.to_owned(),
                })
                .collect(),
            discovery: JobRun::default(),
            found_nothing: false,
            discoverable: false,
            pairing_request: None,
            found: FOUND
                .iter()
                .map(|f| FoundDevice {
                    id: f.id.to_owned(),
                    name: f.name.to_owned(),
                    os: f.os.to_owned(),
                    connection: f.connection.to_owned(),
                    address: f.address.to_owned(),
                    agent: f.agent.to_owned(),
                    compatible: Some(f.compatible),
                })
                .collect(),
            packages: PACKAGES
                .iter()
                .map(|p| PackageSummary {
                    id: p.id.to_owned(),
                    name: p.name.to_owned(),
                    source: p.source.to_owned(),
                    size_mb: p.size_mb,
                    created: p.created.to_owned(),
                    items: p.items,
                    validation: p.validation,
                    compatibility: p.compatibility.to_owned(),
                    location: p.location.to_owned(),
                    hash: p.hash.to_owned(),
                })
                .collect(),
            importable: IMPORTABLE
                .iter()
                .enumerate()
                .map(|(n, (name, location, size_mb))| ImportablePackage {
                    id: format!("x{}", n + 1),
                    name: (*name).to_owned(),
                    location: (*location).to_owned(),
                    size_mb: *size_mb,
                    imported: false,
                })
                .collect(),
            backups: BACKUPS
                .iter()
                .map(|(name, text, label)| BackupSummary {
                    name: (*name).to_owned(),
                    text: (*text).to_owned(),
                    label,
                })
                .collect(),
            storage_capacity_mb: CAPACITY_MB,
            backups_mb: BACKUPS_MB,
            other_mb: OTHER_MB,
            activity: ACTIVITY
                .iter()
                .map(|e| ActivityEvent {
                    time: e.time.to_owned(),
                    text: e.text.to_owned(),
                    kind: e.kind,
                    reference: e.reference.to_owned(),
                })
                .collect(),
            plugin_updates: PLUGIN_UPDATES
                .iter()
                .map(|(name, version)| PluginUpdate {
                    name: (*name).to_owned(),
                    version: (*version).to_owned(),
                })
                .collect(),
            unread_notifications: UNREAD,
            notifications: NOTIFS
                .iter()
                .map(|n| Notification {
                    id: n.id.to_owned(),
                    kind: n.kind,
                    priority: n.priority,
                    title: n.title.to_owned(),
                    body: n.body.to_owned(),
                    time: n.time.to_owned(),
                    unread: n.unread,
                    pinned: n.pinned,
                    target: n.target,
                })
                .collect(),
            do_not_disturb: false,
            settings: crate::application::services::workspace::Settings::default(),
            plugins: plugins(),
            metrics: Metrics {
                cpu: metric(&CPU, 100.0),
                ram: metric(&RAM, 100.0),
                disk: metric(&DISK, 100.0),
                network: metric(&NETWORK, 400.0),
                ram_total_gb: RAM_TOTAL_GB,
                gpu_temperature_c: None,
            },
            agent: AgentSummary {
                running: true,
                version: AGENT_VERSION.to_owned(),
                started: "on demand".to_owned(),
            },
            background_tasks: vec![],
            destination: DESTINATION.to_owned(),
            diagnostics: Diagnostics {
                device: String::new(),
                status: RunStatus::Idle,
                completed: 0,
                checks: vec![],
            },
            elevated: false,
            validation: PackageValidation {
                status: RunStatus::Idle,
                completed: 0,
                checks: vec![],
                destination: None,
                written: true,
            },
            scan: Scan {
                device: String::new(),
                status: RunStatus::Idle,
                completed: 0,
                stale: false,
                categories: CATEGORIES
                    .iter()
                    .map(|&(kind, title, count, detail, changed)| ScanCategory {
                        kind,
                        title: title.to_owned(),
                        count: Some(count),
                        detail: detail.to_owned(),
                        changed_by_source: changed,
                    })
                    .collect(),
                snapshot: SNAPSHOT.to_owned(),
                taken: SNAPSHOT_TAKEN.to_owned(),
            },
            items: CATALOG
                .iter()
                .map(
                    |&(
                        id,
                        name,
                        version,
                        category,
                        size_mb,
                        publisher,
                        support,
                        methods,
                        recommended,
                        note,
                    )| {
                        CatalogItem {
                            id: id.to_owned(),
                            name: name.to_owned(),
                            version: version.to_owned(),
                            category: category.to_owned(),
                            size_mb: Some(size_mb),
                            publisher: publisher.to_owned(),
                            support,
                            methods: methods.to_vec(),
                            recommended,
                            note: note.to_owned(),
                            risk: Some(risk_of(id, category)),
                            selected: false,
                            method: None,
                        }
                    },
                )
                .collect(),
            dependencies: DEPENDENCIES
                .iter()
                .map(|&(id, name, needs, dest, info)| Dependency {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    needs: needs.iter().map(|&n| n.to_owned()).collect(),
                    dest,
                    info: info.to_owned(),
                    decision: None,
                })
                .collect(),
            simulated: true,
            dependencies_checked: true,
            conflicts_checked: true,
            conflicts_destination: None,
            wizard_job: None,
            focus_job: FOCUS_JOB.to_owned(),
            speed: 1,
            parallel_jobs: 2,
            selected_device: "d1".to_owned(),
            checkpoint_validation: JobRun::default(),
            verification: JobRun::default(),
            exports: Vec::new(),
            retried: vec![],
            conflicts: CONFLICTS
                .iter()
                .map(|&(id, item, backup_mb, what, options, rows)| Conflict {
                    id: id.to_owned(),
                    item: item.to_owned(),
                    backup_mb,
                    what: what.to_owned(),
                    rows: rows.iter().map(|r| r.map(str::to_owned)).collect(),
                    options: options.to_vec(),
                    choice: None,
                })
                .collect(),
            tick: 0,
        };
        let mut ws = Self {
            state,
            rng: SplitMix64(seed),
            pairing: None,
            #[cfg(test)]
            answered: None,
        };
        ws.refresh_tasks();
        list_software(&mut ws.state);
        ws.state.diagnostics.checks = checks_for(ws.state.devices.first());
        ws.state.validation.checks = validation_checks(&ws.state, None);
        ws
    }

    /// One validation check a second until all have run (`sims.val`).
    fn step_validation(&mut self) {
        let v = &mut self.state.validation;
        if v.status != RunStatus::Running {
            return;
        }
        let next = v.completed + 1;
        if next >= v.checks.len() {
            v.status = RunStatus::Done;
            v.completed = v.checks.len();
        } else {
            v.completed = next;
        }
    }

    /// One checkpoint check a second (`sims.rec`).
    /// One result a second; done once every item of the job is in (`tick`, `sims.verify`).
    fn step_verification(&mut self) {
        let v = &self.state.verification;
        if v.status != RunStatus::Running {
            return;
        }
        let total = self
            .state
            .jobs
            .iter()
            .find(|j| j.id == v.job)
            .map_or(0, |j| job_results(&self.state, j).len())
            .max(1);
        let v = &mut self.state.verification;
        v.completed += 1;
        if v.completed >= total {
            v.status = RunStatus::Done;
            v.completed = total;
        }
    }

    fn step_checkpoint_validation(&mut self) {
        let v = &mut self.state.checkpoint_validation;
        if v.status == RunStatus::Running {
            v.completed += 1;
            if v.completed >= CHECKPOINT_CHECKS {
                v.status = RunStatus::Done;
                v.completed = CHECKPOINT_CHECKS;
            }
        }
    }

    /// One check a second; without administrator rights the run pauses on the first
    /// check that needs them (`tick`, `sims.diag`).
    fn step_diagnostics(&mut self) {
        let d = &mut self.state.diagnostics;
        if d.status != RunStatus::Running {
            return;
        }
        let next = d.completed + 1;
        let permission = d
            .checks
            .iter()
            .position(|c| c.outcome == CheckOutcome::Permission);
        if !self.state.elevated && permission.is_some_and(|p| next == p + 1) {
            d.status = RunStatus::Blocked;
        } else if next >= d.checks.len() {
            d.status = RunStatus::Done;
            d.completed = d.checks.len();
        } else {
            d.completed = next;
        }
    }

    /// One category a second until all are scanned.
    fn step_scan(&mut self) {
        let scan = &mut self.state.scan;
        if scan.status != RunStatus::Running {
            return;
        }
        let next = scan.completed + 1;
        if next >= scan.categories.len() {
            scan.status = RunStatus::Done;
            scan.completed = scan.categories.len();
        } else {
            scan.completed = next;
        }
    }

    /// One probe a second until all are answered (`sims.disc`).
    fn step_discovery(&mut self) {
        if self.state.discovery.status != RunStatus::Running {
            return;
        }
        let next = self.state.discovery.completed + 1;
        if next >= DISCOVERY_STEPS {
            self.state.discovery.status = RunStatus::Done;
            self.state.discovery.completed = DISCOVERY_STEPS;
        } else {
            self.state.discovery.completed = next;
        }
    }

    /// The next free `d<n>`: ids are never reused while a device holds them.
    fn next_device_id(&self) -> u32 {
        self.state
            .devices
            .iter()
            .filter_map(|d| d.id.strip_prefix('d')?.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n + 1)
    }

    /// One export copy at a time (`ex.pct`): 25% a tick, toast when it lands.
    fn step_export(&mut self, exports: &mut Vec<(String, String, f32)>, notices: &mut Vec<Notice>) {
        let Some((name, to, pct)) = exports.first_mut() else {
            return;
        };
        *pct = (*pct + 25.0).min(100.0);
        if *pct >= 100.0 {
            let text = format!("{name} copied to {to}.");
            exports.remove(0);
            notices.push(Notice {
                text: text.clone(),
                kind: EventKind::Info,
            });
            self.log(text, EventKind::Info, "");
        }
    }

    /// The agent's background tasks (`bgText`): the checkpoint writer and the hash
    /// indexer work only while a job runs.
    fn refresh_tasks(&mut self) {
        let tasks: &[&str] = if self.state.job_counts().running > 0 {
            &["Checkpoint writer", "hash indexer", "snapshot cache"]
        } else {
            &["Snapshot cache (idle)"]
        };
        self.state.background_tasks = tasks.iter().map(|t| (*t).to_owned()).collect();
    }

    /// Makes the conflict resolutions `destination`'s: those made for another one are
    /// forgotten.
    fn conflicts_for(&mut self, destination: Option<&str>) {
        if self.state.conflicts_destination.as_deref() != destination {
            for c in &mut self.state.conflicts {
                c.choice = None;
            }
            self.state.conflicts_destination = destination.map(str::to_owned);
        }
    }

    /// The simulated wall clock, `HH:MM`.
    fn clock(&self) -> String {
        let s = (CLOCK_START + self.state.tick) % 86_400;
        format!("{:02}:{:02}", s / 3600, s / 60 % 60)
    }

    fn log(&mut self, text: String, kind: EventKind, reference: &str) {
        let event = ActivityEvent {
            time: self.clock(),
            text,
            kind,
            reference: reference.to_owned(),
        };
        self.state.activity.insert(0, event);
        self.state.activity.truncate(ACTIVITY_LIMIT);
    }

    /// One second of the mockup's `tick()`.
    fn step(&mut self, notices: &mut Vec<Notice>) {
        self.state.tick += 1;
        self.step_diagnostics();
        self.step_scan();
        self.step_discovery();
        self.step_validation();
        self.step_checkpoint_validation();
        self.step_verification();
        let mut exports = std::mem::take(&mut self.state.exports);
        self.step_export(&mut exports, notices);
        self.state.exports = exports;
        let running = self
            .state
            .jobs
            .iter()
            .filter(|j| j.status == JobStatus::Running)
            .count() as f32;
        let m = &mut self.state.metrics;
        let rng = &mut self.rng;
        walk(&mut m.cpu, 18.0 + running * 22.0, 16.0, 4.0, 96.0, rng);
        walk(&mut m.ram, 58.0 + running * 5.0, 3.0, 40.0, 92.0, rng);
        walk(
            &mut m.network,
            12.0 + running * 160.0,
            60.0,
            1.0,
            400.0,
            rng,
        );
        walk(&mut m.disk, 8.0 + running * 30.0, 18.0, 1.0, 98.0, rng);

        for i in 0..self.state.jobs.len() {
            let job = &self.state.jobs[i];
            if job.status != JobStatus::Running {
                continue;
            }
            let rate = if job.id == self.state.focus_job {
                FOCUS_RATE
            } else {
                RATE
            };
            let pct = job.pct + rate * self.state.speed as f32;
            let id = job.id.clone();
            let status = final_status(&job.items);
            if pct >= 100.0 {
                let job = &mut self.state.jobs[i];
                job.elapsed += 1;
                job.pct = 100.0;
                job.checkpoint = 100;
                job.status = status;
                let (label, kind) = match status {
                    JobStatus::Completed => ("completed", EventKind::Ok),
                    JobStatus::CompletedWithWarnings => {
                        ("completed with warnings", EventKind::Warn)
                    }
                    _ => ("failed", EventKind::Err),
                };
                let text = format!("{id} {label}.");
                self.log(text.clone(), kind, &id);
                self.state.unread_notifications += 1;
                notices.push(Notice { text, kind });
            } else {
                let checkpoint = (pct / 5.0).floor() as u32 * 5;
                if checkpoint > job.checkpoint && checkpoint.is_multiple_of(20) {
                    let text = format!(
                        "{id} checkpoint cp-{} written at {checkpoint}%.",
                        checkpoint / 5
                    );
                    self.log(text, EventKind::Info, &id);
                }
                let job = &mut self.state.jobs[i];
                job.elapsed += 1;
                job.pct = pct;
                job.checkpoint = checkpoint;
            }
        }
        self.refresh_tasks();
    }
}

/// How a job with `items` ends (`jobFinalStatus`): failed when every item restored
/// failed, with warnings when any warned or failed.
fn final_status(items: &[(String, Method)]) -> JobStatus {
    let outcomes: Vec<ItemOutcome> = items.iter().map(|(id, m)| item_outcome(id, *m).0).collect();
    let fails = outcomes.iter().filter(|o| **o == ItemOutcome::Fail).count();
    let restored = outcomes.iter().filter(|o| **o != ItemOutcome::Skip).count();
    if fails > 0 && fails == restored {
        JobStatus::Failed
    } else if outcomes
        .iter()
        .any(|o| matches!(o, ItemOutcome::Fail | ItemOutcome::Warn))
    {
        JobStatus::CompletedWithWarnings
    } else {
        JobStatus::Completed
    }
}

/// The diagnostics' checks with the first detail naming `device`'s system.
fn checks_for(device: Option<&DeviceSummary>) -> Vec<DiagnosticCheck> {
    let (os, build) = device.map_or(("Windows", "—"), |d| (d.os.as_str(), d.build.as_str()));
    CHECKS
        .iter()
        .map(|(title, outcome, detail)| DiagnosticCheck {
            title: (*title).to_owned(),
            outcome: *outcome,
            detail: detail.replace("{os}", os).replace("{build}", build),
        })
        .collect()
}

/// `rw`: one random-walk step towards `target`, kept within `min..=max`; the oldest
/// sample drops out.
fn walk(metric: &mut Metric, target: f32, spread: f32, min: f32, max: f32, rng: &mut SplitMix64) {
    let last = metric.current();
    let next = (last + (target - last) * 0.25 + (rng.unit() - 0.5) * spread).clamp(min, max);
    metric.samples.remove(0);
    metric.samples.push(next);
}

impl SimulatedWorkspace {
    /// The confirmed host joins the devices, trusted and online.
    fn join(&mut self, id: &str) -> Option<Notice> {
        let at = self.state.found.iter().position(|f| f.id == id)?;
        let found = self.state.found.remove(at);
        let next = self.next_device_id();
        self.state.devices.push(DeviceSummary {
            id: format!("d{next}"),
            name: found.name.clone(),
            kind: DeviceKind::Desktop,
            role: DeviceRole::Source,
            address: found.address.clone(),
            connection: found.connection.clone(),
            online: true,
            os: found.os.clone(),
            build: "—".to_owned(),
            agent: found.agent.clone(),
            snapshot: "No snapshot yet".to_owned(),
            free_gb: None,
            seen: "Now".to_owned(),
            trusted: true,
        });
        Some(Notice {
            text: format!("{} paired. It is trusted for migrations.", found.name),
            kind: EventKind::Info,
        })
    }
}

#[cfg(test)]
impl SimulatedWorkspace {
    /// Shows a pairing request, which the sample data itself never has.
    pub fn ask_pairing(&mut self, request: super::workspace::PairingRequest) {
        self.state.pairing_request = Some(request);
    }
}

impl Workspace for SimulatedWorkspace {
    fn state(&self) -> &WorkspaceState {
        &self.state
    }

    fn advance(&mut self, seconds: u64) -> Vec<Notice> {
        let mut notices = Vec::new();
        for _ in 0..seconds {
            self.step(&mut notices);
        }
        notices
    }

    fn interrupt_job(&mut self, job_id: &str) -> Option<Notice> {
        let job = self
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == job_id && j.status == JobStatus::Running)?;
        job.status = JobStatus::Interrupted;
        job.reason = Some(format!(
            "Destination connection lost at {}% (simulated).",
            job.pct.round()
        ));
        let id = job.id.clone();
        self.log(format!("{id} interrupted."), EventKind::Warn, &id);
        Some(Notice {
            text: format!("{id} interrupted (simulated)."),
            kind: EventKind::Warn,
        })
    }

    fn cancel_job(&mut self, job_id: &str) -> Option<Notice> {
        let job = self.state.jobs.iter_mut().find(|j| {
            j.id == job_id
                && (j.status.is_active()
                    || matches!(
                        j.status,
                        JobStatus::Queued | JobStatus::Interrupted | JobStatus::Failed
                    ))
        })?;
        job.status = JobStatus::Cancelled;
        let id = job.id.clone();
        // A cancelled job is not finished: what was verified or retried on it is gone.
        if self.state.verification.job == id {
            self.state.verification = JobRun::default();
        }
        self.state.retried.retain(|(job, _)| *job != id);
        self.log(format!("{id} cancelled."), EventKind::Warn, &id);
        Some(Notice {
            text: format!("{id} cancelled (simulated)."),
            kind: EventKind::Info,
        })
    }

    fn focus_job(&mut self, id: &str) {
        if self.state.jobs.iter().any(|j| j.id == id) {
            self.state.focus_job = id.to_owned();
        }
    }

    fn set_speed(&mut self, speed: u32) {
        if matches!(speed, 1 | 4) {
            self.state.speed = speed;
        }
    }

    fn validate_checkpoint(&mut self, id: &str) {
        if self
            .state
            .jobs
            .iter()
            .any(|j| j.id == id && is_recoverable(j))
        {
            self.state.checkpoint_validation = JobRun {
                job: id.to_owned(),
                status: RunStatus::Running,
                completed: 0,
            };
        }
    }

    fn reset_checkpoint_validation(&mut self) {
        self.state.checkpoint_validation = JobRun::default();
    }

    fn verify_job(&mut self, id: &str) {
        if self.state.jobs.iter().any(|j| j.id == id && is_finished(j)) {
            self.state.verification = JobRun {
                job: id.to_owned(),
                status: RunStatus::Running,
                completed: 0,
            };
        }
    }

    fn retry_item(&mut self, job: &str, item: &str) -> Option<Notice> {
        let failed = self
            .state
            .jobs
            .iter()
            .find(|j| j.id == job)
            .map(|j| job_results(&self.state, j))?
            .iter()
            .any(|r| r.id == item && r.outcome == ItemOutcome::Fail);
        if !failed {
            return None;
        }
        self.state.retried.push((job.to_owned(), item.to_owned()));
        Some(Notice {
            text: RETRY_SUCCEEDED.to_owned(),
            kind: EventKind::Ok,
        })
    }

    fn select_device(&mut self, id: &str) {
        if self.state.devices.iter().any(|d| d.id == id) {
            self.state.selected_device = id.to_owned();
        }
    }

    fn toggle_device(&mut self, id: &str) -> Option<Notice> {
        let device = self.state.devices.iter_mut().find(|d| d.id == id)?;
        // `seen` reads as of the change: a device that just went offline was seen just
        // now, one that just came online is here now.
        device.seen = if device.online { "Just now" } else { "Now" }.to_owned();
        device.online = !device.online;
        Some(Notice {
            text: "Connection state changed (simulated).".to_owned(),
            kind: EventKind::Info,
        })
    }

    fn untrust_device(&mut self, id: &str) -> Option<Notice> {
        let at = self.state.devices.iter().position(|d| d.id == id)?;
        self.state.devices.remove(at);
        self.state.details.retain(|d| d.id != id);
        if self.state.selected_device == id {
            // A device that is still there: the removed one may be `d1` itself.
            let first = self.state.devices.first().map(|d| d.id.clone());
            self.state.selected_device = first.unwrap_or_default();
        }
        Some(Notice {
            text: "Device removed from trusted devices.".to_owned(),
            kind: EventKind::Info,
        })
    }

    fn add_device(&mut self, entry: NewDevice) -> Result<Notice, NewDeviceError> {
        let name = entry.name.trim();
        if name.is_empty() {
            return Err(NewDeviceError::BlankName);
        }
        let address = parse_manual_address(&entry.address)
            .map_err(|_| NewDeviceError::InvalidAddress)?
            .to_string();
        if entry.role == DeviceRole::Storage {
            return Err(NewDeviceError::UnsupportedRole);
        }
        if self.state.devices.iter().any(|d| d.address == address) {
            return Err(NewDeviceError::DuplicateAddress);
        }
        // The next free `d<n>`: ids are never reused while a device holds them.
        let next = self.next_device_id();
        let text = format!("{name} added. It stays untrusted until it is paired.");
        self.state.devices.push(DeviceSummary {
            id: format!("d{next}"),
            name: name.to_owned(),
            kind: DeviceKind::Desktop,
            role: entry.role,
            address,
            connection: entry.connection,
            online: false,
            os: "Windows (not yet scanned)".to_owned(),
            build: "—".to_owned(),
            agent: "Not installed".to_owned(),
            snapshot: "No snapshot yet".to_owned(),
            free_gb: None,
            seen: "Never".to_owned(),
            trusted: false,
        });
        Ok(Notice {
            text,
            kind: EventKind::Info,
        })
    }

    fn start_discovery(&mut self) {
        self.state.discovery.status = RunStatus::Running;
        self.state.discovery.completed = 0;
    }

    fn set_discoverable(&mut self, on: bool) -> Option<Notice> {
        self.state.discoverable = on;
        None
    }

    fn answer_pairing(&mut self, matches: bool) -> Option<Notice> {
        #[cfg(test)]
        {
            self.answered = Some(matches);
        }
        self.state.pairing_request = None;
        let host = self.pairing.take()?;
        if matches { self.join(&host) } else { None }
    }

    fn ignore_found(&mut self, id: &str) {
        self.state.found.retain(|f| f.id != id);
    }

    fn validate_package(&mut self, id: &str) -> Option<Notice> {
        let p = self.state.packages.iter_mut().find(|p| p.id == id)?;
        // Failed packages carry a hash mismatch: the copy itself is corrupt, so no
        // check here can repair it — the source must re-export (read-only source
        // rule).
        if p.validation == Validation::Failed {
            return Some(Notice {
                text: format!(
                    "{} still fails the integrity check. Re-export it from {}.",
                    p.name, p.source
                ),
                kind: EventKind::Warn,
            });
        }
        p.validation = Validation::Valid;
        p.compatibility = "Validated again just now".to_owned();
        let name = p.name.clone();
        self.log(format!("{} validated.", name), EventKind::Info, "");
        Some(Notice {
            text: format!("{} passed the integrity check.", name),
            kind: EventKind::Info,
        })
    }

    fn delete_package(&mut self, id: &str) -> Option<Notice> {
        let at = self.state.packages.iter().position(|p| p.id == id)?;
        let name = self.state.packages[at].name.clone();
        self.state.packages.remove(at);
        self.log(format!("{} deleted.", name), EventKind::Info, "");
        Some(Notice {
            text: format!("{} deleted from the package store.", name),
            kind: EventKind::Info,
        })
    }

    /// The sample's packages are found on its drives; it opens no dialog.
    fn choose_import(&mut self) -> Option<Notice> {
        None
    }

    fn import_package(&mut self, id: &str) -> Option<Notice> {
        let at = self.state.importable.iter().position(|i| i.id == id)?;
        if self.state.importable[at].imported {
            return None;
        }
        let i = self.state.importable[at].clone();
        let next = self.state.packages.len() + 1;
        self.state.packages.push(PackageSummary {
            id: format!("p{next}"),
            name: i.name.clone(),
            source: i
                .location
                .split('\\')
                .next_back()
                .unwrap_or("drive")
                .to_owned(),
            size_mb: i.size_mb,
            created: format!("Today {}", self.clock()),
            items: 0,
            validation: Validation::Unverified,
            compatibility: "Not checked for current destinations".to_owned(),
            location: "E:\\MigrateX\\packages".to_owned(),
            hash: "—".to_owned(),
        });
        self.state.importable[at].imported = true;
        self.log(format!("{} imported.", i.name), EventKind::Info, "");
        Some(Notice {
            text: format!(
                "{} copied into the library. It is Unverified until validated.",
                i.name
            ),
            kind: EventKind::Info,
        })
    }

    fn export_package(&mut self, id: &str, to: &str, verify: bool) -> Option<Notice> {
        let p = self.state.packages.iter_mut().find(|p| p.id == id)?;
        if p.validation == Validation::Failed {
            return None;
        }
        let name = p.name.clone();
        let pct = if verify { 100.0 } else { 0.0 };
        p.location = to.to_owned();
        self.state.exports.push((name.clone(), to.to_owned(), pct));
        self.log(format!("Exporting {name} to {to}."), EventKind::Info, "");
        Some(Notice {
            text: format!("{name} is copying to {to}."),
            kind: EventKind::Info,
        })
    }

    fn start_pairing(&mut self, id: &str) -> Option<Notice> {
        let host = self.state.found.iter().find(|f| f.id == id)?;
        let (name, address) = (host.name.clone(), host.address.clone());
        // Two 3-digit groups, as the mockup's script draws them.
        let n = self.rng.next();
        let group = |part: u64| 100 + part % 900;
        self.state.pairing_request = Some(PairingRequest {
            name,
            address,
            code: format!("{}-{}", group(n & 0xFFFF_FFFF), group(n >> 32)),
            incoming: false,
        });
        self.pairing = Some(id.to_owned());
        None
    }

    fn start_queued(&mut self, id: &str) -> Option<Notice> {
        if self.state.running_jobs() >= usize::from(self.state.parallel_jobs) {
            return None;
        }
        let started = format!("Today {}", self.clock());
        let job = self
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.status == JobStatus::Queued)?;
        job.status = JobStatus::Running;
        job.started = started;
        self.log(format!("{id} started."), EventKind::Info, id);
        Some(Notice {
            text: format!("{id} started (simulated)."),
            kind: EventKind::Info,
        })
    }

    fn retry_job(&mut self, id: &str) -> Option<Notice> {
        let started = format!("Today {}", self.clock());
        let job = self
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.status == JobStatus::Failed)?;
        job.status = JobStatus::Running;
        job.pct = job.checkpoint as f32;
        job.started = started;
        if self.state.verification.job == id {
            self.state.verification = JobRun::default();
        }
        // It runs its items again, so an earlier retry says nothing about the new run.
        self.state.retried.retain(|(job, _)| job != id);
        self.log(format!("{id} retry."), EventKind::Info, id);
        Some(Notice {
            text: format!("{id} retry (simulated)."),
            kind: EventKind::Info,
        })
    }

    fn move_queued(&mut self, id: &str, later: bool) {
        let queued: Vec<usize> = self
            .state
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| j.status == JobStatus::Queued)
            .map(|(i, _)| i)
            .collect();
        let Some(at) = queued.iter().position(|&i| self.state.jobs[i].id == id) else {
            return;
        };
        let other = if later {
            at + 1
        } else {
            match at.checked_sub(1) {
                Some(o) => o,
                None => return,
            }
        };
        if let Some(&to) = queued.get(other) {
            self.state.jobs.swap(queued[at], to);
        }
    }

    fn set_parallel(&mut self, jobs: u8) {
        self.state.set_parallel(jobs);
    }

    fn resume_from(&mut self, id: &str) -> Option<Notice> {
        if self.state.checkpoint_validation.of(id).0 != RunStatus::Done {
            return None;
        }
        let job = self
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == id && is_recoverable(j))?;
        job.status = JobStatus::Running;
        job.pct = job.checkpoint as f32;
        self.state.focus_job = id.to_owned();
        self.state.checkpoint_validation = JobRun::default();
        if self.state.verification.job == id {
            self.state.verification = JobRun::default();
        }
        // It runs its items again, so an earlier retry says nothing about the new run.
        self.state.retried.retain(|(job, _)| job != id);
        Some(Notice {
            text: format!("Resumed {id} from its validated checkpoint."),
            kind: EventKind::Info,
        })
    }

    fn set_paused(&mut self, job_id: &str, paused: bool) -> Option<Notice> {
        let (from, to, label) = if paused {
            (JobStatus::Running, JobStatus::Paused, "paused")
        } else {
            (JobStatus::Paused, JobStatus::Running, "resumed")
        };
        let job = self
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == job_id && j.status == from)?;
        job.status = to;
        let id = job.id.clone();
        self.log(format!("{id} {label}."), EventKind::Info, &id);
        Some(Notice {
            text: format!("{id} {label} (simulated)."),
            kind: EventKind::Info,
        })
    }

    fn start_diagnostics(&mut self, device: &str) {
        let device = self.state.devices.iter().find(|d| d.id == device);
        let checks = checks_for(device);
        let id = device.map_or_else(String::new, |d| d.id.clone());
        self.state.diagnostics = Diagnostics {
            device: id,
            status: RunStatus::Running,
            completed: 0,
            checks,
        };
    }

    fn reset_diagnostics(&mut self) {
        let d = &mut self.state.diagnostics;
        d.status = RunStatus::Idle;
        d.completed = 0;
    }

    fn grant_elevation(&mut self) -> Notice {
        self.state.elevated = true;
        if self.state.diagnostics.status == RunStatus::Blocked {
            self.state.diagnostics.status = RunStatus::Running;
        }
        Notice {
            text: ELEVATION_GRANTED.to_owned(),
            kind: EventKind::Info,
        }
    }

    fn start_scan(&mut self, device: &str) {
        self.state.scan.device = device.to_owned();
        self.state.scan.status = RunStatus::Running;
        self.state.scan.completed = 0;
    }

    // The sample keeps no snapshot to forget.
    fn clear_scan_cache(&mut self) {}

    fn reset_scan(&mut self) {
        let scan = &mut self.state.scan;
        scan.status = RunStatus::Idle;
        scan.completed = 0;
        scan.stale = false;
    }

    fn mark_source_changed(&mut self) {
        self.state.scan.stale = true;
    }

    fn revalidate_scan(&mut self) -> Notice {
        let scan = &mut self.state.scan;
        scan.stale = false;
        scan.status = RunStatus::Running;
        scan.completed = REVALIDATE_FROM;
        Notice {
            text: format!("Re-validating snapshot {}…", scan.snapshot),
            kind: EventKind::Info,
        }
    }

    fn toggle_item(&mut self, id: &str) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        self.state.toggle_item(id);
    }

    fn set_selected(&mut self, ids: &[String], on: bool) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        self.state.set_selected(ids, on);
    }

    fn select_recommended(&mut self) -> Notice {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        for item in &mut self.state.items {
            if !item.locked() && !NOT_RECOMMENDED.contains(&item.category.as_str()) {
                item.selected = true;
            }
        }
        Notice {
            text: RECOMMENDED_SELECTED.to_owned(),
            kind: EventKind::Info,
        }
    }

    fn clear_selection(&mut self) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        self.state.clear_selection();
    }

    fn set_dependency(&mut self, id: &str, decision: Decision) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        if let Some(dep) = self.dependencies_mut().find(|d| d.id == id) {
            dep.decision = Some(decision);
        }
    }

    fn approve_dependencies(&mut self, ids: &[String]) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        for dep in self.dependencies_mut().filter(|d| ids.contains(&d.id)) {
            dep.decision = Some(Decision::Install);
        }
    }

    fn set_conflict(&mut self, id: &str, choice: ConflictResolution, destination: Option<&str>) {
        self.conflicts_for(destination);
        if let Some(c) = self
            .state
            .conflicts
            .iter_mut()
            .find(|c| c.id == id && c.options.contains(&choice))
        {
            c.choice = Some(choice);
        }
    }

    fn resolve_safest(&mut self, destination: Option<&str>) {
        self.conflicts_for(destination);
        let unresolved: Vec<String> = active_conflicts(&self.state)
            .into_iter()
            .filter(|c| c.choice.is_none())
            .map(|c| c.id.clone())
            .collect();
        for c in &mut self.state.conflicts {
            if unresolved.contains(&c.id) {
                c.choice = safest(&c.options);
            }
        }
    }

    fn reset_conflicts(&mut self) {
        for c in &mut self.state.conflicts {
            c.choice = None;
        }
        self.state.conflicts_destination = None;
    }

    fn start_job(
        &mut self,
        source: &str,
        destination: &str,
        transfer: &str,
    ) -> Result<Notice, StartBlocker> {
        if let Some(blocker) = start_blocker(&self.state, Some(destination)) {
            return Err(blocker);
        }
        let name = |id: &str| {
            self.state
                .devices
                .iter()
                .find(|d| d.id == id)
                .map_or_else(|| id.to_owned(), |d| d.name.clone())
        };
        let title = format!("{} to {}", name(source), name(destination));
        let id = NEW_JOB.to_owned();
        self.state.jobs.retain(|j| j.id != id);
        self.state.jobs.insert(
            0,
            JobSummary {
                id: id.clone(),
                title: title.clone(),
                source: source.to_owned(),
                destination: destination.to_owned(),
                started: format!("Today {}", self.clock()),
                status: JobStatus::Running,
                pct: 0.0,
                checkpoint: 0,
                // Every selected item, Skip included, as `startJob` takes `w.sel`.
                items: self
                    .state
                    .items
                    .iter()
                    .filter(|i| i.selected)
                    .map(|i| (i.id.clone(), i.method.unwrap_or(Method::Skip)))
                    .collect(),
                transfer: transfer.to_owned(),
                elapsed: 0,
                reason: None,
            },
        );
        self.state.focus_job = id.clone();
        if self.state.verification.job == id {
            self.state.verification = JobRun::default();
        }
        // The wizard always starts MX-2044: a run started over has not retried anything.
        self.state.retried.retain(|(job, _)| *job != id);
        self.state.wizard_job = Some(id.clone());
        self.log(format!("{id} started: {title}."), EventKind::Info, &id);
        self.state.unread_notifications += 1;
        self.refresh_tasks();
        Ok(Notice {
            text: format!("{id} started (simulated). Source is read-only."),
            kind: EventKind::Info,
        })
    }

    fn reset_dependencies(&mut self) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        for dep in &mut self.state.dependencies {
            dep.decision = None;
        }
    }

    fn set_method(&mut self, id: &str, method: Option<Method>) {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        self.state.set_method(id, method);
    }

    fn apply_recommended_methods(&mut self) -> Notice {
        // What the validation checked has changed: it must run again.
        self.reset_validation();
        self.state.apply_recommended_methods();
        Notice {
            text: RECOMMENDED_METHODS.to_owned(),
            kind: EventKind::Info,
        }
    }

    fn start_validation(&mut self, destination: Option<&str>, _package: PackageRequest<'_>) {
        let device = destination.and_then(|id| self.state.devices.iter().find(|d| d.id == id));
        self.state.validation = PackageValidation {
            status: RunStatus::Running,
            completed: 0,
            checks: validation_checks(&self.state, device),
            destination: destination.map(str::to_owned),
            written: true,
        };
    }

    fn reset_validation(&mut self) {
        let v = &mut self.state.validation;
        v.status = RunStatus::Idle;
        v.completed = 0;
    }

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

    fn apply_plugin_action(&mut self, id: &str, action: &PluginAction) -> Option<Notice> {
        let plugin = self.state.plugins.iter_mut().find(|p| p.id == id)?;
        // A plugin that is not installed refuses everything except Install
        // (`Plugin.dc.html` `plugAct`: the actions are listed per view).
        if !plugin.installed && !matches!(action, PluginAction::Install) {
            return Some(Notice {
                text: "This plugin is not installed yet.".into(),
                kind: EventKind::Err,
            });
        }
        // Only install, update and roll back raise the mockup's toast; the drawer's
        // other controls apply silently. Guarded refusals (the not-installed arm and
        // the ungranted enable below) stay loud.
        match action {
            PluginAction::Install => {
                if plugin.installed {
                    return None;
                }
                // The marketplace entry's version is already its history's head
                // (`hist` holds it), so installing adds nothing.
                plugin.installed = true;
                plugin.enabled = false;
                Some(Notice {
                    text: format!(
                        "{} installed with the permissions you reviewed.",
                        plugin.name
                    ),
                    kind: EventKind::Ok,
                })
            }
            PluginAction::Toggle => {
                if plugin.enabled {
                    plugin.enabled = false;
                    None
                } else {
                    // SECURITY.md §9.2: a plugin is not activated with permissions it
                    // has not been granted.
                    if plugin.permissions.iter().any(|p| !p.granted) {
                        return Some(Notice {
                            text: format!(
                                "{} has ungranted permissions. Grant them before enabling.",
                                plugin.name
                            ),
                            kind: EventKind::Err,
                        });
                    }
                    plugin.enabled = true;
                    None
                }
            }
            PluginAction::Permission(pid) => {
                if let Some(perm) = plugin.permissions.iter_mut().find(|p| p.id == *pid) {
                    perm.granted = !perm.granted;
                }
                None
            }
            PluginAction::Cpu(v) => {
                plugin.cpu_limit = (*v).clamp(5, 100);
                None
            }
            PluginAction::Memory(v) => {
                plugin.memory_limit_mb = (*v).clamp(64, 2048);
                None
            }
            PluginAction::Update => {
                let next = plugin.update.clone();
                if next.is_empty() {
                    return None;
                }
                plugin.history.insert(0, next.clone());
                plugin.version = next;
                plugin.update.clear();
                Some(Notice {
                    text: format!("{} updated. Roll back is available.", plugin.name),
                    kind: EventKind::Ok,
                })
            }
            PluginAction::RollBack(version) => {
                if !plugin.history.iter().any(|v| v == version) {
                    return Some(Notice {
                        text: format!("{} was not installed before.", version),
                        kind: EventKind::Err,
                    });
                }
                plugin.version = version.clone();
                plugin.update.clear();
                plugin.pinned = true;
                Some(Notice {
                    text: format!("{} rolled back to v{} and pinned.", plugin.name, version),
                    kind: EventKind::Info,
                })
            }
            PluginAction::Pin => {
                plugin.pinned = !plugin.pinned;
                None
            }
            PluginAction::Uninstall => {
                plugin.installed = false;
                plugin.enabled = false;
                for perm in &mut plugin.permissions {
                    perm.granted = false;
                }
                None
            }
        }
    }
}

/// The package needs room for its items and their backups: 1.35 times their size
/// (`selMB * 1.35`).
const ROOM_FACTOR: f64 = 1.35;

/// The validation checks (`Validation.dc.html` `CH`) for the selection, the dependency
/// decisions and `destination`'s free space as they are now. The package's own
/// checks (manifest, hashes, encryption, plugins) pass in the simulation.
fn validation_checks(
    state: &WorkspaceState,
    destination: Option<&DeviceSummary>,
) -> Vec<ValidationCheck> {
    use ValidationOutcome::{Failed, Passed, Warning};
    let selected = state.items.iter().filter(|i| i.selected).count();
    let active_mb: u64 = state
        .items
        .iter()
        .filter(|i| i.selected && i.method != Some(Method::Skip))
        .filter_map(|i| i.size_mb)
        .sum();
    let need = (active_mb as f64 * ROOM_FACTOR).round() as u64;
    let free = destination.and_then(|d| d.free_gb).unwrap_or(0) * 1024;
    let name = destination.map_or("destination", |d| d.name.as_str());
    let space = if free >= need {
        (
            Passed,
            format!(
                "{} free on {name}. Needs about {} including backups.",
                format_size(free),
                format_size(need)
            ),
        )
    } else {
        (
            Failed,
            format!(
                "Only {} free; about {} needed. Free space or remove items.",
                format_size(free),
                format_size(need)
            ),
        )
    };
    let skipped = needed_dependencies(state)
        .iter()
        .filter(|(d, _)| d.decision == Some(Decision::Skip))
        .count();
    let deps = if skipped > 0 {
        (
            Warning,
            format!(
                "{skipped} dependency was skipped by you. Dependent items may run with limits."
            ),
        )
    } else {
        (
            Passed,
            "All required dependencies are approved or already present.".to_owned(),
        )
    };
    let check = |title: &str, (outcome, detail): (ValidationOutcome, String)| ValidationCheck {
        title: title.to_owned(),
        outcome,
        detail,
    };
    vec![
        check(
            "Manifest schema and version",
            (Passed, "Manifest v3 matches this MigrateX version.".to_owned()),
        ),
        check(
            "Item inventory matches your selection",
            (
                Passed,
                format!("{selected} items listed, each with the method you chose."),
            ),
        ),
        check(
            "Chunk hashes (SHA-256)",
            (
                Passed,
                "All chunks verified against the manifest. No missing or extra parts.".to_owned(),
            ),
        ),
        check(
            "Encryption header and key derivation",
            (
                Passed,
                "AES-256-GCM header valid. Argon2id parameters within documented limits."
                    .to_owned(),
            ),
        ),
        check("Destination free space", space),
        check(
            "Destination compatibility",
            (
                Warning,
                "Windows 10 to Windows 11: Docker Desktop needs WSL 2 and the Chrome profile needs re-sign-in. Both are explained in the Preview.".to_owned(),
            ),
        ),
        check("Dependencies follow your decisions", deps),
        check(
            "Plugin versions pinned",
            (
                Passed,
                "winget-installer 1.4.2 and postgres-dump 2.1.0 are version-pinned with rollback available.".to_owned(),
            ),
        ),
    ]
}

/// SplitMix64 (Steele, Lea, Flood 2014): a small, fast generator for the simulated
/// metric jitter. Not for anything secret.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::workspace::{ItemState, job_items, recovery_job};
    use crate::application::services::workspace::{JobCounts, data_size};

    /// The mockup's `spark`: points on a 120×32 box, 2px inset.
    fn spark(metric: &Metric) -> String {
        let n = metric.samples.len() as f32 - 1.0;
        metric
            .samples
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = i as f32 * (120.0 / n);
                let y = 32.0 - 2.0 - v.min(metric.max) / metric.max * 28.0;
                format!("{x:.1},{y:.1}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn tick_zero_is_the_dashboard_mockup() {
        let ws = SimulatedWorkspace::new(1);
        let s = ws.state();
        assert_eq!(
            s.background_tasks,
            ["Checkpoint writer", "hash indexer", "snapshot cache"]
        );
        assert_eq!(
            s.job_counts(),
            JobCounts {
                total: 9,
                running: 1,
                done: 3,
                warnings: 1,
                failed: 1,
                interrupted: 1,
                queued: 2,
            }
        );
        let storage = s.storage();
        assert_eq!(storage.packages_mb, 100_400);
        assert_eq!(storage.free_mb, 655_776);
        let m = &s.metrics;
        let shown = [
            m.cpu.current(),
            m.ram.current(),
            m.network.current(),
            m.disk.current(),
        ]
        .map(f32::round);
        assert_eq!(shown, [31.0, 60.0, 105.0, 9.0]);
        // The sparklines redraw the mockup's points.
        assert!(spark(&m.cpu).starts_with("0.0,22.1 4.1,19.0 8.3,19.6"));
        assert!(spark(&m.cpu).ends_with("115.9,19.2 120.0,21.3"));
        assert!(spark(&m.network).ends_with("115.9,24.6 120.0,22.6"));
        assert_eq!(s.unread_notifications, 4);
        assert_eq!(s.plugin_updates.len(), 1);
        assert_eq!(s.activity[0].time, "14:31");
    }

    #[test]
    fn the_focus_job_writes_checkpoints_then_completes_with_warnings() {
        let mut ws = SimulatedWorkspace::new(7);
        // 43 + 2.2 * 8 = 60.6: cp-12 at 60%.
        assert!(ws.advance(7).is_empty());
        assert_eq!(ws.state().activity[0].reference, "MX-2038");
        ws.advance(1);
        let job = &ws.state().jobs[0];
        assert_eq!((job.checkpoint, job.status), (60, JobStatus::Running));
        assert_eq!(
            ws.state().activity[0].text,
            "MX-2041 checkpoint cp-12 written at 60%."
        );
        assert_eq!(ws.state().activity[0].time, "14:32");
        // 43 + 2.2 * 26 = 100.2: done after 26 seconds.
        assert!(ws.advance(17).is_empty());
        let notices = ws.advance(1);
        assert_eq!(
            notices,
            vec![Notice {
                text: "MX-2041 completed with warnings.".into(),
                kind: EventKind::Warn,
            }]
        );
        let s = ws.state();
        assert_eq!(s.jobs[0].status, JobStatus::CompletedWithWarnings);
        // Nothing runs now: the agent is down to its idle cache.
        assert_eq!(s.background_tasks, ["Snapshot cache (idle)"]);
        assert_eq!((s.jobs[0].pct, s.jobs[0].checkpoint), (100.0, 100));
        assert_eq!(s.activity[0].text, "MX-2041 completed with warnings.");
        assert_eq!(
            s.activity[1].text,
            "MX-2041 checkpoint cp-16 written at 80%."
        );
        assert_eq!(s.unread_notifications, 5);
        assert_eq!(s.job_counts().running, 0);
        assert!(s.active_job().is_none());
    }

    #[test]
    fn metrics_walk_within_bounds_and_keep_thirty_samples() {
        let mut ws = SimulatedWorkspace::new(3);
        let before = ws.state().metrics.clone();
        ws.advance(200);
        let m = &ws.state().metrics;
        for (metric, min, max) in [
            (&m.cpu, 4.0, 96.0),
            (&m.ram, 40.0, 92.0),
            (&m.network, 1.0, 400.0),
            (&m.disk, 1.0, 98.0),
        ] {
            assert_eq!(metric.samples.len(), 30);
            assert!(metric.samples.iter().all(|v| (min..=max).contains(v)));
        }
        assert_ne!(m.cpu.samples, before.cpu.samples);
        // With no job running the CPU settles near its idle target of 18%.
        let mean = m.cpu.samples.iter().sum::<f32>() / 30.0;
        assert!((10.0..26.0).contains(&mean), "{mean}");
    }

    #[test]
    fn a_paused_job_stays_put_until_resumed() {
        let mut ws = SimulatedWorkspace::new(5);
        let notice = ws.set_paused("MX-2041", true).expect("paused");
        assert_eq!(notice.text, "MX-2041 paused (simulated).");
        assert_eq!(ws.state().activity[0].text, "MX-2041 paused.");
        ws.advance(5);
        assert_eq!(ws.state().jobs[0].pct, 43.0);
        assert_eq!(ws.state().job_counts().running, 1);
        assert!(ws.set_paused("MX-2041", true).is_none(), "already paused");
        assert!(
            ws.set_paused("MX-2042", false).is_none(),
            "queued, not paused"
        );
        ws.set_paused("MX-2041", false).expect("resumed");
        ws.advance(1);
        assert!((ws.state().jobs[0].pct - 45.2).abs() < 1e-4);
    }

    /// `bgText` follows `jobsC.running`, which counts paused jobs too (Main.dc.html):
    /// pausing never changes it, so `set_paused` leaves the tasks as they are.
    #[test]
    fn a_paused_job_keeps_the_agent_busy() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.set_paused(FOCUS_JOB, true).expect("paused");
        assert_eq!(ws.state().job_counts().running, 1);
        assert_eq!(ws.state().background_tasks.len(), 3);
    }

    /// Migration Preview's numbers, as Edge shows them for the recommended selection on
    /// its recommended methods: Skip leaves the counts and the item's conflicts, an
    /// installed dependency adds a change, and WSL 2 plans a restart.
    #[test]
    fn preview_follows_the_selection() {
        use crate::application::services::workspace::{conflict_count, preview_summary};
        let mut ws = SimulatedWorkspace::new(1);
        ws.select_recommended();
        ws.apply_recommended_methods();
        let s = preview_summary(ws.state());
        assert_eq!(
            (s.items, s.size.clone(), s.installs, s.changes),
            (14, "173.0 GB".to_owned(), 5, 14)
        );
        assert!(!s.restart);
        assert!(s.guided);
        assert_eq!(s.unselected, 1);
        assert_eq!(conflict_count(ws.state(), "chrome"), 1);
        assert_eq!(conflict_count(ws.state(), "node"), 0);
        ws.set_method("chrome", Some(Method::Skip));
        let s = preview_summary(ws.state());
        assert_eq!((s.items, s.changes), (13, 13));
        assert_eq!(conflict_count(ws.state(), "chrome"), 0);
        ws.set_method("vscode", Some(Method::Export));
        assert_eq!(preview_summary(ws.state()).installs, 4);
        ws.set_dependency("vsbuild", Decision::Install);
        let s = preview_summary(ws.state());
        assert_eq!(s.changes, 14);
        assert!(!s.restart);
        ws.set_dependency("wsl2", Decision::Skip);
        assert!(!preview_summary(ws.state()).restart);
        ws.set_dependency("wsl2", Decision::Install);
        let s = preview_summary(ws.state());
        assert_eq!(s.changes, 15);
        assert!(s.restart);
        ws.set_method("ps", Some(Method::Skip));
        ws.set_method("office", Some(Method::Skip));
        assert!(!preview_summary(ws.state()).guided);
        ws.toggle_item("node");
        assert_eq!(preview_summary(ws.state()).unselected, 2);
    }

    /// `risk`: secrets high; the data folders, the database and Docker medium.
    #[test]
    fn risk_follows_the_mockup() {
        let ws = SimulatedWorkspace::new(1);
        let risk = |id: &str| ws.state().items.iter().find(|i| i.id == id).expect(id).risk;
        assert_eq!(risk("ssh"), Some(Risk::High));
        for id in ["docs", "projects", "pg", "docker"] {
            assert_eq!(risk(id), Some(Risk::Medium), "{id}");
        }
        assert_eq!(risk("vscode"), Some(Risk::Low));
        let counts = Risk::ALL.map(|r| {
            ws.state()
                .items
                .iter()
                .filter(|i| i.risk == Some(r))
                .count()
        });
        assert_eq!(counts, [1, 4, 12]);
    }

    /// `sims.val`: one check a second, eight in all; the checks follow the selection,
    /// the dependency decisions and the destination's free space when the run starts.
    #[test]
    fn validation_runs_one_check_a_second() {
        use crate::application::services::workspace::{ValidationOutcome, ValidationState};
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
        assert_eq!(ws.state().validation.checks.len(), 8, "titles before a run");
        ws.set_selected(&["docker".to_owned(), "vscode".to_owned()], true);
        ws.apply_recommended_methods();
        ws.start_validation(Some("d3"), Default::default());
        let v = &ws.state().validation;
        assert_eq!(v.states()[0], ValidationState::Running);
        assert_eq!(v.states()[1], ValidationState::Pending);
        assert_eq!(
            v.checks[1].detail,
            "2 items listed, each with the method you chose."
        );
        assert_eq!(v.checks[6].outcome, ValidationOutcome::Passed);
        ws.advance(7);
        let v = &ws.state().validation;
        assert_eq!((v.status, v.completed), (RunStatus::Running, 7));
        assert_eq!(v.summary().percent, 88);
        ws.advance(1);
        let v = &ws.state().validation;
        assert_eq!((v.status, v.summary().percent), (RunStatus::Done, 100));
        assert_eq!((v.summary().passed, v.summary().warnings), (7, 1));
        // An item set to Skip takes no room.
        let room = ws.state().validation.checks[4].detail.clone();
        ws.set_method("vscode", Some(Method::Skip));
        ws.start_validation(Some("d3"), Default::default());
        assert_ne!(ws.state().validation.checks[4].detail, room);
        ws.set_method("vscode", None);
        ws.apply_recommended_methods();
        ws.start_validation(Some("d3"), Default::default());
        assert_eq!(ws.state().validation.checks[4].detail, room);
        // Skipping a needed dependency turns its check into a warning on the next run.
        ws.set_dependency("wsl2", Decision::Skip);
        ws.start_validation(Some("d3"), Default::default());
        let v = &ws.state().validation;
        assert_eq!(v.checks[6].outcome, ValidationOutcome::Warning);
        assert_eq!(
            v.checks[6].detail,
            "1 dependency was skipped by you. Dependent items may run with limits."
        );
        // No destination: no free space, so the check fails.
        ws.start_validation(None, Default::default());
        let v = &ws.state().validation;
        assert_eq!(v.checks[4].outcome, ValidationOutcome::Failed);
        assert!(v.checks[4].detail.starts_with("Only 0 MB free; about "));
        ws.reset_validation();
        assert_eq!(ws.state().validation.status, RunStatus::Idle);
        assert_eq!(ws.state().validation.completed, 0);
    }

    /// What the validation checked changing forgets the run: every selection, method
    /// and dependency change.
    #[test]
    fn validation_resets_when_its_inputs_change() {
        type Change = (&'static str, fn(&mut SimulatedWorkspace));
        let changes: [Change; 9] = [
            ("toggle_item", |ws| ws.toggle_item("git")),
            ("set_selected", |ws| {
                ws.set_selected(&["git".to_owned()], true)
            }),
            ("select_recommended", |ws| {
                ws.select_recommended();
            }),
            ("clear_selection", |ws| ws.clear_selection()),
            ("set_method", |ws| ws.set_method("docker", None)),
            ("apply_recommended_methods", |ws| {
                ws.apply_recommended_methods();
            }),
            ("set_dependency", |ws| {
                ws.set_dependency("wsl2", Decision::Skip)
            }),
            ("approve_dependencies", |ws| {
                ws.approve_dependencies(&["wsl2".to_owned()]);
            }),
            ("reset_dependencies", |ws| ws.reset_dependencies()),
        ];
        for (name, change) in changes {
            let mut ws = SimulatedWorkspace::new(1);
            ws.set_selected(&["docker".to_owned()], true);
            ws.apply_recommended_methods();
            ws.start_validation(Some("d3"), Default::default());
            ws.advance(8);
            assert_eq!(ws.state().validation.status, RunStatus::Done, "{name}");
            change(&mut ws);
            assert_eq!(ws.state().validation.status, RunStatus::Idle, "{name}");
            assert_eq!(ws.state().validation.completed, 0, "{name}");
        }
    }

    /// `sims.diag`: one check a second; without elevation the run pauses on the HKLM
    /// check (the fifth), and elevation lets it finish.
    #[test]
    fn diagnostics_pause_for_permission_then_finish() {
        use crate::application::services::workspace::{CheckState, DiagnosticsSummary};
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        ws.start_diagnostics("d1");
        let d = &ws.state().diagnostics;
        assert_eq!(
            d.checks[0].detail,
            "Windows 10 Pro 22H2 (19045.4780). Supported source for migration."
        );
        assert_eq!(d.states()[0], CheckState::Running);
        ws.advance(4);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        assert_eq!(ws.state().diagnostics.completed, 4);
        ws.advance(1);
        let d = &ws.state().diagnostics;
        assert_eq!((d.status, d.completed), (RunStatus::Blocked, 4));
        assert_eq!(
            d.states(),
            [
                [CheckState::Passed; 4].as_slice(),
                &[CheckState::NeedsPermission],
                &[CheckState::Pending; 3],
            ]
            .concat()
        );
        assert_eq!(
            d.summary(),
            DiagnosticsSummary {
                passed: 4,
                warnings: 0,
                needs_permission: 1,
                percent: 50
            }
        );
        ws.advance(3);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Blocked);
        let notice = ws.grant_elevation();
        assert_eq!(
            notice.text,
            "Elevation granted for this session (simulated UAC prompt)."
        );
        assert!(ws.state().elevated);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        ws.advance(3);
        assert_eq!(ws.state().diagnostics.completed, 7);
        ws.advance(1);
        let d = &ws.state().diagnostics;
        assert_eq!((d.status, d.completed), (RunStatus::Done, 8));
        assert_eq!(
            d.summary(),
            DiagnosticsSummary {
                passed: 6,
                warnings: 1,
                needs_permission: 0,
                percent: 100
            }
        );
        assert_eq!(d.states()[4], CheckState::Passed);
        assert_eq!(d.states()[6], CheckState::Note);
        ws.reset_diagnostics();
        assert_eq!(ws.state().diagnostics.status, RunStatus::Idle);
        assert_eq!(ws.state().diagnostics.summary().percent, 0);
    }

    /// `sims.scan`: one category a second to ten; a source change makes the snapshot
    /// stale, and re-validating reads again from the seventh category.
    /// Methods only for selected items and only those the item offers; recommended
    /// ones fill the gaps; deselecting drops the method (`selectItem`).
    #[test]
    fn methods_follow_the_selection() {
        let mut ws = SimulatedWorkspace::new(1);
        let method = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .items
                .iter()
                .find(|i| i.id == id)
                .and_then(|i| i.method)
        };
        ws.set_method("pg", Some(Method::Dump));
        assert_eq!(method(&ws, "pg"), None, "not selected");
        let ids = ["pg", "ssh", "vscode"].map(String::from);
        ws.set_selected(&ids, true);
        ws.set_method("pg", Some(Method::Copy));
        assert_eq!(method(&ws, "pg"), None, "not offered");
        ws.set_method("pg", Some(Method::Skip));
        assert_eq!(method(&ws, "pg"), Some(Method::Skip));
        assert_eq!(
            crate::application::services::workspace::unset_methods(&ws.state().items),
            2
        );
        let notice = ws.apply_recommended_methods();
        assert_eq!(notice.text, RECOMMENDED_METHODS);
        assert_eq!(method(&ws, "pg"), Some(Method::Skip), "set rows stay");
        assert_eq!(method(&ws, "ssh"), Some(Method::Skip));
        assert_eq!(method(&ws, "vscode"), Some(Method::Reinstall));
        assert_eq!(method(&ws, "git"), None, "unselected rows stay unset");
        ws.set_method("vscode", None);
        assert_eq!(method(&ws, "vscode"), None);
        ws.set_method("vscode", Some(Method::Copy));
        ws.toggle_item("vscode");
        ws.toggle_item("vscode");
        assert_eq!(method(&ws, "vscode"), None, "deselecting drops it");
        ws.set_selected(&ids[..1], false);
        assert_eq!(method(&ws, "pg"), None);
        ws.set_method("ssh", Some(Method::Export));
        ws.clear_selection();
        assert_eq!(method(&ws, "ssh"), None);
    }

    /// Selected, with methods, dependencies approved and validated for WORKSTATION-NEW:
    /// only the conflicts are left.
    fn ready_but_conflicts() -> SimulatedWorkspace {
        let mut ws = SimulatedWorkspace::new(1);
        ws.select_recommended();
        ws.apply_recommended_methods();
        let needed: Vec<String> = needed_dependencies(ws.state())
            .iter()
            .map(|(d, _)| d.id.clone())
            .collect();
        ws.approve_dependencies(&needed);
        ws.start_validation(Some("d3"), Default::default());
        ws.advance(8);
        ws
    }

    /// Each reason a migration may not start, in the order they are checked.
    #[test]
    fn start_blockers_in_order() {
        use StartBlocker::*;
        let d3 = Some("d3");
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(start_blocker(ws.state(), d3), Some(NothingSelected));
        ws.select_recommended();
        assert_eq!(start_blocker(ws.state(), d3), Some(MethodsUnset));
        ws.apply_recommended_methods();
        assert_eq!(start_blocker(ws.state(), d3), Some(DependenciesPending));
        let mut ws = ready_but_conflicts();
        assert_eq!(start_blocker(ws.state(), d3), Some(ConflictsUnresolved));
        assert_eq!(start_blocker(ws.state(), Some("d4")), Some(NotValidated));
        assert_eq!(start_blocker(ws.state(), None), Some(NotValidated));
        ws.state.validation.checks[0].outcome = ValidationOutcome::Failed;
        assert_eq!(start_blocker(ws.state(), d3), Some(ValidationFailed));
        ws.state.validation.checks[0].outcome = ValidationOutcome::Passed;
        ws.resolve_safest(d3);
        assert_eq!(start_blocker(ws.state(), d3), None);
        // A run made with no destination counts for none.
        let mut none = ready_but_conflicts();
        none.start_validation(None, Default::default());
        none.advance(8);
        none.resolve_safest(None);
        assert_eq!(start_blocker(none.state(), None), Some(NotValidated));
        // A run in progress, or one for an older selection, does not count.
        ws.state.validation.status = RunStatus::Running;
        assert_eq!(start_blocker(ws.state(), d3), Some(NotValidated));
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(d3);
        let first = ws.state().items.iter().find(|i| i.selected).expect("one");
        let id = first.id.clone();
        ws.set_method(&id, Some(Method::Skip));
        assert_eq!(start_blocker(ws.state(), d3), Some(NotValidated));
        // Every selected item skipped: nothing to migrate.
        let ids: Vec<String> = ws
            .state()
            .items
            .iter()
            .filter(|i| i.selected)
            .map(|i| i.id.clone())
            .collect();
        for id in &ids {
            ws.set_method(id, Some(Method::Skip));
        }
        assert_eq!(start_blocker(ws.state(), d3), Some(NothingSelected));
    }

    /// Resolutions hold for the destination they were made for.
    #[test]
    fn conflict_resolutions_belong_to_a_destination() {
        use crate::application::services::workspace::{conflicts_for, pending_conflicts};
        let mut ws = ready_but_conflicts();
        let total = pending_conflicts(ws.state(), Some("d3"));
        assert!(total > 1);
        ws.resolve_safest(Some("d3"));
        assert_eq!(pending_conflicts(ws.state(), Some("d3")), 0);
        assert_eq!(pending_conflicts(ws.state(), Some("d4")), total);
        assert!(
            conflicts_for(ws.state(), Some("d4"))
                .iter()
                .all(|c| c.choice.is_none())
        );
        let id = conflicts_for(ws.state(), Some("d4"))[0].id.clone();
        ws.set_conflict(&id, ConflictResolution::KeepDestination, Some("d4"));
        assert_eq!(pending_conflicts(ws.state(), Some("d4")), total - 1);
        assert_eq!(
            pending_conflicts(ws.state(), Some("d3")),
            total,
            "back on WORKSTATION-NEW, its resolutions are gone"
        );
        ws.reset_conflicts();
        assert_eq!(ws.state().conflicts_destination, None);
    }

    #[test]
    fn start_job_refuses_without_changing_anything() {
        let mut ws = ready_but_conflicts();
        let jobs = ws.state().jobs.clone();
        let activity = ws.state().activity.clone();
        let unread = ws.state().unread_notifications;
        assert_eq!(
            ws.start_job("d1", "d3", "LAN"),
            Err(StartBlocker::ConflictsUnresolved)
        );
        assert_eq!(ws.state().jobs, jobs);
        assert_eq!(ws.state().activity, activity);
        assert_eq!(ws.state().unread_notifications, unread);
        ws.resolve_safest(Some("d3"));
        assert_eq!(
            ws.start_job("d1", "d4", "LAN"),
            Err(StartBlocker::NotValidated)
        );
        assert_eq!(ws.state().jobs, jobs);
    }

    /// A validation that checked no written package file does not allow a start.
    #[test]
    fn start_job_needs_a_checked_package_file() {
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(Some("d3"));
        assert_eq!(start_blocker(ws.state(), Some("d3")), None);
        ws.state.validation.written = false;
        let jobs = ws.state().jobs.clone();
        assert_eq!(
            ws.start_job("d1", "d3", "LAN"),
            Err(StartBlocker::PackageNotWritten)
        );
        assert_eq!(ws.state().jobs, jobs);
    }

    /// Items installed by hand or skipped write no data, so their size is not counted.
    #[test]
    fn data_size_leaves_out_what_nothing_writes() {
        let ws = SimulatedWorkspace::new(1);
        let item = |method, size_mb| CatalogItem {
            method,
            size_mb,
            ..ws.state().items[0].clone()
        };
        let items = [
            item(Some(Method::Copy), Some(2)),
            item(Some(Method::Guided), Some(100)),
            item(Some(Method::Skip), Some(100)),
            item(None, Some(3)),
        ];
        assert_eq!(data_size(items.iter()), "5 MB");
        assert_eq!(data_size(items[1..3].iter()), "0 MB");
        // A size nobody reported on a manual item does not make the total uncertain.
        let guided = item(Some(Method::Guided), None);
        assert_eq!(data_size([&items[0], &guided].into_iter()), "2 MB");
    }

    /// `startJob`: MX-2044 first, running, followed; logged and notified once.
    #[test]
    fn start_job_starts_the_migration() {
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(Some("d3"));
        let count = ws.state().jobs.len();
        let unread = ws.state().unread_notifications;
        let notice = ws.start_job("d1", "d3", "LAN").expect("starts");
        assert_eq!(
            notice.text,
            "MX-2044 started (simulated). Source is read-only."
        );
        assert_eq!(notice.kind, EventKind::Info);
        let s = ws.state();
        assert_eq!(s.jobs.len(), count + 1);
        let job = &s.jobs[0];
        assert_eq!(
            (
                job.id.as_str(),
                job.title.as_str(),
                job.status,
                job.pct,
                job.checkpoint
            ),
            (
                "MX-2044",
                "WORKSTATION-OLD to WORKSTATION-NEW",
                JobStatus::Running,
                0.0,
                0
            )
        );
        assert_eq!(
            s.activity[0].text,
            "MX-2044 started: WORKSTATION-OLD to WORKSTATION-NEW."
        );
        assert_eq!(s.activity[0].reference, "MX-2044");
        assert_eq!(s.unread_notifications, unread + 1);
        let pct = |ws: &SimulatedWorkspace| {
            ws.state()
                .jobs
                .iter()
                .find(|j| j.id == FOCUS_JOB)
                .expect("MX-2041")
                .pct
        };
        let before = pct(&ws);
        ws.advance(1);
        assert_eq!(
            ws.state().jobs[0].pct,
            FOCUS_RATE,
            "the job the wizard follows"
        );
        assert!(
            (pct(&ws) - before - RATE).abs() < 1e-4,
            "MX-2041 slows down"
        );
        // Running or paused, it cannot be started over: its progress would be lost.
        let jobs = ws.state().jobs.clone();
        let activity = ws.state().activity.clone();
        let unread = ws.state().unread_notifications;
        assert_eq!(
            ws.start_job("d1", "d3", "LAN"),
            Err(StartBlocker::AlreadyRunning)
        );
        ws.set_paused("MX-2044", true).expect("paused");
        let jobs_paused = ws.state().jobs.clone();
        assert_eq!(
            ws.start_job("d1", "d3", "LAN"),
            Err(StartBlocker::AlreadyRunning)
        );
        assert_eq!(ws.state().jobs, jobs_paused);
        assert_eq!(jobs[0].pct, FOCUS_RATE);
        assert_eq!(ws.state().unread_notifications, unread);
        assert_eq!(
            ws.state().activity.len(),
            activity.len() + 1,
            "only the pause"
        );
        // Once it has ended, a new run replaces it (`startJob`'s filter).
        ws.set_paused("MX-2044", false).expect("resumed");
        ws.advance(60);
        assert!(!ws.state().jobs[0].status.is_active());
        ws.start_job("d1", "d3", "LAN").expect("again");
        assert_eq!(ws.state().jobs.len(), count + 1, "replaced, not added");
        assert_eq!(ws.state().jobs[0].pct, 0.0);
        // Interrupted, it waits for Recovery: a new start would drop its checkpoint.
        ws.advance(5);
        ws.interrupt_job("MX-2044").expect("interrupted");
        let jobs = ws.state().jobs.clone();
        assert_eq!(
            ws.start_job("d1", "d3", "LAN"),
            Err(StartBlocker::NeedsRecovery)
        );
        assert_eq!(ws.state().jobs, jobs);
    }

    /// The job records the whole selection with its methods, Skip included, and the
    /// transfer, as `startJob` does.
    #[test]
    fn start_job_records_the_selection_and_transfer() {
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(Some("d3"));
        let selected: Vec<(String, Method)> = ws
            .state()
            .items
            .iter()
            .filter(|i| i.selected)
            .map(|i| (i.id.clone(), i.method.unwrap_or(Method::Skip)))
            .collect();
        assert!(!selected.is_empty());
        ws.start_job("d1", "d3", "External SSD").expect("starts");
        let job = &ws.state().jobs[0];
        assert_eq!(job.items, selected);
        assert_eq!(job.transfer, "External SSD");
        assert_eq!((job.elapsed, job.reason.as_deref()), (0, None));
    }

    /// `jobFinalStatus`: Skip counts for nothing, a guided install or a warning item
    /// warns, and the job fails only when every item restored failed.
    #[test]
    fn final_status_follows_the_item_outcomes() {
        let job = |items: &[(&str, Method)]| {
            final_status(
                &items
                    .iter()
                    .map(|&(i, m)| (i.to_owned(), m))
                    .collect::<Vec<_>>(),
            )
        };
        use Method::{Copy, Dump, Export, Guided, Reinstall, Skip};
        assert_eq!(
            job(&[("docs", Copy), ("git", Reinstall)]),
            JobStatus::Completed
        );
        assert_eq!(job(&[("docs", Copy), ("pg", Skip)]), JobStatus::Completed);
        assert_eq!(job(&[("pg", Dump)]), JobStatus::CompletedWithWarnings);
        assert_eq!(job(&[("office", Guided)]), JobStatus::CompletedWithWarnings);
        assert_eq!(job(&[("node", Reinstall)]), JobStatus::Failed);
        assert_eq!(
            job(&[("node", Reinstall), ("vsc", Skip)]),
            JobStatus::Failed
        );
        assert_eq!(
            job(&[("node", Reinstall), ("docs", Copy)]),
            JobStatus::CompletedWithWarnings
        );
        assert_eq!(job(&[("node", Export)]), JobStatus::Completed);
        // The fixtures that finish: MX-2041 ends with warnings (Docker, PostgreSQL).
        let mx2041 = JOBS.iter().find(|j| j.id == FOCUS_JOB).expect("MX-2041");
        let items: Vec<(String, Method)> = mx2041
            .items
            .iter()
            .map(|&(i, m)| (i.to_owned(), m))
            .collect();
        assert_eq!(final_status(&items), JobStatus::CompletedWithWarnings);
    }

    /// `jobItems`: each item takes a share of the job by `20 + sqrt(size)`; its state
    /// follows the job's. Skip items are not restored, so they are not listed.
    #[test]
    fn job_items_share_the_progress_by_weight() {
        let ws = SimulatedWorkspace::new(1);
        let job = |id: &str| {
            ws.state()
                .jobs
                .iter()
                .find(|j| j.id == id)
                .expect("job")
                .clone()
        };
        let view = |job: &JobSummary| {
            job_items(ws.state(), job)
                .into_iter()
                .map(|i| (i.id, (i.pct * 1000.0).round() / 1000.0, i.state))
                .collect::<Vec<_>>()
        };
        use ItemState::{Done, Interrupted, Paused, Pending, Running, Stopped};
        let mx2041 = job(FOCUS_JOB);
        assert_eq!(
            view(&mx2041),
            [
                ("vscode".to_owned(), 100.0, Done),
                ("git".to_owned(), 100.0, Done),
                ("docker".to_owned(), 100.0, Done),
                ("pg".to_owned(), 53.106, Running),
                ("docs".to_owned(), 0.0, Pending),
            ]
        );
        let items = job_items(ws.state(), &mx2041);
        assert_eq!(
            (items[3].name.as_str(), items[3].method, items[3].size_mb),
            ("PostgreSQL 16", Method::Dump, Some(18400))
        );
        let at = |status, pct| JobSummary {
            status,
            pct,
            ..mx2041.clone()
        };
        assert_eq!(view(&at(JobStatus::Paused, 43.0))[3].2, Paused);
        assert_eq!(view(&at(JobStatus::Cancelled, 43.0))[3].2, Stopped);
        assert_eq!(view(&at(JobStatus::Failed, 43.0))[3].2, ItemState::Failed);
        assert!(
            view(&at(JobStatus::Running, 100.0))
                .iter()
                .all(|i| i.2 == Done)
        );
        assert!(
            view(&at(JobStatus::Queued, 0.0))
                .iter()
                .all(|i| i.2 == Pending)
        );
        assert_eq!(
            view(&job("MX-2038"))[2],
            ("projects".to_owned(), 49.576, Interrupted)
        );
        // Skip takes no share: the others split the job as if it were not there.
        let mut skipped = mx2041.clone();
        skipped.items[4].1 = Method::Skip;
        let mut without = mx2041.clone();
        without.items.pop();
        assert_eq!(view(&skipped), view(&without));
        assert_eq!(view(&skipped).len(), 4);
    }

    /// Every fixture job names catalog items.
    #[test]
    fn fixture_jobs_name_catalog_items() {
        let ws = SimulatedWorkspace::new(1);
        for job in &ws.state().jobs {
            assert!(!job.items.is_empty(), "{}", job.id);
            for (id, _) in &job.items {
                assert!(
                    ws.state().items.iter().any(|i| &i.id == id),
                    "{} names {id}",
                    job.id
                );
            }
        }
        let mx2038 = ws
            .state()
            .jobs
            .iter()
            .find(|j| j.id == "MX-2038")
            .expect("MX-2038");
        assert_eq!(
            mx2038.reason.as_deref(),
            Some("Destination connection lost at 61% (cable unplugged).")
        );
        assert_eq!(
            (mx2038.transfer.as_str(), mx2038.elapsed),
            ("Direct PC-to-PC", 1980)
        );
    }

    /// Interrupt only a running job; cancel a running or paused one. Anything else is
    /// left as it is.
    fn job_status(ws: &SimulatedWorkspace, id: &str) -> JobStatus {
        ws.state()
            .jobs
            .iter()
            .find(|j| j.id == id)
            .expect("job")
            .status
    }

    /// Recovery lists jobs that stopped short with a checkpoint (`rec`), and shows the
    /// one followed if it is among them, else the first.
    #[test]
    fn recovery_lists_jobs_with_a_checkpoint() {
        let mut ws = SimulatedWorkspace::new(1);
        let listed: Vec<_> = ws
            .state()
            .jobs
            .iter()
            .filter(|j| is_recoverable(j))
            .map(|j| j.id.as_str())
            .collect();
        assert_eq!(listed, ["MX-2038", "MX-2036"], "MX-2035 is cancelled");
        let shown = |ws: &SimulatedWorkspace| recovery_job(ws.state()).map(|j| j.id.clone());
        assert_eq!(shown(&ws).as_deref(), Some("MX-2038"), "MX-2041 runs");
        ws.focus_job("MX-2036");
        assert_eq!(shown(&ws).as_deref(), Some("MX-2036"));
        // Stopped before its first checkpoint, there is nothing to resume from.
        ws.focus_job(FOCUS_JOB);
        ws.interrupt_job(FOCUS_JOB).expect("interrupted");
        let mut job = ws.state().jobs[0].clone();
        job.checkpoint = 0;
        assert!(!is_recoverable(&job));
        job.checkpoint = 5;
        assert!(is_recoverable(&job));
    }

    /// Verification: only a finished job, one item a second, done once every item is in
    /// (`sims.verify`); kept for the job it ran on, and dropped when that job starts over
    /// or resumes.
    #[test]
    fn a_finished_job_is_verified_one_item_a_second() {
        let mut ws = ready_but_conflicts();
        // Running, queued, interrupted and cancelled jobs are not finished.
        for id in [FOCUS_JOB, "MX-2042", "MX-2038", "MX-2035"] {
            ws.verify_job(id);
            assert_eq!(ws.state().verification, JobRun::default(), "{id}");
        }
        ws.verify_job("MX-2039");
        let of = |ws: &SimulatedWorkspace, id| ws.state().verification.of(id);
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Running, 0));
        ws.advance(3);
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Running, 3), "of four items");
        ws.advance(1);
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Done, 4));
        ws.advance(5);
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Done, 4), "stays done");
        assert_eq!(of(&ws, "MX-2040"), (RunStatus::Idle, 0), "another job's");
        // A failed job is finished too; its single item is in after a second.
        ws.verify_job("MX-2040");
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Idle, 0), "replaced");
        ws.advance(1);
        assert_eq!(of(&ws, "MX-2040"), (RunStatus::Done, 1));
        ws.verify_job("MX-2036");
        assert_eq!(of(&ws, "MX-2036"), (RunStatus::Running, 0));
        // A finished job with no items is done after one second, with none in.
        ws.state.jobs[1].status = JobStatus::Completed;
        ws.state.jobs[1].items.clear();
        let empty = ws.state.jobs[1].id.clone();
        ws.verify_job(&empty);
        ws.advance(1);
        assert_eq!(of(&ws, &empty), (RunStatus::Done, 1));
        ws.verify_job("MX-2036");
        // Verifying again starts over.
        ws.advance(1);
        ws.verify_job("MX-2036");
        assert_eq!(of(&ws, "MX-2036"), (RunStatus::Running, 0));
        // Resuming a job drops its result; another job's stays.
        ws.verify_job("MX-2040");
        ws.advance(1);
        ws.validate_checkpoint("MX-2038");
        ws.advance(5);
        ws.resume_from("MX-2038").expect("resumed");
        assert_eq!(of(&ws, "MX-2040"), (RunStatus::Done, 1));
        ws.verify_job("MX-2036");
        ws.advance(1);
        assert_eq!(of(&ws, "MX-2036"), (RunStatus::Done, 1));
        ws.validate_checkpoint("MX-2036");
        ws.advance(5);
        ws.resume_from("MX-2036").expect("resumed");
        assert_eq!(of(&ws, "MX-2036"), (RunStatus::Idle, 0));
        ws.verify_job("MX-2039");
        ws.advance(4);
        ws.resolve_safest(Some("d3"));
        ws.start_job("d1", "d3", "LAN").expect("starts");
        assert_eq!(of(&ws, "MX-2039"), (RunStatus::Done, 4), "not that job");
        ws.interrupt_job(NEW_JOB).expect("interrupted");
        ws.state.jobs[0].status = JobStatus::Completed;
        ws.verify_job(NEW_JOB);
        ws.advance(5);
        ws.start_job("d1", "d3", "LAN").expect("starts again");
        assert_eq!(of(&ws, NEW_JOB), (RunStatus::Idle, 0), "started over");
    }

    /// Discarding a verified failed job (Recovery) cancels it, and its result goes with it.
    #[test]
    fn cancelling_a_job_drops_its_verification() {
        let mut ws = ready_but_conflicts();
        ws.verify_job("MX-2036");
        ws.advance(1);
        assert_eq!(ws.state().verification.of("MX-2036").0, RunStatus::Done);
        ws.verify_job("MX-2040");
        ws.advance(1);
        // Another job's run stays when a different job is cancelled.
        ws.cancel_job("MX-2036").expect("cancelled");
        assert_eq!(ws.state().verification.of("MX-2040").0, RunStatus::Done);
        ws.verify_job("MX-2039");
        ws.advance(4);
        ws.cancel_job("MX-2036");
        assert_eq!(ws.state().verification.of("MX-2039").0, RunStatus::Done);
        // The run of the job itself is dropped.
        let mut ws = ready_but_conflicts();
        ws.verify_job("MX-2036");
        ws.advance(1);
        ws.cancel_job("MX-2036").expect("cancelled");
        assert_eq!(ws.state().verification, JobRun::default());
    }

    /// Retry fixes a failed item of the job it is pressed on, once (`retryItem`).
    #[test]
    fn retrying_a_failed_item_succeeds_once() {
        use crate::application::services::workspace::{ResultCounts, job_results};
        let counts = |ws: &SimulatedWorkspace| {
            let job = ws
                .state()
                .jobs
                .iter()
                .find(|j| j.id == "MX-2040")
                .expect("job");
            ResultCounts::of(&job_results(ws.state(), job))
        };
        let mut ws = SimulatedWorkspace::with_failing_job();
        assert_eq!(counts(&ws).fail, 1);
        // Only a failed item retries.
        assert_eq!(ws.retry_item("MX-2040", "docs"), None);
        assert_eq!(ws.retry_item("MX-2040", "git"), None);
        // A retry on record for an item that did not fail changes nothing.
        ws.state.retried.push(("MX-2040".into(), "docs".into()));
        assert_eq!(counts(&ws).skip, 1);
        ws.state.retried.pop();
        assert_eq!(ws.retry_item("MX-9999", "node"), None);
        let notice = ws.retry_item("MX-2040", "node").expect("retried");
        assert_eq!(
            notice.text,
            "Retry succeeded (simulated). Item re-verified."
        );
        assert_eq!(notice.kind, EventKind::Ok);
        let after = counts(&ws);
        assert_eq!((after.fail, after.ok), (0, 1));
        assert_eq!(ws.retry_item("MX-2040", "node"), None, "already fixed");
        // The same item on another job is a different item.
        assert!(!ws.state().is_retried("MX-2039", "node"));
    }

    /// A retry belongs to its job's run: resuming or cancelling the job drops it, and
    /// another job's stays.
    #[test]
    fn a_retry_goes_with_its_run() {
        let mut ws = SimulatedWorkspace::with_failing_job();
        ws.retry_item("MX-2040", "node");
        ws.state.retried.push(("MX-2039".into(), "node".into()));
        ws.cancel_job("MX-2038");
        assert_eq!(ws.state().retried.len(), 2, "another job's cancel");
        let job = ws
            .state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2038")
            .expect("job");
        job.status = JobStatus::Interrupted;
        ws.state.retried.push(("MX-2038".into(), "node".into()));
        ws.validate_checkpoint("MX-2038");
        ws.advance(5);
        ws.resume_from("MX-2038").expect("resumed");
        assert!(!ws.state().is_retried("MX-2038", "node"));
        assert!(ws.state().is_retried("MX-2040", "node"));
        ws.state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2040")
            .expect("job")
            .status = JobStatus::Interrupted;
        ws.cancel_job("MX-2040").expect("cancelled");
        assert!(!ws.state().is_retried("MX-2040", "node"));
        assert!(ws.state().is_retried("MX-2039", "node"));
    }

    /// The wizard starts MX-2044 every time, so a retry from an earlier run of it must not
    /// carry over; another job's stays.
    #[test]
    fn starting_a_job_over_forgets_its_retries() {
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(Some("d3"));
        ws.start_job("d1", "d3", "LAN").expect("starts");
        ws.cancel_job(NEW_JOB).expect("cancelled");
        ws.state.retried.push((NEW_JOB.into(), "node".into()));
        ws.state.retried.push(("MX-2039".into(), "node".into()));
        ws.start_job("d1", "d3", "LAN").expect("starts again");
        assert!(!ws.state().is_retried(NEW_JOB, "node"));
        assert!(ws.state().is_retried("MX-2039", "node"));
    }

    /// Guided and failed items end the way the mockup says (`outcome`).
    #[test]
    fn item_outcomes_follow_the_method() {
        use crate::application::services::workspace::item_outcome;
        assert_eq!(
            item_outcome("vscode", Method::Reinstall),
            (ItemOutcome::Ok, "Applied and checked.")
        );
        assert_eq!(
            item_outcome("vscode", Method::Skip),
            (
                ItemOutcome::Skip,
                "Skipped by your choice. Nothing was changed on the destination."
            )
        );
        assert_eq!(
            item_outcome("node", Method::Reinstall),
            (
                ItemOutcome::Fail,
                "winget source unreachable and the installer is not in the local package cache."
            )
        );
        for (id, note) in [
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
        ] {
            assert_eq!(
                item_outcome(id, Method::Export),
                (ItemOutcome::Warn, note),
                "{id}"
            );
        }
        assert_eq!(
            item_outcome("vscode", Method::Guided),
            (
                ItemOutcome::Warn,
                "Manual step pending. Follow the guided checklist to finish installation."
            )
        );
        assert_eq!(
            item_outcome("node", Method::Copy).0,
            ItemOutcome::Ok,
            "one method"
        );
        assert_eq!(item_outcome("python", Method::Export).0, ItemOutcome::Warn);
        assert_eq!(item_outcome("chrome", Method::Export).0, ItemOutcome::Warn);
    }

    /// The whole of Recovery: a wizard job stopped before its first checkpoint is
    /// started over; past it, the start waits for Recovery, and Resume waits for the
    /// checkpoint's five checks, on that job.
    #[test]
    fn a_job_resumes_only_from_a_validated_checkpoint() {
        let mut ws = ready_but_conflicts();
        ws.resolve_safest(Some("d3"));
        ws.start_job("d1", "d3", "LAN").expect("starts");
        ws.interrupt_job(NEW_JOB).expect("interrupted");
        assert_eq!(ws.state().jobs[0].checkpoint, 0);
        assert_eq!(
            start_blocker(ws.state(), Some("d3")),
            None,
            "no checkpoint to keep"
        );
        ws.start_job("d1", "d3", "LAN").expect("started over");
        ws.advance(10);
        ws.interrupt_job(NEW_JOB).expect("interrupted");
        let job = ws.state().jobs[0].clone();
        assert_eq!(job.checkpoint, 20, "at {}%", job.pct);
        assert_eq!(
            start_blocker(ws.state(), Some("d3")),
            Some(StartBlocker::NeedsRecovery)
        );
        assert_eq!(ws.resume_from(NEW_JOB), None, "not validated");
        // Only a recoverable job is validated.
        ws.validate_checkpoint(FOCUS_JOB);
        assert_eq!(ws.state().checkpoint_validation, JobRun::default());
        ws.validate_checkpoint(NEW_JOB);
        ws.advance(4);
        assert_eq!(
            ws.state().checkpoint_validation.of(NEW_JOB),
            (RunStatus::Running, 4)
        );
        assert_eq!(ws.resume_from(NEW_JOB), None, "one check to go");
        ws.advance(1);
        let validation = &ws.state().checkpoint_validation;
        assert_eq!(validation.of(NEW_JOB), (RunStatus::Done, CHECKPOINT_CHECKS));
        assert_eq!(
            validation.of("MX-2038"),
            (RunStatus::Idle, 0),
            "another job's"
        );
        assert_eq!(ws.resume_from("MX-2038"), None, "MX-2038 was not validated");
        ws.focus_job("MX-2038");
        let notice = ws.resume_from(NEW_JOB).expect("resumed");
        assert_eq!(
            (notice.text.as_str(), notice.kind),
            (
                "Resumed MX-2044 from its validated checkpoint.",
                EventKind::Info
            )
        );
        let job = &ws.state().jobs[0];
        assert_eq!((job.status, job.pct), (JobStatus::Running, 20.0));
        assert_eq!(ws.state().focus_job, NEW_JOB);
        assert_eq!(ws.state().checkpoint_validation, JobRun::default());
        assert_eq!(
            start_blocker(ws.state(), Some("d3")),
            Some(StartBlocker::AlreadyRunning)
        );
        // Picking another job forgets the validation (`resetSim('rec')`).
        ws.validate_checkpoint("MX-2038");
        ws.reset_checkpoint_validation();
        assert_eq!(ws.state().checkpoint_validation, JobRun::default());
        // Discarded after its validation, a job no longer resumes.
        ws.validate_checkpoint("MX-2038");
        ws.advance(5);
        ws.cancel_job("MX-2038").expect("discarded");
        assert_eq!(ws.resume_from("MX-2038"), None);
        assert_eq!(job_status(&ws, "MX-2038"), JobStatus::Cancelled);
    }

    #[test]
    fn interrupt_and_cancel_follow_the_job_status() {
        let mut ws = SimulatedWorkspace::new(1);
        let before = ws.state().jobs.clone();
        // A queued job is cancelled from Job Center (see `a_queued_job_is_cancelled`), but
        // it never runs, so it cannot be interrupted.
        assert_eq!(ws.interrupt_job("MX-2042"), None, "queued");
        for id in ["MX-2040", "MX-2035", "MX-9999"] {
            assert_eq!(ws.interrupt_job(id), None, "{id}");
            assert_eq!(ws.cancel_job(id), None, "{id}");
        }
        assert_eq!(ws.interrupt_job("MX-2038"), None, "interrupted");
        assert_eq!(ws.state().jobs, before);
        let notice = ws.interrupt_job(FOCUS_JOB).expect("interrupted");
        assert_eq!(notice.text, "MX-2041 interrupted (simulated).");
        assert_eq!(notice.kind, EventKind::Warn);
        let job = |ws: &SimulatedWorkspace| {
            ws.state()
                .jobs
                .iter()
                .find(|j| j.id == FOCUS_JOB)
                .expect("MX-2041")
                .clone()
        };
        assert_eq!(job(&ws).status, JobStatus::Interrupted);
        assert_eq!(
            job(&ws).reason.as_deref(),
            Some("Destination connection lost at 43% (simulated).")
        );
        assert_eq!(
            (
                ws.state().activity[0].text.as_str(),
                ws.state().activity[0].kind
            ),
            ("MX-2041 interrupted.", EventKind::Warn)
        );
        // Interrupted or failed, Recovery's Discard cancels it (`rollback`).
        for id in [FOCUS_JOB, "MX-2036"] {
            ws.cancel_job(id).expect(id);
            assert_eq!(job_status(&ws, id), JobStatus::Cancelled, "{id}");
        }

        let mut ws = SimulatedWorkspace::new(1);
        ws.set_paused(FOCUS_JOB, true).expect("paused");
        assert_eq!(ws.interrupt_job(FOCUS_JOB), None, "paused");
        let notice = ws.cancel_job(FOCUS_JOB).expect("cancelled");
        assert_eq!(
            (notice.text.as_str(), notice.kind),
            ("MX-2041 cancelled (simulated).", EventKind::Info)
        );
        assert_eq!(job(&ws).status, JobStatus::Cancelled);
        assert_eq!(job(&ws).pct, 43.0, "kept where it stopped");
        assert_eq!(
            (
                ws.state().activity[0].text.as_str(),
                ws.state().activity[0].kind
            ),
            ("MX-2041 cancelled.", EventKind::Warn)
        );
        let mut ws = SimulatedWorkspace::new(1);
        ws.cancel_job(FOCUS_JOB).expect("running cancels too");
        assert_eq!(job(&ws).status, JobStatus::Cancelled);
    }

    /// The focused job runs faster; 4× speeds jobs only. Unknown ids and speeds are
    /// ignored. Every running tick adds a second.
    #[test]
    fn focus_and_speed_set_the_job_rate() {
        let mut ws = SimulatedWorkspace::new(1);
        let job = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .jobs
                .iter()
                .find(|j| j.id == id)
                .expect("job")
                .clone()
        };
        assert_eq!(ws.state().focus_job, FOCUS_JOB);
        assert_eq!(job(&ws, FOCUS_JOB).elapsed, 1260);
        ws.advance(1);
        assert!((job(&ws, FOCUS_JOB).pct - 43.0 - FOCUS_RATE).abs() < 1e-4);
        assert_eq!(job(&ws, FOCUS_JOB).elapsed, 1261);
        ws.set_speed(4);
        assert_eq!(ws.state().speed, 4);
        let pct = job(&ws, FOCUS_JOB).pct;
        ws.advance(1);
        assert!((job(&ws, FOCUS_JOB).pct - pct - 4.0 * FOCUS_RATE).abs() < 1e-4);
        ws.set_speed(3);
        assert_eq!(ws.state().speed, 4, "only 1× or 4×");
        ws.set_speed(1);
        ws.focus_job("MX-2038");
        assert_eq!(ws.state().focus_job, "MX-2038");
        let pct = job(&ws, FOCUS_JOB).pct;
        ws.advance(1);
        assert!(
            (job(&ws, FOCUS_JOB).pct - pct - RATE).abs() < 1e-4,
            "not followed"
        );
        assert_eq!(
            job(&ws, "MX-2038").elapsed,
            1980,
            "interrupted: no time passes"
        );
        ws.focus_job("MX-9999");
        assert_eq!(ws.state().focus_job, "MX-2038");
        // The tick that finishes a job counts too.
        ws.focus_job(FOCUS_JOB);
        let start = job(&ws, FOCUS_JOB);
        let ticks = ((100.0 - start.pct) / FOCUS_RATE).ceil() as u64;
        ws.advance(ticks);
        let done = job(&ws, FOCUS_JOB);
        assert_eq!(done.pct, 100.0);
        assert_eq!(done.elapsed, start.elapsed + ticks);
    }

    /// Choose the safest never overwrites: a conflict offering only Overwrite stays for
    /// the user, and the gate still counts it.
    #[test]
    fn safest_leaves_overwrite_only_conflicts() {
        use crate::application::services::workspace::pending_conflicts;
        let mut ws = SimulatedWorkspace::new(1);
        ws.toggle_item("terminal");
        ws.set_method("terminal", Some(Method::Export));
        ws.state.conflicts[2].options = vec![ConflictResolution::Overwrite];
        ws.resolve_safest(Some("d3"));
        assert_eq!(ws.state().conflicts[2].choice, None);
        assert_eq!(pending_conflicts(ws.state(), Some("d3")), 1);
        ws.set_conflict("c3", ConflictResolution::Overwrite, Some("d3"));
        assert_eq!(pending_conflicts(ws.state(), Some("d3")), 0);
    }

    #[test]
    fn conflicts_follow_the_items() {
        use crate::application::services::workspace::active_conflicts;
        let mut ws = SimulatedWorkspace::new(1);
        let ids = |ws: &SimulatedWorkspace| -> Vec<String> {
            active_conflicts(ws.state())
                .into_iter()
                .map(|c| c.id.clone())
                .collect()
        };
        assert!(ids(&ws).is_empty(), "nothing selected");
        let items = ["docs", "git", "chrome", "rust"].map(String::from);
        ws.set_selected(&items, true);
        ws.set_method("chrome", Some(Method::Skip));
        assert_eq!(ids(&ws), ["c1", "c5"], "in order; none for a skipped item");
        ws.set_method("chrome", None);
        assert_eq!(
            ids(&ws),
            ["c1", "c5", "c7"],
            "an unset method still migrates"
        );
    }

    #[test]
    fn dependencies_follow_the_items() {
        use crate::application::services::workspace::{needed_dependencies, pending_dependencies};
        let mut ws = SimulatedWorkspace::new(1);
        let needed = |ws: &SimulatedWorkspace| -> Vec<(String, Vec<String>)> {
            needed_dependencies(ws.state())
                .into_iter()
                .map(|(d, names)| {
                    let names = names.into_iter().map(String::from).collect();
                    (d.id.clone(), names)
                })
                .collect()
        };
        assert!(needed(&ws).is_empty(), "nothing selected");
        let ids = ["python", "rust", "ssh", "pg", "docker"].map(String::from);
        ws.set_selected(&ids, true);
        ws.set_method("ssh", Some(Method::Skip));
        // In order, each naming its items in its own order (Docker before Python, unlike
        // the catalog); OpenSSH only for a skipped item.
        assert_eq!(
            needed(&ws),
            [
                ("wsl2".into(), vec!["Docker Desktop".into()]),
                ("virt".into(), vec!["Docker Desktop".into()]),
                ("vsbuild".into(), vec!["Rust toolchain (rustup)".into()]),
                (
                    "vcredist".into(),
                    vec![
                        "Rust toolchain (rustup)".into(),
                        "Python 3.12 + virtualenvs".into()
                    ]
                ),
                (
                    "winget".into(),
                    vec![
                        "Rust toolchain (rustup)".into(),
                        "Docker Desktop".into(),
                        "Python 3.12 + virtualenvs".into()
                    ]
                ),
                ("pgext".into(), vec!["PostgreSQL 16".into()]),
            ]
        );
        assert_eq!(
            pending_dependencies(ws.state()),
            4,
            "virt and winget are present"
        );
        let decision = |ws: &SimulatedWorkspace, id: &str| {
            ws.state()
                .dependencies
                .iter()
                .find(|d| d.id == id)
                .and_then(|d| d.decision)
        };
        ws.set_dependency("winget", Decision::Install);
        assert_eq!(decision(&ws, "winget"), None, "present takes none");
        ws.set_dependency("vsbuild", Decision::Skip);
        assert_eq!(decision(&ws, "vsbuild"), Some(Decision::Skip));
        ws.approve_dependencies(&["vcredist".into(), "winget".into(), "nope".into()]);
        assert_eq!(decision(&ws, "vcredist"), Some(Decision::Install));
        assert_eq!(decision(&ws, "winget"), None);
        assert_eq!(decision(&ws, "pgext"), None, "not asked");
        assert_eq!(pending_dependencies(ws.state()), 2, "WSL 2 and PostGIS");
        ws.reset_dependencies();
        assert!(ws.state().dependencies.iter().all(|d| d.decision.is_none()));
    }

    #[test]
    fn selection_skips_locked_items_and_secrets() {
        let mut ws = SimulatedWorkspace::new(1);
        let selected = |ws: &SimulatedWorkspace| -> Vec<String> {
            let state = ws.state();
            state
                .items
                .iter()
                .filter(|i| i.selected)
                .map(|i| i.id.clone())
                .collect()
        };
        assert!(selected(&ws).is_empty());
        ws.toggle_item("legacy");
        ws.toggle_item("git");
        assert_eq!(selected(&ws), ["git"]);
        ws.toggle_item("git");
        assert!(selected(&ws).is_empty());
        let ids = ["nvidia", "ssh", "pg"].map(String::from);
        ws.set_selected(&ids, true);
        assert_eq!(selected(&ws), ["pg", "ssh"]);
        ws.set_selected(&ids[1..2], false);
        assert_eq!(selected(&ws), ["pg"]);
        let notice = ws.select_recommended();
        assert_eq!(notice.text, RECOMMENDED_SELECTED);
        assert_eq!(notice.kind, EventKind::Info);
        let all = selected(&ws);
        assert_eq!(all.len(), 14);
        for id in ["legacy", "nvidia", "ssh"] {
            assert!(!all.iter().any(|s| s == id), "{id}");
        }
        assert_eq!(
            ws.state()
                .items
                .iter()
                .filter(|i| i.selected)
                .filter_map(|i| i.size_mb)
                .sum::<u64>(),
            412 + 310
                + 960
                + 1900
                + 2300
                + 1400
                + 18400
                + 5200
                + 4300
                + 1100
                + 2
                + 1
                + 38400
                + 112000
        );
        ws.clear_selection();
        assert!(selected(&ws).is_empty());
    }

    #[test]
    fn the_scan_finishes_goes_stale_and_revalidates() {
        use crate::application::services::workspace::CategoryState;
        let mut ws = SimulatedWorkspace::new(1);
        let scan = &ws.state().scan;
        assert_eq!((scan.status, scan.categories.len()), (RunStatus::Idle, 10));
        assert_eq!(scan.categories[6].count, Some(12480));
        assert_eq!(
            scan.categories[6].detail,
            r"File names and sizes under Documents and D:\Dev"
        );
        ws.start_scan("d1");
        ws.advance(4);
        let scan = &ws.state().scan;
        assert_eq!(
            (scan.status, scan.completed, scan.percent()),
            (RunStatus::Running, 4, 40)
        );
        assert_eq!(scan.states()[3], CategoryState::Found);
        assert_eq!(scan.states()[4], CategoryState::Scanning);
        assert_eq!(scan.states()[5], CategoryState::Waiting);
        ws.advance(5);
        assert_eq!(ws.state().scan.status, RunStatus::Running);
        ws.advance(1);
        let scan = &ws.state().scan;
        assert_eq!(
            (scan.status, scan.completed, scan.percent()),
            (RunStatus::Done, 10, 100)
        );
        ws.mark_source_changed();
        let states = ws.state().scan.states();
        assert_eq!(
            &states[..3],
            [
                CategoryState::Changed,
                CategoryState::Changed,
                CategoryState::Found
            ]
        );
        let notice = ws.revalidate_scan();
        assert_eq!(notice.text, "Re-validating snapshot SNAP-0412…");
        let scan = &ws.state().scan;
        assert_eq!(
            (scan.status, scan.completed, scan.stale),
            (RunStatus::Running, 6, false)
        );
        ws.advance(4);
        assert_eq!(ws.state().scan.status, RunStatus::Done);
        ws.mark_source_changed();
        // Scanning again keeps the change (`rescan` leaves `scanStale`).
        ws.start_scan("d1");
        assert!(ws.state().scan.stale);
        assert_eq!(ws.state().scan.completed, 0);
        ws.reset_scan();
        let scan = &ws.state().scan;
        assert_eq!(
            (scan.status, scan.completed, scan.stale),
            (RunStatus::Idle, 0, false)
        );
    }

    /// With rights already granted the run does not pause.
    #[test]
    fn elevated_diagnostics_run_straight_through() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.grant_elevation();
        ws.start_diagnostics("d2");
        assert!(
            ws.state().diagnostics.checks[0]
                .detail
                .starts_with("Windows 11 Home 22H2 (22621.3880)")
        );
        ws.advance(7);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Running);
        ws.advance(1);
        assert_eq!(ws.state().diagnostics.status, RunStatus::Done);
        assert_eq!(ws.state().diagnostics.summary().percent, 100);
    }

    #[test]
    fn the_same_seed_gives_the_same_data() {
        let mut a = SimulatedWorkspace::new(11);
        let mut b = SimulatedWorkspace::new(11);
        a.advance(30);
        b.advance(30);
        assert_eq!(a.state(), b.state());
    }

    fn status_of(ws: &SimulatedWorkspace, id: &str) -> JobStatus {
        ws.state()
            .jobs
            .iter()
            .find(|j| j.id == id)
            .expect("job")
            .status
    }

    fn queue(ws: &SimulatedWorkspace) -> Vec<&str> {
        ws.state()
            .jobs
            .iter()
            .filter(|j| j.status == JobStatus::Queued)
            .map(|j| j.id.as_str())
            .collect()
    }

    /// Start now runs a queued job while a slot is free, and only then.
    #[test]
    fn a_queued_job_starts_while_a_slot_is_free() {
        let mut ws = SimulatedWorkspace::new(1);
        assert!(ws.start_queued("MX-2041").is_none(), "running, not queued");
        assert!(ws.start_queued("MX-9999").is_none(), "unknown");
        let notice = ws.start_queued("MX-2042").expect("a slot is free");
        assert_eq!(notice.text, "MX-2042 started (simulated).");
        assert_eq!(status_of(&ws, "MX-2042"), JobStatus::Running);
        let started = &ws
            .state()
            .jobs
            .iter()
            .find(|j| j.id == "MX-2042")
            .expect("job")
            .started;
        assert!(started.starts_with("Today "), "{started}");
        assert_eq!(ws.state().running_jobs(), 2);
        assert!(ws.start_queued("MX-2043").is_none(), "2 of 2 are running");
        assert_eq!(status_of(&ws, "MX-2043"), JobStatus::Queued);
        ws.set_parallel(3);
        assert!(ws.start_queued("MX-2043").is_some(), "the limit was raised");
    }

    fn pct_of(ws: &SimulatedWorkspace, id: &str) -> f32 {
        ws.state()
            .jobs
            .iter()
            .find(|j| j.id == id)
            .expect("job")
            .pct
    }

    /// A job that Start now or Retry set running runs: it advances with the clock and
    /// ends as its items say, like any other running job.
    #[test]
    fn a_started_or_retried_job_runs_to_its_end() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.start_queued("MX-2042").expect("a slot is free");
        ws.retry_job("MX-2036").expect("failed");
        let (queued, retried) = (pct_of(&ws, "MX-2042"), pct_of(&ws, "MX-2036"));
        assert_eq!(queued, 0.0);
        ws.advance(5);
        assert!(pct_of(&ws, "MX-2042") > queued, "the started job advances");
        assert!(pct_of(&ws, "MX-2036") > retried, "the retried job advances");
        ws.advance(600);
        for id in ["MX-2042", "MX-2036"] {
            assert!(
                !matches!(status_of(&ws, id), JobStatus::Running | JobStatus::Queued),
                "{id} ended"
            );
            assert_eq!(pct_of(&ws, id), 100.0, "{id}");
        }
    }

    /// A paused job does not hold a slot.
    #[test]
    fn a_paused_job_frees_its_slot() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.set_parallel(1);
        assert!(ws.start_queued("MX-2042").is_none(), "MX-2041 runs");
        ws.set_paused("MX-2041", true).expect("paused");
        assert!(ws.start_queued("MX-2042").is_some());
    }

    /// Retry restarts a failed job at its checkpoint and refuses any other job.
    #[test]
    fn a_failed_job_retries_from_its_checkpoint() {
        let mut ws = SimulatedWorkspace::new(1);
        assert!(ws.retry_job("MX-2040").is_none(), "completed");
        let notice = ws.retry_job("MX-2036").expect("failed");
        assert_eq!(notice.text, "MX-2036 retry (simulated).");
        let job = ws
            .state()
            .jobs
            .iter()
            .find(|j| j.id == "MX-2036")
            .expect("job");
        assert_eq!(job.status, JobStatus::Running);
        assert_eq!(job.pct, job.checkpoint as f32);
        assert!(ws.retry_job("MX-2036").is_none(), "running now");
        // The new run forgets an earlier retry and verification of the job.
        let mut ws = SimulatedWorkspace::new(1);
        ws.state.retried.push(("MX-2036".into(), "node".into()));
        ws.state.retried.push(("MX-2040".into(), "node".into()));
        ws.state.verification.job = "MX-2036".into();
        ws.state.verification.status = RunStatus::Done;
        ws.retry_job("MX-2036").expect("failed");
        assert_eq!(
            ws.state().retried,
            [("MX-2040".to_owned(), "node".to_owned())]
        );
        assert_eq!(ws.state().verification, JobRun::default());
    }

    /// A queued job swaps with its neighbour in the queue, and stops at either end.
    #[test]
    fn the_queue_is_reordered_one_place_at_a_time() {
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(queue(&ws), ["MX-2042", "MX-2043"]);
        ws.move_queued("MX-2042", false);
        ws.move_queued("MX-2043", true);
        assert_eq!(queue(&ws), ["MX-2042", "MX-2043"], "the ends stay");
        ws.move_queued("MX-2042", true);
        assert_eq!(queue(&ws), ["MX-2043", "MX-2042"]);
        ws.move_queued("MX-2042", false);
        assert_eq!(queue(&ws), ["MX-2042", "MX-2043"]);
        ws.move_queued("MX-2041", true);
        assert_eq!(
            queue(&ws),
            ["MX-2042", "MX-2043"],
            "a running job is not queued"
        );
        let before: Vec<String> = ws.state().jobs.iter().map(|j| j.id.clone()).collect();
        ws.move_queued("MX-2042", true);
        let after: Vec<String> = ws.state().jobs.iter().map(|j| j.id.clone()).collect();
        let mut sorted = after.clone();
        sorted.sort();
        let mut was = before;
        was.sort();
        assert_eq!(sorted, was, "no job is lost or doubled");
    }

    /// Parallel jobs takes one to three.
    #[test]
    fn parallel_jobs_takes_one_to_three() {
        let mut ws = SimulatedWorkspace::new(1);
        assert_eq!(ws.state().parallel_jobs, 2);
        for jobs in [1, 3, 2] {
            ws.set_parallel(jobs);
            assert_eq!(ws.state().parallel_jobs, jobs);
        }
        for jobs in [0, 4, 255] {
            ws.set_parallel(jobs);
            assert_eq!(ws.state().parallel_jobs, 2, "{jobs} is refused");
        }
    }

    /// A queued job is cancelled from the queue; a finished one is not.
    #[test]
    fn a_queued_job_is_cancelled() {
        let mut ws = SimulatedWorkspace::new(1);
        let notice = ws.cancel_job("MX-2042").expect("queued");
        assert_eq!(notice.text, "MX-2042 cancelled (simulated).");
        assert_eq!(queue(&ws), ["MX-2043"]);
        assert!(ws.cancel_job("MX-2040").is_none(), "completed");
    }

    /// `plugAct` in the mockup: the history holds every version installed, newest
    /// first; an update goes on top and a rollback leaves the list alone.
    #[test]
    fn plugin_history_lists_every_version_newest_first() {
        let mut ws = SimulatedWorkspace::new(1);
        let docker = |ws: &SimulatedWorkspace| {
            let p = ws
                .state()
                .plugins
                .iter()
                .find(|p| !p.update.is_empty() && p.installed);
            p.map(|p| p.id.clone())
        };
        let id = docker(&ws).expect("fixture has a plugin with an update");
        let of = |ws: &SimulatedWorkspace| {
            let p = ws
                .state()
                .plugins
                .iter()
                .find(|p| p.id == id)
                .expect("plugin");
            (p.version.clone(), p.history.clone())
        };
        ws.apply_plugin_action(&id, &PluginAction::Update);
        assert_eq!(
            of(&ws),
            (
                "0.3.1-beta".into(),
                vec!["0.3.1-beta".into(), "0.3.0-beta".into(), "0.2.5".into()]
            )
        );
        ws.apply_plugin_action(&id, &PluginAction::RollBack("0.2.5".into()));
        assert_eq!(
            of(&ws),
            (
                "0.2.5".into(),
                vec!["0.3.1-beta".into(), "0.3.0-beta".into(), "0.2.5".into()]
            )
        );
    }
}
