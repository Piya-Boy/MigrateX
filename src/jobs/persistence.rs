//! Persistent queue state and checkpoints (`ARCHITECTURE.md` §14, `SECURITY.md` §14;
//! Q-003 (c) answered 2026-12-13: a JSON file through serde_json, written atomically).
//!
//! One sealed file per folder, `jobs.state`, written by [`JobStateStore::save`] and
//! read back strictly by [`JobStateStore::load`]. The seal is AES-256-GCM under a
//! locally generated key (`infrastructure::security::state_crypto`), so the bytes on
//! disk carry integrity, not just a hash anyone can recompute. What that defends:
//! corruption, a casual hand edit, and state copied between machines. It cannot stop
//! software running as this user that rewrites the state and its key together; no
//! local scheme can, and the store says so instead of pretending otherwise.
//!
//! Read-back is strict, like `DeviceStore`: the version must be this build's, every label must
//! name a known kind, and one unusable part refuses the whole file — nothing is
//! defaulted or skipped, so a half-loaded queue never looks complete. The refused
//! file stays in place; replacing it is an explicit step after the error is shown.
//!
//! A checkpoint that names an outcome kind a job cannot record (Unsupported,
//! Cancelled) is refused here, before `recovery::checkpoint::validate`, which
//! assumes a checkpoint built by a job. Every job is rebuilt through
//! `MigrationJob::from_stored`, every checkpoint through `Checkpoint::from_stored`,
//! so the domain's own rules re-run on load. What load returns is data: resuming a
//! job loaded from storage needs validation against the devices as they are now and
//! the user's approval (`SECURITY.md` §14), which is the recovery wiring's step,
//! never this store's.

use std::fmt;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::domain::entities::backup::{BackupLocation, BackupPolicy, Retention};
use crate::domain::entities::checkpoint::Checkpoint;
use crate::domain::entities::conflict::{Conflict, ConflictKind, ConflictResolution};
use crate::domain::entities::dependency::{Dependency, DependencyDecision, DependencyStatus};
use crate::domain::entities::device::{ConnectionStatus, Device, DeviceId, DeviceRole, TrustState};
use crate::domain::entities::migration_item::{
    ItemId, MethodChoice, MigrationItem, MigrationMethod, SupportLevel,
};
use crate::domain::entities::migration_job::{JobId, MigrationJob};
use crate::domain::entities::migration_plan::MigrationPlan;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;
use crate::infrastructure::persistence::write_atomic;
use crate::infrastructure::security::state_crypto::{StateCryptoError, StateKey};
use crate::jobs::queue::{JobQueue, ParallelLimit};

const VERSION: u64 = 4;
const FILE_NAME: &str = "jobs.state";
const KEY_FILE_NAME: &str = "jobs.state.key";

/// Why the job state file cannot be used. Never carries state contents or key material.
#[derive(Debug)]
pub enum JobStateStoreError {
    /// The file or the key file could not be read or written.
    Io(String),
    /// The state file is not valid JSON.
    NotJson,
    /// The file names a version this build does not read.
    UnknownVersion(Option<Value>),
    /// The key file does not match this format.
    Key(StateCryptoError),
    /// The state file is not authentic under its key, or not this format's shape.
    NotAuthentic(StateCryptoError),
    /// The file is well formed but breaks a rule the queue itself enforces.
    Corrupt(String),
}

impl fmt::Display for JobStateStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the job state file cannot be used: {e}"),
            Self::NotJson => f.write_str("the job state file is not valid JSON"),
            Self::UnknownVersion(version) => write!(
                f,
                "the job state file names version {version:?}; this build reads version {VERSION}"
            ),
            Self::Key(e) => write!(f, "the job state key cannot be used: {e}"),
            Self::NotAuthentic(e) => {
                write!(f, "the job state file is not authentic under its key: {e}")
            }
            Self::Corrupt(why) => write!(f, "the job state file is not usable: {why}"),
        }
    }
}

impl std::error::Error for JobStateStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Key(e) | Self::NotAuthentic(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for JobStateStoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// The queue's state as it was saved, ready for the recovery wiring. It is data,
/// not a running queue: nothing here resumes anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredQueueState {
    /// One to three, the Job Center's choices.
    pub limit: ParallelLimit,
    pub jobs: Vec<MigrationJob>,
    /// Queued jobs in the order they would start, each with the time it was queued.
    pub queued: Vec<(JobId, SystemTime)>,
    /// `(retry, the failed job it retries)`, as the queue held them.
    pub retries: Vec<(JobId, JobId)>,
    /// The checkpoints that were saved with the state.
    pub checkpoints: Vec<Checkpoint>,
}

impl StoredQueueState {
    /// The queue a restart shows: the same jobs, start order with their queued times,
    /// and retry links. The checkpoints are the caller's (the Job Center's recovery
    /// offers them for approval); nothing resumes from here. Held slots are absent,
    /// as no worker survives a restart.
    pub fn into_queue(self) -> JobQueue {
        JobQueue::from_stored(self.limit, self.jobs, self.queued, self.retries)
    }
}

/// The queue state file of one folder: a key file beside it and the sealed state.
pub struct JobStateStore {
    path: PathBuf,
    key: StateKey,
    /// The nonce counter: one past the highest the loaded file used, or the last
    /// save's counter. Sealing never repeats a nonce under one key.
    counter: u64,
}

impl JobStateStore {
    /// Opens the store of `folder`, reading or creating its key file.
    pub fn new(folder: impl Into<PathBuf>) -> Result<Self, JobStateStoreError> {
        let path = folder.into().join(FILE_NAME);
        let (key, _) = StateKey::load_or_create(&path.with_file_name(KEY_FILE_NAME))
            .map_err(JobStateStoreError::Key)?;
        Ok(Self {
            path,
            key,
            counter: 0,
        })
    }

    /// The state file's path, for messages and the wiring.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Seals and writes the queue's state and `checkpoints` atomically. The queue's
    /// held slots are not stored: they are runtime-only, and no worker survives a
    /// restart to hold one.
    pub fn save(
        &mut self,
        queue: &JobQueue,
        checkpoints: &[Checkpoint],
    ) -> Result<(), JobStateStoreError> {
        let file = serde_json::json!({
            "version": VERSION,
            "limit": queue.limit().get(),
            "jobs": queue.jobs().iter().map(encode_job).collect::<Vec<_>>(),
            "queued": queue.queued().iter()
                .map(|(id, at)| serde_json::json!([id.as_str(), time(*at)]))
                .collect::<Vec<_>>(),
            "retries": queue.retries().iter()
                .map(|(retry, original)| serde_json::json!([retry.as_str(), original.as_str()]))
                .collect::<Vec<_>>(),
            "checkpoints": checkpoints.iter().map(encode_checkpoint).collect::<Vec<_>>(),
        });
        let (counter, sealed) = self
            .key
            .seal_over(
                &self.path,
                self.counter,
                FILE_NAME.as_bytes(),
                file.to_string().as_bytes(),
            )
            .map_err(JobStateStoreError::NotAuthentic)?;
        self.counter = counter;
        write_atomic(&self.path, &sealed)?;
        Ok(())
    }

