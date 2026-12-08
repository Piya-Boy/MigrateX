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
    pub status: JobStatus,
    /// Progress, 0 to 100.
    pub pct: f32,
    /// The last checkpoint, in percent (a multiple of 5).
    pub checkpoint: u32,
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
    pub name: String,
    pub kind: DeviceKind,
    pub role: DeviceRole,
    /// An IP address, or the bus for a local drive (`USB 3.2`).
    pub address: String,
    /// How it is reached, as the Devices page names it (`LAN`, `Network Drive`).
    pub connection: String,
    pub online: bool,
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
    pub name: String,
    pub size_mb: u64,
    /// `29 Nov 2026 22:14`.
    pub created: String,
    pub validation: Validation,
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
    pub storage_capacity_mb: u64,
    pub backups_mb: u64,
    pub other_mb: u64,
    pub activity: Vec<ActivityEvent>,
    pub plugin_updates: Vec<PluginUpdate>,
    pub unread_notifications: usize,
    pub metrics: Metrics,
    pub agent: AgentSummary,
    /// The device the migration goes to (the wizard's destination), by name.
    pub destination: String,
    /// Seconds since the data was loaded (`tick`).
    pub tick: u64,
}

impl WorkspaceState {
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

    /// The agent's background tasks: the checkpoint writer and the hash indexer work
    /// only while a job runs.
    pub fn background_tasks(&self) -> &'static [&'static str] {
        if self.job_counts().running > 0 {
            &["Checkpoint writer", "hash indexer", "snapshot cache"]
        } else {
            &["Snapshot cache (idle)"]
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

/// The workspace as the UI sees it.
pub trait Workspace {
    fn state(&self) -> &WorkspaceState;

    /// Moves the data on by `seconds` (`tick`). Returns what the user should hear about.
    fn advance(&mut self, seconds: u64) -> Vec<Notice>;

    /// Pauses a running job or resumes a paused one; other jobs stay as they are.
    fn set_paused(&mut self, job_id: &str, paused: bool) -> Option<Notice>;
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
            status,
            pct: 0.0,
            checkpoint: 0,
        }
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
            destination: String::new(),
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
        // The checkpoint writer and the hash indexer work only while a job runs.
        assert_eq!(state.background_tasks().len(), 3);
        let idle = WorkspaceState {
            jobs: vec![job(JobStatus::Completed)],
            ..state
        };
        assert_eq!(idle.background_tasks(), ["Snapshot cache (idle)"]);
    }
}