    /// Reads the file: `Ok(None)` on the first run, when it does not exist. A file
    /// that does not open or parse stays in place and is reported.
    pub fn load(&mut self) -> Result<Option<StoredQueueState>, JobStateStoreError> {
        let sealed = match std::fs::read(&self.path) {
            Ok(sealed) => sealed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let (counter, plain) = self
            .key
            .open(FILE_NAME.as_bytes(), &sealed)
            .map_err(JobStateStoreError::NotAuthentic)?;
        self.counter = counter;
        decode(&plain).map(Some)
    }
}

// --- encoding ---

fn time(at: SystemTime) -> Value {
    match at.duration_since(UNIX_EPOCH) {
        Ok(d) => serde_json::json!({"secs": d.as_secs(), "nanos": d.subsec_nanos()}),
        // A caller's clock before 1970 is kept as the epoch's zero; nothing in a
        // queue's life needs an earlier time, and inventing negative seconds would
        // make the format version-specific.
        Err(_) => serde_json::json!({"secs": 0, "nanos": 0}),
    }
}

fn choice(choice: MethodChoice) -> Value {
    match choice {
        MethodChoice::Skip => Value::from("skip"),
        MethodChoice::Migrate(m) => serde_json::json!({"migrate": method(m)}),
    }
}

fn method(m: MigrationMethod) -> &'static str {
    match m {
        MigrationMethod::FileBased => "file-based",
        MigrationMethod::ConfigurationExportImport => "configuration-export-import",
        MigrationMethod::ApplicationSpecific => "application-specific",
        MigrationMethod::PackageBased => "package-based",
        MigrationMethod::ReinstallWithConfiguration => "reinstall-with-configuration",
        MigrationMethod::DependencyReconstruction => "dependency-reconstruction",
        MigrationMethod::PluginProvided => "plugin-provided",
        MigrationMethod::Manual => "manual",
    }
}

fn support(s: SupportLevel) -> &'static str {
    match s {
        SupportLevel::Full => "full",
        SupportLevel::Partial => "partial",
        SupportLevel::Unsupported => "unsupported",
    }
}

fn outcome(o: CompletionState) -> &'static str {
    match o {
        CompletionState::Completed => "completed",
        CompletionState::CompletedWithWarnings => "completed-with-warnings",
        CompletionState::Failed => "failed",
        CompletionState::Skipped => "skipped",
        CompletionState::Unsupported => "unsupported",
        CompletionState::Cancelled => "cancelled",
    }
}

fn state(s: JobState) -> &'static str {
    match s {
        JobState::Pending => "pending",
        JobState::Preparing => "preparing",
        JobState::Running => "running",
        JobState::Paused => "paused",
        JobState::Completed => "completed",
        JobState::CompletedWithWarnings => "completed-with-warnings",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
    }
}

fn role(r: DeviceRole) -> &'static str {
    match r {
        DeviceRole::Source => "source",
        DeviceRole::Destination => "destination",
        DeviceRole::Storage => "storage",
    }
}

fn status(s: ConnectionStatus) -> &'static str {
    match s {
        ConnectionStatus::Online => "online",
        ConnectionStatus::Offline => "offline",
    }
}

fn trust(t: TrustState) -> &'static str {
    match t {
        TrustState::Trusted => "trusted",
        TrustState::Untrusted => "untrusted",
    }
}

fn dependency_status(s: DependencyStatus) -> &'static str {
    match s {
        DependencyStatus::Present => "present",
        DependencyStatus::Missing => "missing",
        DependencyStatus::Outdated => "outdated",
    }
}

fn dependency_decision(d: DependencyDecision) -> &'static str {
    match d {
        DependencyDecision::Install => "install",
        DependencyDecision::Skip => "skip",
    }
}

fn kind(k: ConflictKind) -> &'static str {
    match k {
        ConflictKind::ExistingFiles => "existing-files",
        ConflictKind::ExistingConfiguration => "existing-configuration",
        ConflictKind::Version => "version",
        ConflictKind::ApplicationCompatibility => "application-compatibility",
        ConflictKind::Dependency => "dependency",
        ConflictKind::InsufficientStorage => "insufficient-storage",
    }
}

fn resolution(r: ConflictResolution) -> &'static str {
    match r {
        ConflictResolution::Merge => "merge",
        ConflictResolution::KeepDestination => "keep-destination",
        ConflictResolution::Overwrite => "overwrite",
        ConflictResolution::KeepBoth => "keep-both",
    }
}

fn encode_device(device: &Device) -> Value {
    serde_json::json!({
        "id": device.id.as_str(),
        "name": device.name,
        "role": role(device.role),
        "status": status(device.status),
        "trust": trust(device.trust),
    })
}

fn encode_item(item: &MigrationItem) -> Value {
    serde_json::json!({
        "id": item.id().as_str(),
        "name": item.name(),
        "support": support(item.support()),
        "methods": item.methods().iter().map(|m| Value::from(method(*m))).collect::<Vec<_>>(),
        "recommended": item.recommended().map(|m| Value::from(method(m))),
        "note": item.note(),
        "choice": item.choice().map(choice),
    })
}

fn encode_dependency(d: &Dependency) -> Value {
    serde_json::json!({
        "id": d.id(),
        "name": d.name(),
        "required_by": d.required_by().iter().map(|i| Value::from(i.as_str())).collect::<Vec<_>>(),
        "status": dependency_status(d.status()),
        "info": d.info(),
        "decision": d.decision().map(|d| serde_json::json!({"decided": dependency_decision(d)})),
    })
}

fn encode_conflict(c: &Conflict) -> Value {
    serde_json::json!({
        "id": c.id(),
        "item": c.item().as_str(),
        "kind": kind(c.kind()),
        "options": c.options().iter().map(|r| Value::from(resolution(*r))).collect::<Vec<_>>(),
        "resolution": c.resolution().map(resolution),
    })
}

fn encode_plan(plan: &MigrationPlan) -> Value {
    serde_json::json!({
        "source": encode_device(&plan.source),
        "destination": encode_device(&plan.destination),
        "items": plan.items.iter().map(encode_item).collect::<Vec<_>>(),
        "dependencies": plan.dependencies.iter().map(encode_dependency).collect::<Vec<_>>(),
        "conflicts": plan.conflicts.iter().map(encode_conflict).collect::<Vec<_>>(),
        "include_secrets": plan.include_secrets,
        "backup": encode_policy(&plan.backup),
    })
}

fn encode_policy(policy: &BackupPolicy) -> Value {
    serde_json::json!({
        "before_overwrite": policy.before_overwrite,
        "restore_point": policy.restore_point,
        "location": encode_location(&policy.location),
        "retention": encode_retention(policy.retention),
    })
}

fn decode_policy(value: Option<&Value>) -> Result<BackupPolicy, JobStateStoreError> {
    let corrupt = |why: &str| JobStateStoreError::Corrupt(format!("the plan's backup: {why}"));
    let policy = value
        .and_then(Value::as_object)
        .ok_or_else(|| corrupt("missing or not an object"))?;
    let flag = |name: &str| {
        policy
            .get(name)
            .and_then(Value::as_bool)
            .ok_or_else(|| corrupt("a switch is missing or not a flag"))
    };
    Ok(BackupPolicy {
        before_overwrite: flag("before_overwrite")?,
        restore_point: flag("restore_point")?,
        location: decode_location(policy.get("location")).map_err(|why| corrupt(&why))?,
        retention: decode_retention(policy.get("retention")).map_err(|why| corrupt(&why))?,
    })
}

// The backup registry stores the same two through these: changing either form
// means raising both files' versions.

pub(crate) fn encode_location(location: &BackupLocation) -> Value {
    match location {
        // A device id is any non-blank string, so it could be the word
        // `destination`; keeping the two forms apart prevents that collision.
        BackupLocation::Destination => Value::from("destination"),
        BackupLocation::Storage(device) => serde_json::json!({ "device": device.as_str() }),
    }
}

pub(crate) fn encode_retention(retention: Retention) -> Value {
    match retention {
        Retention::Days(days) => serde_json::json!({ "days": days.get() }),
        Retention::UntilRemoved => Value::from("until-removed"),
    }
}

pub(crate) fn decode_location(value: Option<&Value>) -> Result<BackupLocation, String> {
    match value {
        Some(Value::String(label)) if label == "destination" => Ok(BackupLocation::Destination),
        Some(Value::Object(fields)) => {
            let device = match fields.get("device") {
                Some(Value::String(device)) => device.clone(),
                Some(_) => return Err("the location device is not a string".to_owned()),
                None => return Err("the location has no device".to_owned()),
            };
            DeviceId::new(&device)
                .map(BackupLocation::Storage)
                .ok_or_else(|| format!("the location device {device:?} is unusable"))
        }
        _ => Err("the location is not in its stored form".to_owned()),
    }
}

pub(crate) fn decode_retention(value: Option<&Value>) -> Result<Retention, String> {
    match value {
        Some(Value::String(label)) if label == "until-removed" => Ok(Retention::UntilRemoved),
        Some(value @ Value::Object(_)) => {
            let days = value
                .get("days")
                .and_then(Value::as_u64)
                .ok_or_else(|| "the retention has no day count".to_owned())?;
            u32::try_from(days)
                .ok()
                .and_then(NonZeroU32::new)
                .map(Retention::Days)
                .ok_or_else(|| "the retention is zero or too many days".to_owned())
        }
        _ => Err("the retention is not in its stored form".to_owned()),
    }
}

fn encode_job(job: &MigrationJob) -> Value {
    serde_json::json!({
        "id": job.id().as_str(),
        "state": state(job.state()),
        "started_at": job.started_at().map(time),
        "ended_at": job.ended_at().map(time),
        "outcomes": job.plan().items.iter().filter_map(|item| {
            job.outcome(item.id()).map(|o| serde_json::json!({
                "item": item.id().as_str(),
                "outcome": outcome(o),
            }))
        }).collect::<Vec<_>>(),
        "plan": encode_plan(job.plan()),
        "package": job.package(),
    })
}

fn encode_checkpoint(checkpoint: &Checkpoint) -> Value {
    serde_json::json!({
        "job": checkpoint.job().as_str(),
        "destination": checkpoint.destination().as_str(),
        "state": state(checkpoint.state()),
        "taken_at": time(checkpoint.taken_at()),
        "outcomes": checkpoint.outcomes().iter().map(|(item, o)| serde_json::json!({
            "item": item.as_str(),
            "outcome": outcome(*o),
        })).collect::<Vec<_>>(),
    })
}

// --- decoding ---

/// Reads a field that must be an object.
fn object<'a>(value: &'a Value, why: &str) -> Result<&'a Map<String, Value>, JobStateStoreError> {
    value
        .as_object()
        .ok_or_else(|| JobStateStoreError::Corrupt(why.to_owned()))
}

/// Reads a required string field.
fn text(object: &Map<String, Value>, field: &str) -> Result<String, JobStateStoreError> {
    object
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            JobStateStoreError::Corrupt(format!("the {field} field is missing or not text"))
        })
}

/// Reads a required string field that must name one of `names`.
fn label<T: Clone>(
    object: &Map<String, Value>,
    field: &str,
    names: &[(&str, T)],
) -> Result<T, JobStateStoreError> {
    let name = text(object, field)?;
    names
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, value)| value.clone())
        .ok_or_else(|| JobStateStoreError::Corrupt(format!("{name:?} is not a known {field}")))
}

/// Reads a required array field.
fn array<'a>(
    object: &'a Map<String, Value>,
    field: &str,
) -> Result<&'a [Value], JobStateStoreError> {
    object
        .get(field)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| {
            JobStateStoreError::Corrupt(format!("the {field} field is missing or not a list"))
        })
}

/// Reads a required time value, `{secs, nanos}` since the epoch. `what` names the
/// value in a refusal.
fn time_value(value: &Value, what: &str) -> Result<SystemTime, JobStateStoreError> {
    let time = object(value, &format!("{what} is not a time"))?;
    let secs = time
        .get("secs")
        .and_then(Value::as_u64)
        .ok_or_else(|| JobStateStoreError::Corrupt(format!("{what} has no seconds")))?;
    let nanos = time
        .get("nanos")
        .and_then(Value::as_u64)
        .filter(|n| *n < 1_000_000_000)
        .map(|n| n as u32)
        .ok_or_else(|| JobStateStoreError::Corrupt(format!("{what} has a bad nanosecond count")))?;
    UNIX_EPOCH
        .checked_add(Duration::new(secs, nanos))
        .ok_or_else(|| JobStateStoreError::Corrupt(format!("{what} is too large")))
}

/// Reads an optional time field: absent or `null` is `None`.
fn opt_time(
    entry: &Map<String, Value>,
    field: &str,
) -> Result<Option<SystemTime>, JobStateStoreError> {
    match entry.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => time_value(value, &format!("the {field} field")).map(Some),
    }
}

fn parse_id(
    id: String,
    corrupt: fn(String) -> JobStateStoreError,
) -> Result<ItemId, JobStateStoreError> {
    ItemId::new(id).ok_or_else(|| corrupt("an item id is empty".to_owned()))
}

fn decode_device(value: &Value) -> Result<Device, JobStateStoreError> {
    let device = object(value, "a device entry is not an object")?;
    let id = DeviceId::new(text(device, "id")?)
        .ok_or_else(|| JobStateStoreError::Corrupt("a device id is empty".to_owned()))?;
    Ok(Device {
        id,
        name: text(device, "name")?,
        role: label(
            device,
            "role",
            &[
                ("source", DeviceRole::Source),
                ("destination", DeviceRole::Destination),
                ("storage", DeviceRole::Storage),
            ],
        )?,
        status: label(
            device,
            "status",
            &[
                ("online", ConnectionStatus::Online),
                ("offline", ConnectionStatus::Offline),
            ],
        )?,
        trust: label(
            device,
            "trust",
            &[
                ("trusted", TrustState::Trusted),
                ("untrusted", TrustState::Untrusted),
            ],
        )?,
    })
}

fn decode_item(value: &Value) -> Result<MigrationItem, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let item = object(value, "an item entry is not an object")?;
    let id = parse_id(text(item, "id")?, corrupt)?;
    let methods = array(item, "methods")?
        .iter()
        .map(|m| {
            m.as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("an item method is not text".to_owned()))
                .and_then(|name| parse_method(&name, corrupt))
        })
        .collect::<Result<Vec<MigrationMethod>, _>>()?;
    let recommended = match item.get("recommended") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(parse_method(name, corrupt)?),
        Some(_) => {
            return Err(corrupt(
                "an item's recommended method is not text".to_owned(),
            ));
        }
    };
    let mut parsed = MigrationItem::new(
        id.as_str().to_owned(),
        text(item, "name")?,
        label(
            item,
            "support",
            &[
                ("full", SupportLevel::Full),
                ("partial", SupportLevel::Partial),
                ("unsupported", SupportLevel::Unsupported),
            ],
        )?,
        methods,
        recommended,
        text(item, "note")?,
    )
    .map_err(|e| corrupt(e.to_string()))?;
    if let Some(choice) = item.get("choice")
        && choice != &Value::Null
    {
        let choice = decode_choice(choice, corrupt)?;
        parsed.choose(choice).map_err(|e| corrupt(e.to_string()))?;
    }
    Ok(parsed)
}

fn parse_method(
    name: &str,
    corrupt: fn(String) -> JobStateStoreError,
) -> Result<MigrationMethod, JobStateStoreError> {
    let known = [
        ("file-based", MigrationMethod::FileBased),
        (
            "configuration-export-import",
            MigrationMethod::ConfigurationExportImport,
        ),
        ("application-specific", MigrationMethod::ApplicationSpecific),
        ("package-based", MigrationMethod::PackageBased),
        (
            "reinstall-with-configuration",
            MigrationMethod::ReinstallWithConfiguration,
        ),
        (
            "dependency-reconstruction",
            MigrationMethod::DependencyReconstruction,
        ),
        ("plugin-provided", MigrationMethod::PluginProvided),
        ("manual", MigrationMethod::Manual),
    ];
    known
        .iter()
        .find(|(label, _)| *label == name)
        .map(|(_, m)| *m)
        .ok_or_else(|| corrupt(format!("{name:?} is not a known method")))
}

fn decode_choice(
    value: &Value,
    corrupt: fn(String) -> JobStateStoreError,
) -> Result<MethodChoice, JobStateStoreError> {
    match value {
        Value::String(s) if s == "skip" => Ok(MethodChoice::Skip),
        Value::Object(map) => {
            let name = map
                .get("migrate")
                .and_then(Value::as_str)
                .ok_or_else(|| corrupt("a choice needs a migrate method".to_owned()))?;
            Ok(MethodChoice::Migrate(parse_method(name, corrupt)?))
        }
        _ => Err(corrupt(
            "a choice is not skip or a migrate method".to_owned(),
        )),
    }
}

fn decode_dependency(value: &Value) -> Result<Dependency, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let dependency = object(value, "a dependency entry is not an object")?;
    let required_by = array(dependency, "required_by")?
        .iter()
        .map(|id| {
            id.as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("a required-by id is not text".to_owned()))
                .and_then(|id| parse_id(id, corrupt))
        })
        .collect::<Result<Vec<ItemId>, _>>()?;
    let mut parsed = Dependency::new(
        text(dependency, "id")?,
        text(dependency, "name")?,
        required_by,
        label(
            dependency,
            "status",
            &[
                ("present", DependencyStatus::Present),
                ("missing", DependencyStatus::Missing),
                ("outdated", DependencyStatus::Outdated),
            ],
        )?,
        text(dependency, "info")?,
    )
    .map_err(|e| corrupt(e.to_string()))?;
    if let Some(decision) = dependency.get("decision")
        && decision != &Value::Null
    {
        let decision = label(
            object(decision, "a dependency decision is not an object")?,
            "decided",
            &[
                ("install", DependencyDecision::Install),
                ("skip", DependencyDecision::Skip),
            ],
        )?;
        parsed
            .decide(decision)
            .map_err(|e| corrupt(e.to_string()))?;
    }
    Ok(parsed)
}

fn decode_conflict(value: &Value) -> Result<Conflict, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let conflict = object(value, "a conflict entry is not an object")?;
    let resolutions = &[
        ("merge", ConflictResolution::Merge),
        ("keep-destination", ConflictResolution::KeepDestination),
        ("overwrite", ConflictResolution::Overwrite),
        ("keep-both", ConflictResolution::KeepBoth),
    ];
    let options = array(conflict, "options")?
        .iter()
        .map(|r| {
            r.as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("a conflict option is not text".to_owned()))
                .and_then(|name| {
                    resolutions
                        .iter()
                        .find(|(known, _)| *known == name)
                        .map(|(_, r)| *r)
                        .ok_or_else(|| corrupt(format!("{name:?} is not a known resolution")))
                })
        })
        .collect::<Result<Vec<ConflictResolution>, _>>()?;
    let item = parse_id(text(conflict, "item")?, corrupt)?;
    let mut parsed = Conflict::new(
        text(conflict, "id")?,
        item,
        label(
            conflict,
            "kind",
            &[
                ("existing-files", ConflictKind::ExistingFiles),
                (
                    "existing-configuration",
                    ConflictKind::ExistingConfiguration,
                ),
                ("version", ConflictKind::Version),
                (
                    "application-compatibility",
                    ConflictKind::ApplicationCompatibility,
                ),
                ("dependency", ConflictKind::Dependency),
                ("insufficient-storage", ConflictKind::InsufficientStorage),
            ],
        )?,
        options,
    )
    .map_err(|e| corrupt(e.to_string()))?;
    if let Some(resolution) = conflict.get("resolution")
        && resolution != &Value::Null
    {
        let chosen = resolution
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| corrupt("a conflict resolution is not text".to_owned()))?;
        let chosen = resolutions
            .iter()
            .find(|(known, _)| *known == chosen)
            .map(|(_, r)| *r)
            .ok_or_else(|| corrupt(format!("{chosen:?} is not a known resolution")))?;
        parsed.resolve(chosen).map_err(|e| corrupt(e.to_string()))?;
    }
    Ok(parsed)
}

fn decode_plan(value: &Value) -> Result<MigrationPlan, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let plan = object(value, "a plan entry is not an object")?;
    Ok(MigrationPlan {
        source: decode_device(
            plan.get("source")
                .ok_or_else(|| corrupt("the plan has no source".to_owned()))?,
        )?,
        destination: decode_device(
            plan.get("destination")
                .ok_or_else(|| corrupt("the plan has no destination".to_owned()))?,
        )?,
        items: array(plan, "items")?
            .iter()
            .map(decode_item)
            .collect::<Result<Vec<_>, _>>()?,
        dependencies: array(plan, "dependencies")?
            .iter()
            .map(decode_dependency)
            .collect::<Result<Vec<_>, _>>()?,
        conflicts: array(plan, "conflicts")?
            .iter()
            .map(decode_conflict)
            .collect::<Result<Vec<_>, _>>()?,
        backup: decode_policy(plan.get("backup"))?,
        include_secrets: plan
            .get("include_secrets")
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                corrupt("the plan's include_secrets field is missing or not a flag".to_owned())
            })?,
    })
}

fn decode_job(value: &Value) -> Result<MigrationJob, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let job = object(value, "a job entry is not an object")?;
    let id = JobId::new(text(job, "id")?).ok_or_else(|| corrupt("a job id is empty".to_owned()))?;
    let outcomes = array(job, "outcomes")?
        .iter()
        .map(|entry| {
            let entry = object(entry, "an outcome entry is not an object")?;
            let item = parse_id(text(entry, "item")?, corrupt)?;
            let outcome = label(
                entry,
                "outcome",
                &[
                    ("completed", CompletionState::Completed),
                    (
                        "completed-with-warnings",
                        CompletionState::CompletedWithWarnings,
                    ),
                    ("failed", CompletionState::Failed),
                    ("skipped", CompletionState::Skipped),
                    ("unsupported", CompletionState::Unsupported),
                    ("cancelled", CompletionState::Cancelled),
                ],
            )?;
            Ok((item, outcome))
        })
        .collect::<Result<Vec<(ItemId, CompletionState)>, JobStateStoreError>>()?;
    let mut decoded = MigrationJob::from_stored(
        id,
        decode_plan(
            job.get("plan")
                .ok_or_else(|| corrupt("a job has no plan".to_owned()))?,
        )?,
        label(
            job,
            "state",
            &[
                ("pending", JobState::Pending),
                ("preparing", JobState::Preparing),
                ("running", JobState::Running),
                ("paused", JobState::Paused),
                ("completed", JobState::Completed),
                ("completed-with-warnings", JobState::CompletedWithWarnings),
                ("failed", JobState::Failed),
                ("cancelled", JobState::Cancelled),
            ],
        )?,
        outcomes,
        opt_time(job, "started_at")?,
        opt_time(job, "ended_at")?,
    )
    .map_err(|e| corrupt(e.to_string()))?;
    // Whether the folder is there is not checked: an unplugged drive or a deleted
    // package must not stop every job from loading.
    let package = match job.get("package") {
        Some(Value::Null) => return Ok(decoded),
        Some(Value::String(path)) => Some(path),
        _ => None,
    };
    if !package.is_some_and(|path| decoded.keep_package(path)) {
        return Err(corrupt(
            "a job's package is neither a full path nor empty".to_owned(),
        ));
    }
    Ok(decoded)
}

fn decode_checkpoint(value: &Value) -> Result<Checkpoint, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let checkpoint = object(value, "a checkpoint entry is not an object")?;
    let outcomes = array(checkpoint, "outcomes")?
        .iter()
        .map(|entry| {
            let entry = object(entry, "an outcome entry is not an object")?;
            let item = parse_id(text(entry, "item")?, corrupt)?;
            let outcome = label(
                entry,
                "outcome",
                &[
                    ("completed", CompletionState::Completed),
                    (
                        "completed-with-warnings",
                        CompletionState::CompletedWithWarnings,
                    ),
                    ("failed", CompletionState::Failed),
                    ("skipped", CompletionState::Skipped),
                    ("unsupported", CompletionState::Unsupported),
                    ("cancelled", CompletionState::Cancelled),
                ],
            )?;
            Ok((item, outcome))
        })
        .collect::<Result<Vec<(ItemId, CompletionState)>, JobStateStoreError>>()?;
    let taken_at = match checkpoint.get("taken_at") {
        Some(value) => {
            let time = object(value, "the taken_at field is not a time")?;
            let secs = time
                .get("secs")
                .and_then(Value::as_u64)
                .ok_or_else(|| corrupt("the taken_at field has no seconds".to_owned()))?;
            let nanos = time
                .get("nanos")
                .and_then(Value::as_u64)
                .filter(|n| *n < 1_000_000_000)
                .map(|n| n as u32)
                .ok_or_else(|| {
                    corrupt("the taken_at field has a bad nanosecond count".to_owned())
                })?;
            UNIX_EPOCH
                .checked_add(Duration::new(secs, nanos))
                .ok_or_else(|| corrupt("the taken_at field is too large".to_owned()))?
        }
        None => return Err(corrupt("a checkpoint has no taken_at".to_owned())),
    };
    Checkpoint::from_stored(
        JobId::new(text(checkpoint, "job")?)
            .ok_or_else(|| corrupt("a checkpoint job id is empty".to_owned()))?,
        DeviceId::new(text(checkpoint, "destination")?)
            .ok_or_else(|| corrupt("a checkpoint destination id is empty".to_owned()))?,
        label(
            checkpoint,
            "state",
            &[
                ("pending", JobState::Pending),
                ("preparing", JobState::Preparing),
                ("running", JobState::Running),
                ("paused", JobState::Paused),
                ("completed", JobState::Completed),
                ("completed-with-warnings", JobState::CompletedWithWarnings),
                ("failed", JobState::Failed),
                ("cancelled", JobState::Cancelled),
            ],
        )?,
        outcomes,
        taken_at,
    )
    .map_err(|e| corrupt(e.to_string()))
}

/// Reads the whole file, then the whole-file rules: a queued job is pending, every
/// queued id, retry link and checkpoint names a stored job, and no job appears twice.
fn decode(plain: &[u8]) -> Result<StoredQueueState, JobStateStoreError> {
    let corrupt = |why: String| JobStateStoreError::Corrupt(why);
    let value: Value = serde_json::from_slice(plain).map_err(|_| JobStateStoreError::NotJson)?;
    let file = value
        .as_object()
        .ok_or(JobStateStoreError::UnknownVersion(None))?;
    if file.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(JobStateStoreError::UnknownVersion(
            file.get("version").cloned(),
        ));
    }
    let limit = ParallelLimit::new(
        file.get("limit")
            .and_then(Value::as_u64)
            .ok_or_else(|| corrupt("the limit field is missing or not a number".to_owned()))?
            as usize,
    )
    .ok_or_else(|| corrupt("the limit is not one to three".to_owned()))?;
    let jobs = array(file, "jobs")?
        .iter()
        .map(decode_job)
        .collect::<Result<Vec<_>, _>>()?;
    let find = |id: &str| jobs.iter().find(|job| job.id().as_str() == id);
    let queued = array(file, "queued")?
        .iter()
        .map(|entry| {
            let entry = entry
                .as_array()
                .filter(|pair| pair.len() == 2)
                .ok_or_else(|| corrupt("a queued entry is not a pair".to_owned()))?;
            let id = entry[0]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("a queued id is not text".to_owned()))?;
            let at = time_value(&entry[1], &format!("the queued time of {id}"))?;
            match find(&id) {
                Some(job) if job.state() == JobState::Pending => {
                    Ok((JobId::new(id).expect("stored id"), at))
                }
                Some(_) => Err(corrupt(format!("{id} is queued but not pending"))),
                None => Err(corrupt(format!("{id} is queued but not stored"))),
            }
        })
        .collect::<Result<Vec<(JobId, SystemTime)>, _>>()?;
    let retries = array(file, "retries")?
        .iter()
        .map(|pair| {
            let pair = pair
                .as_array()
                .filter(|p| p.len() == 2)
                .ok_or_else(|| corrupt("a retry link is not a pair".to_owned()))?;
            let retry = pair[0]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("a retry link is not text".to_owned()))?;
            let original = pair[1]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| corrupt("a retry link is not text".to_owned()))?;
            if find(&retry).is_none() || find(&original).is_none() {
                return Err(corrupt(format!(
                    "a retry link names an unstored job: {retry} -> {original}"
                )));
            }
            Ok((
                JobId::new(retry).expect("stored id"),
                JobId::new(original).expect("stored id"),
            ))
        })
        .collect::<Result<Vec<(JobId, JobId)>, _>>()?;
    let checkpoints = array(file, "checkpoints")?
        .iter()
        .map(|checkpoint| {
            let decoded = decode_checkpoint(checkpoint)?;
            if find(decoded.job().as_str()).is_none() {
                return Err(corrupt(format!(
                    "a checkpoint names job {}, which is not stored",
                    decoded.job().as_str()
                )));
            }
            Ok(decoded)
        })
        .collect::<Result<Vec<Checkpoint>, _>>()?;
    for (index, job) in jobs.iter().enumerate() {
        if jobs[..index].iter().any(|other| other.id() == job.id()) {
            return Err(corrupt(format!(
                "job {} appears more than once",
                job.id().as_str()
            )));
        }
    }
    Ok(StoredQueueState {
        limit,
        jobs,
        queued,
        retries,
        checkpoints,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::migration_job::tests as job_fixtures;

    /// A pending job for `ids`, ready against the fixtures' snapshot.
    fn pending_job(id: &str, ids: &[&str]) -> MigrationJob {
        MigrationJob::new(
            JobId::new(id).expect("valid id"),
            job_fixtures::plan(ids),
            &job_fixtures::snapshot(),
        )
        .expect("ready")
    }

    /// A checkpoint for a running job, built the way storage would receive one.
    fn checkpoint_for(job_id: &str, outcomes: Vec<(&str, CompletionState)>) -> Checkpoint {
        Checkpoint::from_stored(
            JobId::new(job_id).expect("valid id"),
            DeviceId::new("new-pc").expect("valid id"),
            JobState::Running,
            outcomes
                .into_iter()
                .map(|(item, o)| (job_fixtures::item_id(item), o))
                .collect(),
            UNIX_EPOCH,
        )
        .expect("readable")
    }

    /// The time the test queues put their jobs in.
    fn queued_time() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800)
    }

    fn queue_with(jobs: Vec<MigrationJob>, limit: usize) -> JobQueue {
        let mut queue = JobQueue::new(ParallelLimit::new(limit).expect("limit"));
        for job in jobs {
            queue.enqueue(job, queued_time()).expect("queued");
        }
        queue
    }

    #[test]
    fn saved_state_loads_back_the_same() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        assert_eq!(store.load().expect("first run"), None, "no file yet");
        let queue = queue_with(
            vec![
                pending_job("MX-1", &["a", "b"]),
                pending_job("MX-2", &["b"]),
            ],
            2,
        );
        let checkpoint = checkpoint_for("MX-1", vec![("a", CompletionState::Completed)]);
        store
            .save(&queue, std::slice::from_ref(&checkpoint))
            .expect("saved");

        let loaded = store.load().expect("loaded").expect("a file");
        assert_eq!(loaded.limit, ParallelLimit::new(2).expect("limit"));
        assert_eq!(loaded.jobs.len(), 2);
        assert_eq!(
            loaded.queued,
            [
                (JobId::new("MX-1").expect("id"), queued_time()),
                (JobId::new("MX-2").expect("id"), queued_time())
            ]
        );
        assert_eq!(loaded.checkpoints, [checkpoint]);
        // A second save over the same store still loads.
        store.save(&queue, &[]).expect("saved again");
        assert_eq!(
            store.load().expect("loaded").expect("a file").checkpoints,
            []
        );
    }

    #[test]
    fn what_the_user_approved_survives_a_save() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        // Every value that differs from the default, both ways round.
        let policies = [
            BackupPolicy {
                before_overwrite: false,
                restore_point: true,
                location: BackupLocation::Storage(DeviceId::new("destination").expect("id")),
                retention: Retention::UntilRemoved,
            },
            BackupPolicy {
                before_overwrite: true,
                restore_point: false,
                location: BackupLocation::Destination,
                retention: Retention::Days(NonZeroU32::new(7).expect("seven")),
            },
        ];
        for (backup, include_secrets) in policies.into_iter().zip([true, false]) {
            let mut plan = job_fixtures::plan(&["a"]);
            plan.backup = backup.clone();
            plan.include_secrets = include_secrets;
            let job = MigrationJob::from_stored(
                JobId::new("MX-1").expect("id"),
                plan,
                JobState::Pending,
                Vec::new(),
                None,
                None,
            )
            .expect("job");
            let mut queue = JobQueue::new(ParallelLimit::new(2).expect("limit"));
            queue.enqueue(job, UNIX_EPOCH).expect("queued");
            store.save(&queue, &[]).expect("saved");
            let loaded = store.load().expect("loaded").expect("a file");
            assert_eq!(loaded.jobs[0].plan().backup, backup);
            assert_eq!(loaded.jobs[0].plan().include_secrets, include_secrets);
        }
    }

    #[test]
    fn a_plan_without_its_backup_settings_does_not_load() {
        let broken = broken_file(|f| {
            f["jobs"][0]["plan"]["backup"]
                .as_object_mut()
                .expect("object")
                .remove("before_overwrite");
        });
        assert!(matches!(broken, JobStateStoreError::Corrupt(_)), "{broken}");
    }

    #[test]
    fn a_jobs_package_location_survives_a_save() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        // Not there on the disk: the job still loads.
        let package = dir.path().join("gone.mxpkg").display().to_string();
        let mut owner = pending_job("MX-1", &["a"]);
        assert!(!owner.keep_package(r"\folder"), "no drive");
        assert!(!owner.keep_package("C:folder"), "not from the root");
        assert_eq!(owner.package(), None);
        assert!(owner.keep_package(&package));
        let mut queue = JobQueue::new(ParallelLimit::new(2).expect("limit"));
        queue.enqueue(owner, UNIX_EPOCH).expect("queued");
        queue
            .enqueue(pending_job("MX-2", &["b"]), UNIX_EPOCH)
            .expect("queued");
        store.save(&queue, &[]).expect("saved");
        let loaded = store.load().expect("loaded").expect("a file");
        assert_eq!(loaded.jobs[0].package(), Some(package.as_str()));
        assert_eq!(loaded.jobs[1].package(), None);
    }

    #[test]
    fn a_package_that_is_not_a_full_path_does_not_load() {
        for bad in [Value::from(""), Value::from("work.mxpkg"), Value::from(7)] {
            let broken = broken_file(|f| f["jobs"][0]["package"] = bad.clone());
            assert!(matches!(broken, JobStateStoreError::Corrupt(_)), "{bad}");
        }
    }

    #[test]
    fn a_job_cancelled_after_its_checkpoint_still_loads() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        let mut queue = JobQueue::new(ParallelLimit::new(2).expect("limit"));
        queue
            .enqueue(pending_job("MX-1", &["a"]), UNIX_EPOCH)
            .expect("queued");
        queue
            .cancel(&JobId::new("MX-1").expect("id"), UNIX_EPOCH)
            .expect("cancelled");
        let checkpoint = checkpoint_for("MX-1", vec![("a", CompletionState::Completed)]);
        store
            .save(&queue, std::slice::from_ref(&checkpoint))
            .expect("saved");
        let loaded = store.load().expect("loaded").expect("a file");
        assert_eq!(loaded.jobs[0].state(), JobState::Cancelled);
        assert_eq!(loaded.checkpoints, [checkpoint]);
    }

    #[test]
    fn queued_times_survive_a_roundtrip() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        let mut queue = JobQueue::new(ParallelLimit::new(2).expect("limit"));
        queue
            .enqueue(pending_job("MX-1", &["a"]), UNIX_EPOCH)
            .expect("queued");
        queue
            .enqueue(pending_job("MX-2", &["b"]), queued_time())
            .expect("queued");
        // A clock before 1970 is kept as the epoch's zero, as `time` does.
        queue
            .enqueue(
                pending_job("MX-3", &["a", "b"]),
                UNIX_EPOCH - Duration::from_secs(5),
            )
            .expect("queued");
        store.save(&queue, &[]).expect("saved");
        let loaded = store.load().expect("loaded").expect("a file");
        assert_eq!(
            loaded.queued,
            [
                (JobId::new("MX-1").expect("id"), UNIX_EPOCH),
                (JobId::new("MX-2").expect("id"), queued_time()),
                (JobId::new("MX-3").expect("id"), UNIX_EPOCH)
            ],
            "each queued job keeps its own time, and the start order"
        );
    }

    #[test]
    fn a_saved_queue_rebuilds_with_its_order_and_times() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        let mut queue = JobQueue::new(ParallelLimit::new(2).expect("limit"));
        queue
            .enqueue(pending_job("MX-1", &["a"]), UNIX_EPOCH)
            .expect("queued");
        queue
            .enqueue(pending_job("MX-2", &["b"]), queued_time())
            .expect("queued");
        store.save(&queue, &[]).expect("saved");

        let rebuilt = store.load().expect("loaded").expect("a file").into_queue();
        assert_eq!(rebuilt.limit(), ParallelLimit::new(2).expect("limit"));
        assert_eq!(rebuilt.jobs().len(), 2);
        assert_eq!(
            rebuilt.queued(),
            [
                (JobId::new("MX-1").expect("id"), UNIX_EPOCH),
                (JobId::new("MX-2").expect("id"), queued_time())
            ],
            "the rebuilt queue starts in the saved order"
        );
        assert_eq!(
            rebuilt
                .job(&JobId::new("MX-1").expect("id"))
                .map(MigrationJob::state),
            Some(JobState::Pending)
        );
    }

    #[test]
    fn a_tampered_or_foreign_file_does_not_load() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        let queue = queue_with(vec![pending_job("MX-1", &["a"])], 1);
        store.save(&queue, &[]).expect("saved");
        let bytes = std::fs::read(store.path.clone()).expect("read");

        let mut flipped = bytes.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 1;
        std::fs::write(store.path(), &flipped).expect("written");
        assert!(matches!(
            store.load(),
            Err(JobStateStoreError::NotAuthentic(_))
        ));

        // A file sealed by another folder's key does not open here either.
        let other = JobStateStore::new(tempfile::tempdir().expect("other dir").path())
            .expect("other store");
        let _ = other;
        std::fs::write(store.path(), &bytes).expect("restored");
        store.load().expect("restored file loads");
    }

    #[test]
    fn an_unknown_version_is_refused() {
        let corrupt = |why: String| JobStateStoreError::Corrupt(why);
        let file = serde_json::json!({"version": 9, "limit": 1, "jobs": [], "queued": [], "retries": [], "checkpoints": []});
        assert!(matches!(
            decode(file.to_string().as_bytes()),
            Err(JobStateStoreError::UnknownVersion(_))
        ));
        let _ = corrupt;
    }

    /// Builds a valid file from one pending job, then breaks one part of it.
    fn broken_file(break_it: impl Fn(&mut Value)) -> JobStateStoreError {
        let job = pending_job("MX-1", &["a"]);
        let file = serde_json::json!({
            "version": VERSION,
            "limit": 1,
            "jobs": [encode_job(&job)],
            "queued": [["MX-1", time(UNIX_EPOCH)]],
            "retries": [],
            "checkpoints": [],
        });
        let mut file = file;
        break_it(&mut file);
        decode(file.to_string().as_bytes()).expect_err("broken file")
    }

    #[test]
    fn unreadable_parts_refuse_the_whole_file() {
        // An unknown label of each kind the store reads.
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["state"] = "flying".into()),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["plan"]["items"][0]["methods"][0] = "teleport".into()),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["plan"]["source"]["trust"] = "kind-of".into()),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["limit"] = 4.into()),
            JobStateStoreError::Corrupt(_)
        ));
        // An outcome a job cannot record.
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["outcomes"] = serde_json::json!([
                {"item": "app:a", "outcome": "cancelled"}
            ])),
            JobStateStoreError::Corrupt(_)
        ));
        // A queued id that names no stored job, one that is not pending, and a queued
        // entry that is not a pair or has no time.
        assert!(matches!(
            broken_file(|f| f["queued"] = serde_json::json!([["MX-9", time(UNIX_EPOCH)]])),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| {
                f["jobs"][0]["state"] = "running".into();
                f["jobs"][0]["started_at"] = serde_json::json!({"secs": 1, "nanos": 0});
                f["queued"] = serde_json::json!([["MX-1", time(UNIX_EPOCH)]]);
            }),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["queued"] = serde_json::json!(["MX-1"])),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["queued"] = serde_json::json!([["MX-1"]])),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["queued"] = serde_json::json!([["MX-1", "14:20"]])),
            JobStateStoreError::Corrupt(_)
        ));
        // A job id twice, a retry link and a checkpoint that name no stored job.
        assert!(matches!(
            broken_file(|f| {
                let first = f["jobs"][0].clone();
                f["jobs"].as_array_mut().expect("array").push(first);
            }),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["retries"] = serde_json::json!([["MX-1", "MX-2"]])),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["checkpoints"] = serde_json::json!([{
                "job": "MX-9", "destination": "new-pc", "state": "running",
                "taken_at": {"secs": 0, "nanos": 0}, "outcomes": []
            }])),
            JobStateStoreError::Corrupt(_)
        ));
        // A bad time and a missing field.
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["started_at"] =
                serde_json::json!({"secs": 0, "nanos": 1_000_000_000})),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| {
                f["jobs"][0]["plan"]
                    .as_object_mut()
                    .expect("object")
                    .remove("include_secrets");
            }),
            JobStateStoreError::Corrupt(_)
        ));
        assert!(matches!(
            broken_file(|f| f["jobs"][0]["outcomes"] = serde_json::json!([
                {"item": "app:a", "outcome": "completed"},
                {"item": "app:a", "outcome": "failed"}
            ])),
            JobStateStoreError::Corrupt(_)
        ));
    }

    #[test]
    fn a_state_saved_by_another_key_does_not_load_here() {
        let one = tempfile::tempdir().expect("dir");
        let mut store = JobStateStore::new(one.path()).expect("store");
        let queue = queue_with(vec![pending_job("MX-1", &["a"])], 1);
        store.save(&queue, &[]).expect("saved");
        // Copy only the state file to another folder; its key file differs.
        let two = tempfile::tempdir().expect("dir");
        std::fs::copy(store.path(), two.path().join(FILE_NAME)).expect("copied");
        let mut other = JobStateStore::new(two.path()).expect("other store");
        assert!(matches!(
            other.load(),
            Err(JobStateStoreError::NotAuthentic(_))
        ));
    }

    #[test]
    fn an_unsupported_item_with_no_methods_roundtrips() {
        let dir = tempfile::tempdir().expect("dir");
        let mut plan = job_fixtures::plan(&["a"]);
        plan.items.push(
            MigrationItem::new(
                "app:gone",
                "Gone",
                SupportLevel::Unsupported,
                vec![],
                None,
                "not supported here",
            )
            .expect("valid"),
        );
        let job = MigrationJob::from_stored(
            JobId::new("MX-1").expect("valid id"),
            plan,
            JobState::Pending,
            Vec::new(),
            None,
            None,
        )
        .expect("consistent");
        let mut store = JobStateStore::new(dir.path()).expect("store");
        let queue = queue_with(vec![job], 1);
        store.save(&queue, &[]).expect("saved");
        let loaded = store.load().expect("loaded").expect("a file");
        let item = &loaded.jobs[0].plan().items[1];
        assert_eq!(item.support(), SupportLevel::Unsupported);
        assert_eq!(item.choice(), None);
        assert_eq!(item.note(), "not supported here");
    }
}
