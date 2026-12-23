//! Restore of a running job's items on the destination (`ARCHITECTURE.md` §5, steps 7
//! and 8; `SPEC.md` §4, Restore Engine).
//!
//! This slice restores user environment variables and Git's settings. Nothing is written unless the
//! package was validated for the job's destination, the user approved restoring this
//! package there, and the job is running (`CLAUDE.md`: validate compatibility before
//! restore; restore requires explicit approval). A destination value is never replaced
//! silently: only the user's Overwrite resolution replaces it, and PATH is merged.
//!
//! Items whose method has no executor yet get no outcome here, so the job cannot
//! finish until one records it. Approved dependency installs are reported as not
//! installed, since no installer exists yet, and the items needing them finish with
//! warnings at best.

use crate::domain::entities::migration_report::{ReportAnnouncement, ReportRestore, RestoreResult};
use crate::migration::engine::git_originals::NotKept;
use std::collections::HashSet;
use std::fmt;
use std::path::Path;

use crate::domain::entities::configuration::{ConfigFile, Configuration};
use crate::domain::entities::conflict::{Conflict, ConflictKind, ConflictResolution};
use crate::domain::entities::device::DeviceId;
use crate::domain::entities::inventory::ComponentValue;
use crate::domain::entities::migration_item::{
    ItemId, MethodChoice, MigrationItem, MigrationMethod,
};
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::entities::migration_plan::MigrationPlan;
use crate::domain::entities::package::{Package, RestoreBlocker};
use crate::domain::errors::JobError;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;
use crate::domain::value_objects::shown_text::readable;
use crate::migration::dependencies::{RestoreStep, restore_order};
use crate::migration::engine::git_files::{self, Incoming, Original, Refused, Written};
use crate::migration::strategies::git;
use crate::platform::abstraction::{StoreError, VariableStore};

/// The user's explicit approval to restore one package to one destination, given by
/// the Restore action after they reviewed it. It approves nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreApproval {
    package: String,
    destination: DeviceId,
}

impl RestoreApproval {
    pub fn new(package: impl Into<String>, destination: DeviceId) -> Self {
        Self {
            package: package.into(),
            destination,
        }
    }
}

/// A variable's value as the package holds it, for the migration item `item`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariablePayload {
    pub item: ItemId,
    pub name: String,
    pub value: ComponentValue,
}

/// Git's files as the package holds them, and where they go. They are written for
/// the item `config:git` restored by copying files.
pub struct GitRestore<'a> {
    pub profile: &'a Path,
    pub files: &'a [ConfigFile],
    /// The destination's process environment, as `PlatformAdapter::user_profile`
    /// reads it.
    pub environment: &'a [(String, String)],
    /// Keeps a file's present state before it changes (`SPEC.md` §9).
    pub keep: &'a mut dyn FnMut(Original<'_>) -> Result<(), NotKept>,
}

/// Why a restore did not start. Nothing was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreError {
    JobNotRunning(JobState),
    Package(RestoreBlocker),
    /// The approval names another package or destination.
    NotApproved,
    /// Two payloads for one item.
    DuplicatePayload(ItemId),
    /// A payload for an item the package does not list.
    NotInPackage(ItemId),
    /// A payload names another variable than the item the user approved.
    NameMismatch(ItemId),
    /// A file of the package that must not be written, by its path.
    BadPath(String),
    /// Items of this job already have outcomes. Restore runs once per job; a retry is
    /// a separate job (item 12).
    AlreadyRestored,
    /// The item is not in the plan as a guided manual step.
    NotManual(ItemId),
    Job(JobError),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::JobNotRunning(state) => write!(f, "the job is {state:?}, not running"),
            Self::Package(blocker) => write!(f, "the package cannot be restored: {blocker:?}"),
            Self::NotApproved => {
                f.write_str("the user has not approved restoring this package to this destination")
            }
            Self::DuplicatePayload(item) => {
                write!(f, "the package holds item {} twice", item.as_str())
            }
            Self::NotInPackage(item) => {
                write!(f, "item {} is not listed in the package", item.as_str())
            }
            Self::NameMismatch(item) => write!(
                f,
                "the package's data for item {} names another variable",
                item.as_str()
            ),
            Self::BadPath(path) => write!(
                f,
                "the package holds a file that must not be written: {}",
                shown(path)
            ),
            Self::AlreadyRestored => f.write_str("this job's items already have outcomes"),
            Self::NotManual(item) => {
                write!(f, "item {} is not a guided manual step", item.as_str())
            }
            Self::Job(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for RestoreError {}

/// What happened to one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemResult {
    /// The user skipped the item in the plan.
    SkippedByUser,
    /// Written. `previous` is the destination's value before, `None` if it was not set;
    /// with `name` and `written` it is what [`roll_back`] needs (`SPEC.md` §11,
    /// `SECURITY.md` §14).
    Written {
        name: String,
        previous: Option<ComponentValue>,
        written: ComponentValue,
    },
    /// The destination already holds the value, or every PATH entry.
    AlreadyPresent,
    /// The destination holds another value and the user chose to keep it.
    KeptDestination,
    /// The destination holds another value and no resolution allows replacing it.
    DestinationDiffers,
    /// PATH is merged entry by entry, which needs text on both sides.
    NotText,
    ReadFailed(StoreError),
    WriteFailed(StoreError),
    /// Git on the destination reads its settings from somewhere else, because of
    /// these variables, so no file was written.
    Redirected(Vec<&'static str>),
    /// What happened to each of the item's files, by path only.
    Files(Written),
    /// No executor for this item's method yet. No outcome is recorded.
    Waiting(MigrationMethod),
    /// The job was resumed from its recorded progress (`SECURITY.md` §14): the item's
    /// outcome was recorded before the interruption, and nothing was written now. The
    /// outcome in the report is the one the job already holds.
    AlreadyRestored,
}

impl ItemResult {
    /// The outcome recorded in the job; `None` for an item still waiting. `risky` is
    /// true when a dependency the item needs is not installed.
    fn outcome(&self, risky: bool) -> Option<CompletionState> {
        match self {
            Self::SkippedByUser | Self::KeptDestination => Some(CompletionState::Skipped),
            Self::Written { .. } | Self::AlreadyPresent if risky => {
                Some(CompletionState::CompletedWithWarnings)
            }
            Self::Written { .. } | Self::AlreadyPresent => Some(CompletionState::Completed),
            Self::DestinationDiffers
            | Self::NotText
            | Self::ReadFailed(_)
            | Self::WriteFailed(_)
            | Self::Redirected(_) => Some(CompletionState::Failed),
            Self::Files(files) => Some(files_outcome(files, risky)),
            Self::Waiting(_) | Self::AlreadyRestored => None,
        }
    }
}

/// A path from the package, fit to show.
fn shown(path: &str) -> String {
    readable(path).unwrap_or_default()
}

/// A file that could not be written fails the item, as does nothing being there at
/// all. One Git would not read is left out knowingly, so the item has warnings.
fn files_outcome(files: &Written, risky: bool) -> CompletionState {
    let there = files.created.len() + files.replaced.len() + files.unchanged.len();
    if !files.failed.is_empty() || there == 0 {
        CompletionState::Failed
    } else if risky || !files.not_read.is_empty() {
        CompletionState::CompletedWithWarnings
    } else {
        CompletionState::Completed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemReport {
    pub item: ItemId,
    pub result: ItemResult,
    pub outcome: Option<CompletionState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    /// Skipped items first, then restored items in restore order.
    pub items: Vec<ItemReport>,
    /// Dependencies the user approved for install. None is installed: no installer
    /// exists yet.
    pub not_installed: Vec<String>,
    /// Whether running programs were told about the written variables.
    pub announcement: Announcement,
    /// Whether this restore continued an interrupted one, which may have written
    /// what is now reported as already there.
    pub resumed: bool,
}

impl RestoreReport {
    /// The results as the job's report shows them: what happened to each item, never a
    /// value (`SECURITY.md` §15).
    pub fn for_report(&self) -> ReportRestore {
        ReportRestore {
            items: self
                .items
                .iter()
                .map(|i| (i.item.clone(), i.result.step()))
                .collect(),
            not_installed: self.not_installed.clone(),
            announcement: match &self.announcement {
                Announcement::NotNeeded => ReportAnnouncement::NotNeeded,
                Announcement::Sent => ReportAnnouncement::Sent,
                Announcement::Failed(e) => ReportAnnouncement::Failed(e.0.clone()),
            },
        }
    }
}

impl ItemResult {
    /// This result without the values it carries.
    fn step(&self) -> RestoreResult {
        match self {
            Self::SkippedByUser => RestoreResult::SkippedByUser,
            Self::Written { .. } => RestoreResult::Written,
            Self::AlreadyPresent => RestoreResult::AlreadyPresent,
            Self::KeptDestination => RestoreResult::KeptDestination,
            Self::DestinationDiffers => RestoreResult::DestinationDiffers,
            Self::NotText => RestoreResult::NotText,
            Self::ReadFailed(e) => RestoreResult::ReadFailed(e.0.clone()),
            Self::WriteFailed(e) => RestoreResult::WriteFailed(e.0.clone()),
            Self::Redirected(names) => {
                RestoreResult::Redirected(names.iter().map(|n| (*n).to_owned()).collect())
            }
            Self::Files(files) => {
                let shown = |paths: &[String]| paths.iter().map(|p| shown(p)).collect();
                RestoreResult::Files {
                    written: shown(&[&files.created[..], &files.replaced].concat()),
                    unchanged: shown(&files.unchanged),
                    failed: shown(&files.failed),
                    not_read: shown(&files.not_read),
                }
            }
            Self::Waiting(method) => RestoreResult::Waiting(*method),
            Self::AlreadyRestored => RestoreResult::AlreadyRestored,
        }
    }
}

/// Telling running programs about changed variables, once per restore or rollback.
/// A failure changes no item's outcome: the values were written, but programs started
/// before signing out again may not see them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// Nothing was changed, so nothing was announced.
    NotNeeded,
    /// The announcement was sent. Windows does not say which programs acted on it.
    Sent,
    Failed(StoreError),
}

/// Announces once if anything changed.
pub(crate) fn announce(changed: bool, store: &mut dyn VariableStore) -> Announcement {
    if !changed {
        return Announcement::NotNeeded;
    }
    match store.announce_changes() {
        Ok(()) => Announcement::Sent,
        Err(e) => Announcement::Failed(e),
    }
}

/// Restore `job`'s items from `package` into `store`, recording each outcome in the
/// job. The job is not finished here. `variables` are the package's decoded payloads;
/// each must be for an item the package lists and, for an item in the plan, name the
/// variable the user approved. `git` holds Git's files, when the package has them.
/// Every check runs before anything is read or written.
pub fn restore(
    job: &mut MigrationJob,
    package: &Package,
    approval: &RestoreApproval,
    variables: &[VariablePayload],
    git: Option<GitRestore<'_>>,
    store: &mut dyn VariableStore,
) -> Result<RestoreReport, RestoreError> {
    if job.state() != JobState::Running {
        return Err(RestoreError::JobNotRunning(job.state()));
    }
    let plan = job.plan().clone();
    if let Some(blocker) = package.restore_blocker(&plan.destination.id) {
        return Err(RestoreError::Package(blocker));
    }
    if approval.package != package.id || approval.destination != plan.destination.id {
        return Err(RestoreError::NotApproved);
    }
    // Guided manual steps are recorded by the user, before or after restore.
    let manual =
        |i: &&MigrationItem| i.choice() == Some(MethodChoice::Migrate(MigrationMethod::Manual));
    if plan
        .items
        .iter()
        .filter(|i| !manual(i))
        .any(|i| job.outcome(i.id()).is_some())
    {
        return Err(RestoreError::AlreadyRestored);
    }
    run_restore(job, &plan, package, variables, git, store, &HashSet::new())
}

/// Resumes a job whose restore was interrupted: items whose outcome is already
/// recorded are reported as [`ItemResult::AlreadyRestored`] and nothing is written
/// for them; the rest is restored as a first run (`SECURITY.md` §14: skip items
/// already done). Only the recovery use case calls this, after
/// `recovery::checkpoint::validate` checked a stored checkpoint against `job` and
/// the destination as it is now, and only with the user's approval to resume this
/// job — the [`RestoreApproval`] names the package and destination to write to,
/// never the decision to resume. A checkpoint the job contradicts must never reach
/// here, or recorded work could be written twice.
pub fn resume_restore(
    job: &mut MigrationJob,
    package: &Package,
    approval: &RestoreApproval,
    variables: &[VariablePayload],
    git: Option<GitRestore<'_>>,
    store: &mut dyn VariableStore,
) -> Result<RestoreReport, RestoreError> {
    if job.state() != JobState::Running {
        return Err(RestoreError::JobNotRunning(job.state()));
    }
    let plan = job.plan().clone();
    if let Some(blocker) = package.restore_blocker(&plan.destination.id) {
        return Err(RestoreError::Package(blocker));
    }
    if approval.package != package.id || approval.destination != plan.destination.id {
        return Err(RestoreError::NotApproved);
    }
    // Guided manual steps are recorded by the user, before or after restore; their
    // outcome stands whether it was recorded before or after the interruption.
    let manual =
        |i: &&MigrationItem| i.choice() == Some(MethodChoice::Migrate(MigrationMethod::Manual));
    let already: HashSet<ItemId> = plan
        .items
        .iter()
        .filter(|i| !manual(i))
        .filter(|i| job.outcome(i.id()).is_some())
        .map(|i| i.id().clone())
        .collect();
    let report = run_restore(job, &plan, package, variables, git, store, &already)?;
    Ok(RestoreReport {
        resumed: true,
        ..report
    })
}

/// The restore both entry points share. `already` holds the items whose recorded
/// outcomes stand: they are reported and never written or recorded again.
fn run_restore(
    job: &mut MigrationJob,
    plan: &MigrationPlan,
    package: &Package,
    variables: &[VariablePayload],
    mut git: Option<GitRestore<'_>>,
    store: &mut dyn VariableStore,
    already: &HashSet<ItemId>,
) -> Result<RestoreReport, RestoreError> {
    let mut seen = HashSet::new();
    for payload in variables {
        if !seen.insert(&payload.item) {
            return Err(RestoreError::DuplicatePayload(payload.item.clone()));
        }
        if !package.manifest.items.contains(&payload.item) {
            return Err(RestoreError::NotInPackage(payload.item.clone()));
        }
        if plan
            .items
            .iter()
            .any(|i| *i.id() == payload.item && i.name() != payload.name)
        {
            return Err(RestoreError::NameMismatch(payload.item.clone()));
        }
    }

    if let Some(git) = &git {
        let item = Configuration::item_id();
        if !package.manifest.items.contains(&item) {
            return Err(RestoreError::NotInPackage(item));
        }
        git_files::check_paths(git.files.iter().map(|file| file.path.as_str())).map_err(
            |refused| match refused {
                Refused::Path(path) => RestoreError::BadPath(path),
                other => unreachable!("checking paths reads nothing: {other:?}"),
            },
        )?;
    }

    // Decided before anything is written: a variable restored before or after
    // Git's files must give the same answer.
    let redirected = git.as_ref().map(|git| {
        let written: Vec<(&str, &ComponentValue)> = variables
            .iter()
            // An item already recorded is not written again.
            .filter(|p| !already.contains(&p.item) && writes(plan, p, store))
            .map(|p| (p.name.as_str(), &p.value))
            .collect();
        git_redirected(git.profile, git.environment, store, &written)
    });

    let steps = restore_order(plan);
    let not_installed: Vec<String> = steps
        .iter()
        .filter_map(|step| match step {
            RestoreStep::InstallDependency(id) => Some(id.clone()),
            RestoreStep::RestoreItem { .. } => None,
        })
        .collect();
    let mut items = Vec::new();
    fn report(
        job: &mut MigrationJob,
        items: &mut Vec<ItemReport>,
        item: ItemId,
        result: ItemResult,
        risky: bool,
    ) -> Result<(), RestoreError> {
        let outcome = result.outcome(risky);
        if let Some(outcome) = outcome {
            job.record(&item, outcome).map_err(RestoreError::Job)?;
        }
        items.push(ItemReport {
            item,
            result,
            outcome,
        });
        Ok(())
    }

    for item in plan
        .items
        .iter()
        .filter(|i| i.choice() == Some(MethodChoice::Skip))
    {
        // A skip outcome recorded before the interruption stands; report it as it is.
        if already.contains(item.id()) {
            let outcome = job.outcome(item.id());
            items.push(ItemReport {
                item: item.id().clone(),
                result: ItemResult::AlreadyRestored,
                outcome,
            });
        } else {
            report(
                job,
                &mut items,
                item.id().clone(),
                ItemResult::SkippedByUser,
                false,
            )?;
        }
    }
    for step in steps {
        let RestoreStep::RestoreItem { id, at_risk } = step else {
            continue;
        };
        let Some(MethodChoice::Migrate(method)) = plan
            .items
            .iter()
            .find(|i| *i.id() == id)
            .and_then(|i| i.choice())
        else {
            continue;
        };
        // Already-recorded progress is never written or recorded again.
        if already.contains(&id) {
            let outcome = job.outcome(&id);
            items.push(ItemReport {
                item: id,
                result: ItemResult::AlreadyRestored,
                outcome,
            });
            continue;
        }
        let payload = variables.iter().find(|p| p.item == id);
        let result = match (method, payload) {
            (MigrationMethod::ConfigurationExportImport, Some(payload)) => {
                restore_variable(plan, payload, store)
            }
            (MigrationMethod::FileBased, None) if id == Configuration::item_id() => {
                match (git.as_mut(), &redirected) {
                    // Keeping the destination writes nothing, wherever Git looks.
                    (Some(git), _) if resolution(plan, &id) == KEEP => restore_git(plan, &id, git),
                    (Some(_), Some(Err(e))) => ItemResult::ReadFailed(e.clone()),
                    (Some(_), Some(Ok(names))) if !names.is_empty() => {
                        ItemResult::Redirected(names.clone())
                    }
                    (Some(git), _) => restore_git(plan, &id, git),
                    (None, _) => ItemResult::Waiting(method),
                }
            }
            _ => ItemResult::Waiting(method),
        };
        let risky = !at_risk.is_empty()
            || plan.dependencies.iter().any(|d| {
                d.required_by().contains(&id) && not_installed.iter().any(|n| n == d.id())
            });
        report(job, &mut items, id, result, risky)?;
    }
    let changed = items
        .iter()
        .any(|i| matches!(i.result, ItemResult::Written { .. }));
    Ok(RestoreReport {
        items,
        not_installed,
        announcement: announce(changed, store),
        resumed: false,
    })
}

/// What rolling one written variable back did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RollbackResult {
    /// The value from before the restore is back.
    Restored,
    /// The variable did not exist before the restore and is removed again.
    Removed,
    /// The destination already holds what it held before the restore.
    AlreadyAsBefore,
    /// The restore may have changed something for this item that nothing here can
    /// put back: files, or an item finished before the restore was resumed, whose
    /// earlier values this report does not hold.
    NotUndone,
    /// The value changed after the restore. It is left as it is: a later change is
    /// never overwritten (`SPEC.md` §12).
    ChangedSinceRestore,
    ReadFailed(StoreError),
    WriteFailed(StoreError),
}

/// What a rollback did, item by item, and whether running programs were told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollbackReport {
    /// Each written item, newest first.
    pub items: Vec<(ItemId, RollbackResult)>,
    pub announcement: Announcement,
}

impl RollbackReport {
    /// Whether every written item holds what it held before the restore. A value
    /// changed since, or a failed read or write, leaves the rollback partial.
    pub fn is_complete(&self) -> bool {
        self.items.iter().all(|(_, r)| {
            matches!(
                r,
                RollbackResult::Restored
                    | RollbackResult::Removed
                    | RollbackResult::AlreadyAsBefore
            )
        })
    }
}

/// Rolls back every variable `report` says was written, newest first. Each value is
/// read first and put back only while it still holds what the restore wrote. The job's
/// outcomes are not changed: the report of the rollback says what was undone.
pub fn roll_back(report: &RestoreReport, store: &mut dyn VariableStore) -> RollbackReport {
    let items: Vec<_> = report
        .items
        .iter()
        .rev()
        .filter_map(|item| match &item.result {
            ItemResult::Written {
                name,
                previous,
                written,
            } => Some((
                item.item.clone(),
                roll_back_variable(name, previous.as_ref(), written, store),
            )),
            ItemResult::Files(files)
                if !(files.created.is_empty()
                    && files.replaced.is_empty()
                    && files.unchanged.is_empty()) =>
            {
                Some((item.item.clone(), RollbackResult::NotUndone))
            }
            // A failed item too: some of its files may have been written.
            ItemResult::AlreadyRestored if item.outcome != Some(CompletionState::Skipped) => {
                Some((item.item.clone(), RollbackResult::NotUndone))
            }
            _ => None,
        })
        .collect();
    let changed = items
        .iter()
        .any(|(_, r)| matches!(r, RollbackResult::Restored | RollbackResult::Removed));
    RollbackReport {
        announcement: announce(changed, store),
        items,
    }
}

pub(crate) fn roll_back_variable(
    name: &str,
    previous: Option<&ComponentValue>,
    written: &ComponentValue,
    store: &mut dyn VariableStore,
) -> RollbackResult {
    let current = match store.read_variable(name) {
        Ok(current) => current,
        Err(e) => return RollbackResult::ReadFailed(e),
    };
    if current.as_ref() == previous {
        return RollbackResult::AlreadyAsBefore;
    }
    if current.as_ref() != Some(written) {
        return RollbackResult::ChangedSinceRestore;
    }
    let (result, done) = match previous {
        Some(value) => (store.write_variable(name, value), RollbackResult::Restored),
        None => (store.remove_variable(name), RollbackResult::Removed),
    };
    match result {
        Ok(()) => done,
        Err(e) => RollbackResult::WriteFailed(e),
    }
}

/// The user's answer after a guided manual step (`Manual` method).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualStep {
    /// The user says the step is done. MigrateX cannot check it, so the item is
    /// Completed with Warnings, never Completed (`SPEC.md` §18), and its verification
    /// stays Unverified.
    Done,
    /// The user did not do it: the item was not migrated.
    NotDone,
}

/// Records the outcome of a `Manual` item that has none yet.
pub fn record_manual_step(
    job: &mut MigrationJob,
    item: &ItemId,
    step: ManualStep,
) -> Result<CompletionState, RestoreError> {
    // The user answers while the job runs; a paused, cancelled or failed job takes
    // only the outcomes of work already under way, through its worker.
    if job.state() != JobState::Running {
        return Err(RestoreError::JobNotRunning(job.state()));
    }
    let manual = job.plan().items.iter().any(|i| {
        i.id() == item && i.choice() == Some(MethodChoice::Migrate(MigrationMethod::Manual))
    });
    if !manual {
        return Err(RestoreError::NotManual(item.clone()));
    }
    let outcome = match step {
        ManualStep::Done => CompletionState::CompletedWithWarnings,
        ManualStep::NotDone => CompletionState::Failed,
    };
    job.record(item, outcome).map_err(RestoreError::Job)?;
    Ok(outcome)
}

fn restore_variable(
    plan: &MigrationPlan,
    payload: &VariablePayload,
    store: &mut dyn VariableStore,
) -> ItemResult {
    let current = match store.read_variable(&payload.name) {
        Ok(current) => current,
        Err(e) => return ItemResult::ReadFailed(e),
    };
    let next = match &current {
        None => payload.value.clone(),
        Some(current) if *current == payload.value => return ItemResult::AlreadyPresent,
        // PATH is merged, never replaced (Items step: "its entries are merged").
        Some(current) if is_merged(&payload.name) => match merge_path(current, &payload.value) {
            None => return ItemResult::NotText,
            Some(merged) if merged == *current => return ItemResult::AlreadyPresent,
            Some(merged) => merged,
        },
        Some(_) => {
            let resolution = plan
                .conflicts
                .iter()
                .find(|c| *c.item() == payload.item)
                .and_then(|c| c.resolution());
            match resolution {
                Some(ConflictResolution::Overwrite) => payload.value.clone(),
                Some(ConflictResolution::KeepDestination) => return ItemResult::KeptDestination,
                _ => return ItemResult::DestinationDiffers,
            }
        }
    };
    match store.write_variable(&payload.name, &next) {
        Ok(()) => ItemResult::Written {
            name: payload.name.clone(),
            previous: current,
            written: next,
        },
        Err(e) => ItemResult::WriteFailed(e),
    }
}

/// The variables that decide where Git looks for its settings.
const HOME_VARIABLES: [&str; 5] = [
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "XDG_CONFIG_HOME",
    "GIT_CONFIG_GLOBAL",
];

/// Whether this restore would write `payload`'s variable: the item is migrated, and
/// the destination has none or the user chose to replace it.
fn writes(plan: &MigrationPlan, payload: &VariablePayload, store: &dyn VariableStore) -> bool {
    let migrated = plan.items.iter().any(|i| {
        *i.id() == payload.item
            && i.choice()
                == Some(MethodChoice::Migrate(
                    MigrationMethod::ConfigurationExportImport,
                ))
    });
    let overwrite = plan.conflicts.iter().any(|c| {
        *c.item() == payload.item && c.resolution() == Some(ConflictResolution::Overwrite)
    });
    migrated && (overwrite || matches!(store.read_variable(&payload.name), Ok(None)))
}

/// The variables that make Git on the destination read other files than the ones
/// restore writes: as this process sees them, as they are saved for the user (the
/// process's go stale after a restore), and as `written` is about to save them. An
/// error when a saved one cannot be read: then it is not known where Git looks.
pub(crate) fn git_redirected(
    profile: &Path,
    environment: &[(String, String)],
    store: &dyn VariableStore,
    written: &[(&str, &ComponentValue)],
) -> Result<Vec<&'static str>, StoreError> {
    let process = |name: &str| {
        environment
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    };
    // As a program started afterwards would see it. Only an expandable value has its
    // references replaced; one that cannot be read as text is some other place.
    let seen = |value: &ComponentValue| match value {
        ComponentValue::Expandable(text) => expand(text, profile, &process),
        other => other.text().map_or_else(|| "%?%".to_owned(), str::to_owned),
    };

    let mut found = git::redirections(process, profile);
    let mut saved = Vec::new();
    for name in HOME_VARIABLES {
        if let Some(value) = store.read_variable(name)? {
            saved.push((name, seen(&value)));
        }
    }
    let written: Vec<(&str, String)> = written.iter().map(|&(n, v)| (n, seen(v))).collect();
    for source in [saved, written] {
        let value = |name: &str| {
            let own = source.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
            // The drive and path come from the logon when nothing saves them.
            own.map(|(_, value)| value.clone()).or_else(|| {
                matches!(name, "HOMEDRIVE" | "HOMEPATH")
                    .then(|| process(name))
                    .flatten()
            })
        };
        found.extend(git::redirections(value, profile));
    }
    let mut once = HashSet::new();
    found.retain(|name| once.insert(*name));
    Ok(found)
}

/// `text` with each `%NAME%` replaced; one that names nothing stays, so it is not
/// taken for the profile folder.
fn expand(text: &str, profile: &Path, env: &impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let Some((name, after)) = after.split_once('%') else {
            out.push('%');
            rest = after;
            break;
        };
        let value = if name.eq_ignore_ascii_case("USERPROFILE") {
            Some(profile.to_string_lossy().into_owned())
        } else {
            env(name)
        };
        match value {
            Some(value) => out.push_str(&value),
            None => out.push_str(&format!("%{name}%")),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Git's files as the writer takes them.
pub(crate) fn incoming(files: &[ConfigFile]) -> Vec<Incoming<'_>> {
    files
        .iter()
        .map(|file| Incoming {
            path: file.path.as_str(),
            bytes: &file.bytes,
        })
        .collect()
}

/// The conflict the user resolves before Git's files are written: at least one of
/// them would replace other content (`SPEC.md` §12). The files are one item, since
/// they include one another, so keeping the destination keeps all of them.
pub fn git_conflict(profile: &Path, files: &[ConfigFile]) -> Result<Option<Conflict>, Refused> {
    let replaced = git_files::inspect(profile, &incoming(files))?.replaced;
    Ok((!replaced.is_empty()).then(|| {
        let item = Configuration::item_id();
        let options = vec![
            ConflictResolution::Overwrite,
            ConflictResolution::KeepDestination,
        ];
        Conflict::new(
            item.as_str().to_owned(),
            item,
            ConflictKind::ExistingConfiguration,
            options,
        )
        .expect("an id and two options")
    }))
}

/// The conflict the user resolves before `payload`'s variable is written: the
/// destination holds another value (`SPEC.md` §12). PATH is merged, so it has none.
/// Neither value is kept in the conflict: a variable may hold a secret.
pub fn variable_conflict(
    payload: &VariablePayload,
    store: &dyn VariableStore,
) -> Result<Option<Conflict>, StoreError> {
    let current = store.read_variable(&payload.name)?;
    let differs = current.is_some_and(|current| current != payload.value);
    Ok((differs && !is_merged(&payload.name)).then(|| {
        let options = vec![
            ConflictResolution::Overwrite,
            ConflictResolution::KeepDestination,
        ];
        Conflict::new(
            payload.item.as_str().to_owned(),
            payload.item.clone(),
            ConflictKind::ExistingConfiguration,
            options,
        )
        .expect("an id and two options")
    }))
}

/// Whether the variable's entries are added to the destination's, never replacing them.
fn is_merged(name: &str) -> bool {
    name.eq_ignore_ascii_case("path")
}

const KEEP: Option<ConflictResolution> = Some(ConflictResolution::KeepDestination);

/// The user's resolution of `item`'s conflict.
fn resolution(plan: &MigrationPlan, item: &ItemId) -> Option<ConflictResolution> {
    plan.conflicts
        .iter()
        .find(|c| c.item() == item)
        .and_then(|c| c.resolution())
}

/// Writes Git's files. A file that differs is replaced only under the user's
/// Overwrite resolution, as a variable is.
fn restore_git(plan: &MigrationPlan, item: &ItemId, git: &mut GitRestore<'_>) -> ItemResult {
    let resolution = resolution(plan, item);
    // Kept as a whole: not even a file the destination lacks is added.
    if resolution == KEEP {
        return ItemResult::KeptDestination;
    }
    let files = incoming(git.files);
    let replace = resolution == Some(ConflictResolution::Overwrite);
    let failed = |why: String| ItemResult::WriteFailed(StoreError(why));
    match git_files::write(git.profile, &files, replace, |o| (git.keep)(o)) {
        Ok(written) => ItemResult::Files(written),
        Err(Refused::Differs(_)) => ItemResult::DestinationDiffers,
        Err(Refused::Target(path)) => ItemResult::ReadFailed(StoreError(format!(
            "{} is a link, not a file, or cannot be read",
            shown(&path)
        ))),
        Err(Refused::Backup(path, why)) => failed(format!(
            "{} could not be kept first; nothing was written: {why}",
            shown(&path)
        )),
        Err(Refused::NoProfile) => failed("the profile folder is missing".to_owned()),
        Err(Refused::Path(path)) => failed(format!("{} must not be written", shown(&path))),
    }
}

/// The destination's PATH with each incoming entry it lacks appended, in incoming
/// order. Entries compare without regard to case; the destination's entries and their
/// order are kept. The result stays expandable if the destination's was, and becomes
/// expandable when any entry of an expandable incoming value uses a `%` reference,
/// appended or already present: stored as plain text, the reference would never be
/// expanded. Verification checks the same rule.
/// `None` when either value is not text.
fn merge_path(current: &ComponentValue, incoming: &ComponentValue) -> Option<ComponentValue> {
    let (text, new) = (current.text()?, incoming.text()?);
    let mut seen: HashSet<String> = text.split(';').map(str::to_lowercase).collect();
    let mut merged = text.to_owned();
    let mut expandable = matches!(current, ComponentValue::Expandable(_));
    for entry in new.split(';').filter(|e| !e.is_empty()) {
        expandable |= matches!(incoming, ComponentValue::Expandable(_)) && entry.contains('%');
        if !seen.insert(entry.to_lowercase()) {
            continue;
        }
        if !merged.is_empty() && !merged.ends_with(';') {
            merged.push(';');
        }
        merged.push_str(entry);
    }
    Some(if expandable {
        ComponentValue::Expandable(merged)
    } else {
        ComponentValue::Text(merged)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::domain::entities::conflict::{Conflict, ConflictKind};
    use crate::domain::entities::dependency::{Dependency, DependencyDecision, DependencyStatus};
    use crate::domain::entities::device::{ConnectionStatus, Device, DeviceRole, TrustState};
    use crate::domain::entities::inventory::{
        ApplicationInfo, ComponentKind, EnvironmentComponent, Freshness,
    };
    use crate::domain::entities::migration_item::{MigrationItem, SupportLevel};
    use crate::domain::entities::migration_job::JobId;
    use crate::domain::entities::package_manifest::{PackageManifest, SUPPORTED_FORMAT_VERSION};
    use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanResults, ScanSnapshot};
    use crate::domain::value_objects::check_results::ValidationVerdict;
    use ComponentValue::{Expandable, Text};
    use std::time::UNIX_EPOCH;

    /// An in-memory destination. Names match without regard to case, as on Windows.
    #[derive(Default)]
    pub(crate) struct FakeStore {
        pub(crate) values: Vec<(String, ComponentValue)>,
        pub(crate) fail_read: bool,
        pub(crate) fail_write: bool,
        pub(crate) fail_announce: bool,
        /// How many times running programs were told about changes.
        pub(crate) announced: usize,
    }

    impl FakeStore {
        pub(crate) fn with(values: &[(&str, ComponentValue)]) -> Self {
            Self {
                values: values
                    .iter()
                    .map(|(n, v)| ((*n).to_owned(), v.clone()))
                    .collect(),
                ..Self::default()
            }
        }

        pub(crate) fn get(&self, name: &str) -> Option<&ComponentValue> {
            self.values
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v)
        }
    }

    impl VariableStore for FakeStore {
        fn read_variable(&self, name: &str) -> Result<Option<ComponentValue>, StoreError> {
            if self.fail_read {
                return Err(StoreError("read refused".to_owned()));
            }
            Ok(self.get(name).cloned())
        }

        fn write_variable(&mut self, name: &str, value: &ComponentValue) -> Result<(), StoreError> {
            if self.fail_write {
                return Err(StoreError("write refused".to_owned()));
            }
            self.values.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            self.values.push((name.to_owned(), value.clone()));
            Ok(())
        }

        fn remove_variable(&mut self, name: &str) -> Result<(), StoreError> {
            if self.fail_write {
                return Err(StoreError("remove refused".to_owned()));
            }
            self.values.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            Ok(())
        }

        fn announce_changes(&mut self) -> Result<(), StoreError> {
            if self.fail_announce {
                return Err(StoreError("announce refused".to_owned()));
            }
            self.announced += 1;
            Ok(())
        }
    }

    const VARIABLES: [&str; 3] = ["PATH", "EDITOR", "LANG"];

    fn variable(name: &str) -> EnvironmentComponent {
        EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            key: name.to_lowercase(),
            name: name.to_owned(),
            version: None,
            value: None,
            sensitive: false,
            freshness: Freshness::Current,
        }
    }

    fn snapshot() -> ScanSnapshot {
        let app = ApplicationInfo {
            key: "notes".to_owned(),
            name: "Notes".to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        };
        ScanSnapshot::first(
            DeviceId::new("old-pc").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(vec![app])),
                environment: AreaScan::Scanned(Findings::complete(
                    VARIABLES.iter().map(|n| variable(n)).collect(),
                )),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        )
    }

    pub(crate) fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("id")
    }

    fn device(name: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(name).expect("id"),
            name: name.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    pub(crate) fn item(s: &str, method: MigrationMethod, choice: MethodChoice) -> MigrationItem {
        named(s, s, method, choice)
    }

    fn named(s: &str, name: &str, method: MigrationMethod, choice: MethodChoice) -> MigrationItem {
        let mut item =
            MigrationItem::new(s, name, SupportLevel::Full, vec![method], None, "").expect("item");
        item.choose(choice).expect("offered");
        item
    }

    fn export() -> MethodChoice {
        MethodChoice::Migrate(MigrationMethod::ConfigurationExportImport)
    }

    /// Every variable migrated, the app restored by a guided manual step.
    pub(crate) fn plan() -> MigrationPlan {
        let mut items: Vec<MigrationItem> = VARIABLES
            .iter()
            .map(|n| {
                named(
                    &format!("var:{}", n.to_lowercase()),
                    n,
                    MigrationMethod::ConfigurationExportImport,
                    export(),
                )
            })
            .collect();
        items.push(item(
            "app:notes",
            MigrationMethod::Manual,
            MethodChoice::Migrate(MigrationMethod::Manual),
        ));
        MigrationPlan {
            source: device("old-pc", DeviceRole::Source),
            destination: device("new-pc", DeviceRole::Destination),
            items,
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            include_secrets: false,
            backup: Default::default(),
        }
    }

    pub(crate) fn running(plan: MigrationPlan) -> MigrationJob {
        running_as("j1", plan)
    }

    pub(crate) fn running_as(id: &str, plan: MigrationPlan) -> MigrationJob {
        let mut job =
            MigrationJob::new(JobId::new(id).expect("id"), plan, &snapshot()).expect("ready plan");
        job.advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
        job
    }

    pub(crate) fn package() -> Package {
        let manifest = PackageManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            items: ["var:path", "var:editor", "var:lang", "app:notes"]
                .map(id)
                .to_vec(),
            entries: vec![],
        };
        let mut package = Package::new("p1", "fixture", manifest);
        package
            .record_validation(
                DeviceId::new("new-pc").expect("id"),
                ValidationVerdict::Passed,
            )
            .expect("run");
        package
    }

    pub(crate) fn approval() -> RestoreApproval {
        RestoreApproval::new("p1", DeviceId::new("new-pc").expect("id"))
    }

    pub(crate) fn payload(name: &str, value: ComponentValue) -> VariablePayload {
        VariablePayload {
            item: id(&format!("var:{}", name.to_lowercase())),
            name: name.to_owned(),
            value,
        }
    }

    pub(crate) fn payloads() -> Vec<VariablePayload> {
        vec![
            payload("PATH", Expandable(r"C:\tools;%USERPROFILE%\bin".to_owned())),
            payload("EDITOR", Text("code".to_owned())),
            payload("LANG", Text("th_TH".to_owned())),
        ]
    }

    fn result(report: &RestoreReport, s: &str) -> (ItemResult, Option<CompletionState>) {
        let r = report
            .items
            .iter()
            .find(|r| r.item == id(s))
            .expect("reported");
        (r.result.clone(), r.outcome)
    }

    #[test]
    fn nothing_is_written_without_validation_approval_and_a_running_job() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let unvalidated = Package::new(
            "p1",
            "fixture",
            PackageManifest {
                format_version: SUPPORTED_FORMAT_VERSION,
                items: vec![],
                entries: vec![],
            },
        );
        assert_eq!(
            restore(
                &mut job,
                &unvalidated,
                &approval(),
                &payloads(),
                None,
                &mut store
            ),
            Err(RestoreError::Package(RestoreBlocker::NotValidated))
        );
        let other_package = RestoreApproval::new("p2", DeviceId::new("new-pc").expect("id"));
        let other_destination = RestoreApproval::new("p1", DeviceId::new("other").expect("id"));
        for approval in [other_package, other_destination] {
            assert_eq!(
                restore(
                    &mut job,
                    &package(),
                    &approval,
                    &payloads(),
                    None,
                    &mut store
                ),
                Err(RestoreError::NotApproved)
            );
        }
        let mut twice = payloads();
        twice.push(payload("LANG", Text("en_US".to_owned())));
        assert_eq!(
            restore(&mut job, &package(), &approval(), &twice, None, &mut store),
            Err(RestoreError::DuplicatePayload(id("var:lang")))
        );
        let mut pending = MigrationJob::new(JobId::new("j2").expect("id"), plan(), &snapshot())
            .expect("ready plan");
        assert_eq!(
            restore(
                &mut pending,
                &package(),
                &approval(),
                &payloads(),
                None,
                &mut store
            ),
            Err(RestoreError::JobNotRunning(JobState::Pending))
        );
        assert!(store.values.is_empty());
        assert_eq!(job.outcome(&id("var:editor")), None);
    }

    /// Exactly the variables a restore refuses for want of a resolution are conflicts.
    #[test]
    fn a_variable_conflicts_exactly_when_restore_would_refuse_it() {
        let mut store = FakeStore::with(&[
            ("PATH", Text(r"C:\Windows".to_owned())),
            ("EDITOR", Text("vim".to_owned())),
            ("LANG", Text("th_TH".to_owned())),
        ]);
        let conflicts: Vec<_> = payloads()
            .iter()
            .filter_map(|p| variable_conflict(p, &store).expect("read"))
            .collect();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        for item in ["var:path", "var:editor", "var:lang"] {
            let refused = result(&report, item).0 == ItemResult::DestinationDiffers;
            let found = conflicts.iter().any(|c| *c.item() == id(item));
            assert_eq!(found, refused, "{item}");
        }
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), ConflictKind::ExistingConfiguration);
        assert_eq!(conflicts[0].resolution(), None, "the user chooses");

        // A destination PATH that differs is merged, whatever case it is written in.
        let path = payload("Path", Text(r"C:\other".to_owned()));
        assert_eq!(variable_conflict(&path, &store), Ok(None));
    }

    #[test]
    fn payloads_must_match_the_package_and_the_approved_items() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let mut renamed = payloads();
        renamed[1].name = "ComSpec".to_owned();
        assert_eq!(
            restore(
                &mut job,
                &package(),
                &approval(),
                &renamed,
                None,
                &mut store
            ),
            Err(RestoreError::NameMismatch(id("var:editor")))
        );
        let mut unlisted = payloads();
        unlisted.push(payload("TEMP", Text("x".to_owned())));
        assert_eq!(
            restore(
                &mut job,
                &package(),
                &approval(),
                &unlisted,
                None,
                &mut store
            ),
            Err(RestoreError::NotInPackage(id("var:temp")))
        );
        assert!(store.values.is_empty());
    }

    #[test]
    fn a_job_is_restored_once() {
        let mut store = FakeStore {
            fail_write: true,
            ..FakeStore::default()
        };
        let mut job = running(plan());
        restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(job.outcome(&id("var:path")), Some(CompletionState::Failed));
        store.fail_write = false;
        assert_eq!(
            restore(
                &mut job,
                &package(),
                &approval(),
                &payloads(),
                None,
                &mut store
            ),
            Err(RestoreError::AlreadyRestored)
        );
        assert!(store.values.is_empty());
    }

    #[test]
    fn new_variables_are_written_and_their_absence_is_kept_for_rollback() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "var:editor"),
            (
                ItemResult::Written {
                    name: "EDITOR".to_owned(),
                    previous: None,
                    written: Text("code".to_owned()),
                },
                Some(CompletionState::Completed)
            )
        );
        assert_eq!(store.get("EDITOR"), Some(&Text("code".to_owned())));
        assert_eq!(
            store.get("PATH"),
            Some(&Expandable(r"C:\tools;%USERPROFILE%\bin".to_owned()))
        );
        assert_eq!(
            job.outcome(&id("var:editor")),
            Some(CompletionState::Completed)
        );
    }

    #[test]
    fn path_is_merged_never_replaced() {
        let mut store = FakeStore::with(&[("PATH", Text(r"C:\Windows;c:\TOOLS;".to_owned()))]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        let merged = Expandable(r"C:\Windows;c:\TOOLS;%USERPROFILE%\bin".to_owned());
        assert_eq!(store.get("path"), Some(&merged));
        assert_eq!(
            result(&report, "var:path"),
            (
                ItemResult::Written {
                    name: "PATH".to_owned(),
                    previous: Some(Text(r"C:\Windows;c:\TOOLS;".to_owned())),
                    written: merged.clone(),
                },
                Some(CompletionState::Completed)
            )
        );
    }

    #[test]
    fn a_merged_path_stays_text_without_new_references() {
        let current = Text(r"C:\Windows".to_owned());
        assert_eq!(
            merge_path(&current, &Expandable(r"C:\tools;C:\Windows".to_owned())),
            Some(Text(r"C:\Windows;C:\tools".to_owned()))
        );
        assert_eq!(
            merge_path(&current, &Text(r"%X%\bin".to_owned())),
            Some(Text(r"C:\Windows;%X%\bin".to_owned()))
        );
        let expandable = Expandable(r"%SystemRoot%".to_owned());
        assert_eq!(
            merge_path(&expandable, &Text(r"C:\tools".to_owned())),
            Some(Expandable(r"%SystemRoot%;C:\tools".to_owned()))
        );
        assert_eq!(
            merge_path(&Text(String::new()), &Text(r"C:\a;;C:\b".to_owned())),
            Some(Text(r"C:\a;C:\b".to_owned()))
        );
        assert_eq!(
            merge_path(&current, &Text(r"C:\a;".to_owned())),
            Some(Text(r"C:\Windows;C:\a".to_owned()))
        );
        let raw = ComponentValue::Raw {
            native_type: 3,
            bytes: vec![1],
        };
        assert_eq!(merge_path(&raw, &current), None);
        assert_eq!(merge_path(&current, &raw), None);
    }

    #[test]
    fn a_path_with_every_entry_present_is_not_written() {
        let current = Expandable(r"%USERPROFILE%\BIN;C:\Tools".to_owned());
        let mut store = FakeStore::with(&[("Path", current.clone())]);
        store.fail_write = true;
        let mut job = running(plan());
        let only_path = [payloads().remove(0)];
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &only_path,
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "var:path"),
            (ItemResult::AlreadyPresent, Some(CompletionState::Completed))
        );
        assert_eq!(store.get("PATH"), Some(&current));
    }

    #[test]
    fn a_different_value_is_kept_unless_the_user_chose_overwrite() {
        let store_with = || {
            FakeStore::with(&[
                ("EDITOR", Text("vim".to_owned())),
                ("LANG", Text("th_TH".to_owned())),
            ])
        };
        let mut store = store_with();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "var:editor"),
            (
                ItemResult::DestinationDiffers,
                Some(CompletionState::Failed)
            )
        );
        assert_eq!(
            result(&report, "var:lang"),
            (ItemResult::AlreadyPresent, Some(CompletionState::Completed))
        );
        assert_eq!(store.get("EDITOR"), Some(&Text("vim".to_owned())));

        for (resolution, expected, value) in [
            (
                ConflictResolution::Overwrite,
                (
                    ItemResult::Written {
                        name: "EDITOR".to_owned(),
                        previous: Some(Text("vim".to_owned())),
                        written: Text("code".to_owned()),
                    },
                    Some(CompletionState::Completed),
                ),
                "code",
            ),
            (
                ConflictResolution::KeepDestination,
                (ItemResult::KeptDestination, Some(CompletionState::Skipped)),
                "vim",
            ),
            (
                ConflictResolution::Merge,
                (
                    ItemResult::DestinationDiffers,
                    Some(CompletionState::Failed),
                ),
                "vim",
            ),
        ] {
            let mut plan = plan();
            let mut conflict = Conflict::new(
                "c1",
                id("var:editor"),
                ConflictKind::ExistingConfiguration,
                vec![
                    ConflictResolution::Overwrite,
                    ConflictResolution::KeepDestination,
                    ConflictResolution::Merge,
                ],
            )
            .expect("conflict");
            conflict.resolve(resolution).expect("offered");
            plan.conflicts.push(conflict);
            let mut store = store_with();
            let mut job = running(plan);
            let report = restore(
                &mut job,
                &package(),
                &approval(),
                &payloads(),
                None,
                &mut store,
            )
            .expect("ran");
            assert_eq!(result(&report, "var:editor"), expected, "{resolution:?}");
            assert_eq!(store.get("EDITOR"), Some(&Text(value.to_owned())));
        }
    }

    #[test]
    fn read_and_write_failures_fail_the_item_only() {
        for fail_read in [true, false] {
            let mut store = FakeStore {
                fail_read,
                fail_write: !fail_read,
                ..FakeStore::default()
            };
            let mut job = running(plan());
            let report = restore(
                &mut job,
                &package(),
                &approval(),
                &payloads(),
                None,
                &mut store,
            )
            .expect("ran");
            let expected = if fail_read {
                ItemResult::ReadFailed(StoreError("read refused".to_owned()))
            } else {
                ItemResult::WriteFailed(StoreError("write refused".to_owned()))
            };
            assert_eq!(
                result(&report, "var:editor"),
                (expected, Some(CompletionState::Failed))
            );
        }
    }

    #[test]
    fn a_path_that_is_not_text_is_not_merged() {
        let raw = ComponentValue::Raw {
            native_type: 3,
            bytes: vec![1, 2],
        };
        let mut store = FakeStore::with(&[("PATH", raw.clone())]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "var:path"),
            (ItemResult::NotText, Some(CompletionState::Failed))
        );
        assert_eq!(store.get("PATH"), Some(&raw));
    }

    #[test]
    fn items_without_an_executor_wait_and_the_job_cannot_finish() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "app:notes"),
            (ItemResult::Waiting(MigrationMethod::Manual), None)
        );
        assert_eq!(job.outcome(&id("app:notes")), None);
        assert_eq!(job.finish(UNIX_EPOCH), Err(JobError::OutcomesMissing(1)));
        job.record(&id("app:notes"), CompletionState::Failed)
            .expect("recorded");
        assert_eq!(job.finish(UNIX_EPOCH), Ok(JobState::CompletedWithWarnings));
    }

    #[test]
    fn a_payload_applies_only_to_an_item_restored_by_export() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let mut stray = payload("app:notes", Text("x".to_owned()));
        stray.item = id("app:notes");
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &[stray],
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "app:notes"),
            (ItemResult::Waiting(MigrationMethod::Manual), None)
        );
        assert!(store.values.is_empty());
    }

    #[test]
    fn rollback_undoes_each_write_unless_changed_since() {
        let mut store = FakeStore::with(&[
            ("PATH", Text(r"C:\Windows".to_owned())),
            ("LANG", Text("th_TH".to_owned())),
        ]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        // LANG was already equal, so only PATH and EDITOR were written.
        let undone = roll_back(&report, &mut store);
        assert_eq!(store.announced, 2, "once for restore, once for rollback");
        assert_eq!(undone.announcement, Announcement::Sent);
        assert_eq!(
            undone.items,
            [
                (id("var:editor"), RollbackResult::Removed),
                (id("var:path"), RollbackResult::Restored),
            ]
        );
        assert_eq!(store.get("EDITOR"), None);
        assert_eq!(store.get("PATH"), Some(&Text(r"C:\Windows".to_owned())));
        assert_eq!(store.get("LANG"), Some(&Text("th_TH".to_owned())));
        // A second rollback finds everything as before and writes nothing.
        store.fail_write = true;
        assert_eq!(
            roll_back(&report, &mut store),
            RollbackReport {
                items: vec![
                    (id("var:editor"), RollbackResult::AlreadyAsBefore),
                    (id("var:path"), RollbackResult::AlreadyAsBefore),
                ],
                announcement: Announcement::NotNeeded,
            }
        );
        assert_eq!(store.announced, 2);
    }

    #[test]
    fn rollback_never_overwrites_a_later_change() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        store.values.retain(|(n, _)| n != "EDITOR");
        store
            .values
            .push(("EDITOR".to_owned(), Text("nano".to_owned())));
        let undone = roll_back(&report, &mut store).items;
        assert!(undone.contains(&(id("var:editor"), RollbackResult::ChangedSinceRestore)));
        assert_eq!(store.get("EDITOR"), Some(&Text("nano".to_owned())));
        assert!(undone.contains(&(id("var:lang"), RollbackResult::Removed)));
    }

    #[test]
    fn rollback_reports_store_failures() {
        let mut store = FakeStore::with(&[("EDITOR", Text("vim".to_owned()))]);
        let mut plan = plan();
        let mut overwrite = Conflict::new(
            "c1",
            id("var:editor"),
            ConflictKind::ExistingConfiguration,
            vec![ConflictResolution::Overwrite],
        )
        .expect("conflict");
        overwrite
            .resolve(ConflictResolution::Overwrite)
            .expect("offered");
        plan.conflicts.push(overwrite);
        let mut job = running(plan);
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        store.fail_write = true;
        let undone = roll_back(&report, &mut store);
        // Nothing was undone, so nothing is announced.
        assert_eq!(undone.announcement, Announcement::NotNeeded);
        let undone = undone.items;
        assert!(undone.contains(&(
            id("var:editor"),
            RollbackResult::WriteFailed(StoreError("write refused".to_owned()))
        )));
        assert!(undone.contains(&(
            id("var:lang"),
            RollbackResult::WriteFailed(StoreError("remove refused".to_owned()))
        )));
        store.fail_read = true;
        assert!(roll_back(&report, &mut store).items.contains(&(
            id("var:path"),
            RollbackResult::ReadFailed(StoreError("read refused".to_owned()))
        )));
    }

    #[test]
    fn changes_are_announced_once_and_only_when_made() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(report.announcement, Announcement::Sent);
        assert_eq!(store.announced, 1, "three writes, one announcement");

        let mut store = FakeStore::with(&[
            ("PATH", Expandable(r"C:\tools;%USERPROFILE%\bin".to_owned())),
            ("EDITOR", Text("code".to_owned())),
            ("LANG", Text("th_TH".to_owned())),
        ]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(report.announcement, Announcement::NotNeeded);
        assert_eq!(store.announced, 0);
    }

    #[test]
    fn a_failed_announcement_changes_no_outcome() {
        let mut store = FakeStore {
            fail_announce: true,
            ..FakeStore::default()
        };
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            report.announcement,
            Announcement::Failed(StoreError("announce refused".to_owned()))
        );
        assert_eq!(
            result(&report, "var:editor").1,
            Some(CompletionState::Completed)
        );
        assert_eq!(store.get("EDITOR"), Some(&Text("code".to_owned())));
        assert_eq!(
            roll_back(&report, &mut store).announcement,
            Announcement::Failed(StoreError("announce refused".to_owned()))
        );
        assert_eq!(store.get("EDITOR"), None, "the rollback still ran");
    }

    #[test]
    fn every_result_maps_to_its_report_result() {
        let error = |m: &str| StoreError(m.to_owned());
        for (result, expected) in [
            (ItemResult::SkippedByUser, RestoreResult::SkippedByUser),
            (
                ItemResult::Written {
                    name: "EDITOR".to_owned(),
                    previous: Some(Text("vim".to_owned())),
                    written: Text("code".to_owned()),
                },
                RestoreResult::Written,
            ),
            (ItemResult::AlreadyPresent, RestoreResult::AlreadyPresent),
            (ItemResult::KeptDestination, RestoreResult::KeptDestination),
            (
                ItemResult::DestinationDiffers,
                RestoreResult::DestinationDiffers,
            ),
            (ItemResult::NotText, RestoreResult::NotText),
            (
                ItemResult::ReadFailed(error("read")),
                RestoreResult::ReadFailed("read".to_owned()),
            ),
            (
                ItemResult::WriteFailed(error("write")),
                RestoreResult::WriteFailed("write".to_owned()),
            ),
            (
                ItemResult::Waiting(MigrationMethod::FileBased),
                RestoreResult::Waiting(MigrationMethod::FileBased),
            ),
        ] {
            assert_eq!(result.step(), expected, "{result:?}");
        }
    }

    #[test]
    fn the_report_gets_results_without_values() {
        let mut store = FakeStore::with(&[("PATH", Text(r"C:\Windows".to_owned()))]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        let shown = report.for_report();
        assert_eq!(
            shown.items,
            [
                (id("var:path"), RestoreResult::Written),
                (id("var:editor"), RestoreResult::Written),
                (id("var:lang"), RestoreResult::Written),
                (
                    id("app:notes"),
                    RestoreResult::Waiting(MigrationMethod::Manual)
                ),
            ]
        );
        assert_eq!(shown.announcement, ReportAnnouncement::Sent);
        assert!(
            !format!("{shown:?}").contains("Windows"),
            "no value is shown"
        );

        let mut store = FakeStore {
            fail_read: true,
            fail_announce: true,
            ..FakeStore::default()
        };
        let mut job = running(plan());
        let shown = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran")
        .for_report();
        assert_eq!(
            shown.items[0],
            (
                id("var:path"),
                RestoreResult::ReadFailed("read refused".to_owned())
            )
        );
        assert_eq!(shown.announcement, ReportAnnouncement::NotNeeded);
    }

    #[test]
    fn a_manual_step_recorded_first_does_not_block_restore() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        record_manual_step(&mut job, &id("app:notes"), ManualStep::Done).expect("manual");
        restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(store.get("EDITOR"), Some(&Text("code".to_owned())));
        assert_eq!(job.finish(UNIX_EPOCH), Ok(JobState::CompletedWithWarnings));
    }

    #[test]
    fn a_reference_already_in_a_text_path_becomes_expandable() {
        let mut store = FakeStore::with(&[("PATH", Text(r"%USERPROFILE%\bin".to_owned()))]);
        let mut job = running(plan());
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            store.get("PATH"),
            Some(&Expandable(r"%USERPROFILE%\bin;C:\tools".to_owned()))
        );
        assert_eq!(
            result(&report, "var:path").1,
            Some(CompletionState::Completed)
        );
    }

    #[test]
    fn a_manual_step_is_never_completed_without_warnings() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            record_manual_step(&mut job, &id("var:path"), ManualStep::Done),
            Err(RestoreError::NotManual(id("var:path")))
        );
        assert_eq!(
            record_manual_step(&mut job, &id("app:notes"), ManualStep::Done),
            Ok(CompletionState::CompletedWithWarnings)
        );
        assert_eq!(job.finish(UNIX_EPOCH), Ok(JobState::CompletedWithWarnings));

        let mut job = running(plan());
        restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut FakeStore::default(),
        )
        .expect("ran");
        assert_eq!(
            record_manual_step(&mut job, &id("app:notes"), ManualStep::NotDone),
            Ok(CompletionState::Failed)
        );
        assert!(matches!(
            record_manual_step(&mut job, &id("app:notes"), ManualStep::Done),
            Err(RestoreError::Job(JobError::OutcomeAlreadyRecorded(_)))
        ));

        let mut cancelled = running(plan());
        cancelled
            .advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("cancelled");
        assert_eq!(
            record_manual_step(&mut cancelled, &id("app:notes"), ManualStep::Done),
            Err(RestoreError::JobNotRunning(JobState::Cancelled))
        );
    }

    #[test]
    fn skipped_items_are_recorded_and_the_job_finishes() {
        let mut plan = plan();
        plan.items.retain(|i| i.id().as_str().starts_with("var:"));
        plan.items.push(item(
            "app:notes",
            MigrationMethod::Manual,
            MethodChoice::Skip,
        ));
        let mut store = FakeStore::default();
        let mut job = running(plan);
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(
            result(&report, "app:notes"),
            (ItemResult::SkippedByUser, Some(CompletionState::Skipped))
        );
        assert_eq!(job.finish(UNIX_EPOCH), Ok(JobState::Completed));
    }

    #[test]
    fn items_needing_a_dependency_not_installed_finish_with_warnings() {
        let mut plan = plan();
        let mut approved = Dependency::new(
            "dep:shell",
            "Shell",
            vec![id("var:editor")],
            DependencyStatus::Missing,
            "",
        )
        .expect("dependency");
        approved
            .decide(DependencyDecision::Install)
            .expect("missing");
        let mut declined = Dependency::new(
            "dep:locale",
            "Locale",
            vec![id("var:lang")],
            DependencyStatus::Missing,
            "",
        )
        .expect("dependency");
        declined.decide(DependencyDecision::Skip).expect("missing");
        plan.dependencies = vec![approved, declined];
        let mut store = FakeStore::default();
        let mut job = running(plan);
        let report = restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        assert_eq!(report.not_installed, ["dep:shell"]);
        for s in ["var:editor", "var:lang"] {
            assert_eq!(
                result(&report, s).1,
                Some(CompletionState::CompletedWithWarnings),
                "{s}"
            );
        }
        assert_eq!(
            result(&report, "var:path").1,
            Some(CompletionState::Completed)
        );
    }

    #[test]
    fn a_rollback_is_complete_only_when_every_item_is_as_before() {
        let id = |s: &str| ItemId::new(s).expect("id");
        let report = |result| RollbackReport {
            items: vec![
                (id("var:a"), RollbackResult::Restored),
                (id("var:b"), result),
            ],
            announcement: Announcement::Sent,
        };
        assert!(report(RollbackResult::Removed).is_complete());
        assert!(report(RollbackResult::AlreadyAsBefore).is_complete());
        assert!(!report(RollbackResult::ChangedSinceRestore).is_complete());
        let refused = || StoreError("refused".to_owned());
        assert!(!report(RollbackResult::ReadFailed(refused())).is_complete());
        assert!(!report(RollbackResult::WriteFailed(refused())).is_complete());
    }

    #[test]
    fn resume_skips_recorded_items_and_writes_only_the_rest() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        // Progress recorded before the interruption: two variables are done.
        job.record(&id("var:path"), CompletionState::Completed)
            .expect("recorded");
        job.record(&id("var:editor"), CompletionState::Completed)
            .expect("recorded");
        let report = resume_restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("resumed");
        // The recorded items are reported with the outcomes they already hold.
        assert_eq!(
            result(&report, "var:path"),
            (
                ItemResult::AlreadyRestored,
                Some(CompletionState::Completed)
            )
        );
        assert_eq!(
            result(&report, "var:editor"),
            (
                ItemResult::AlreadyRestored,
                Some(CompletionState::Completed)
            )
        );
        // The rest was restored now: only LANG reaches the store.
        assert_eq!(store.get("LANG"), Some(&Text("th_TH".to_owned())));
        assert_eq!(store.get("PATH"), None);
        assert_eq!(store.get("EDITOR"), None);
        assert_eq!(
            job.outcome(&id("var:lang")),
            Some(CompletionState::Completed)
        );
        // A recorded outcome is never recorded again; the job keeps its first start.
        assert_eq!(
            job.outcome(&id("var:path")),
            Some(CompletionState::Completed)
        );
        assert_eq!(store.announced, 1, "the one write was announced");
    }

    #[test]
    fn resume_keeps_recorded_skip_outcomes_standing() {
        let mut store = FakeStore::default();
        let mut plan = plan();
        plan.items[0].choose(MethodChoice::Skip).expect("always");
        let mut job = running(plan);
        job.record(&id("var:path"), CompletionState::Skipped)
            .expect("recorded");
        let report = resume_restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("resumed");
        assert_eq!(
            result(&report, "var:path"),
            (ItemResult::AlreadyRestored, Some(CompletionState::Skipped))
        );
        assert_eq!(
            store.values.len(),
            2,
            "only the two other variables written"
        );
    }

    #[test]
    fn resume_refuses_the_same_gates_as_a_first_restore() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        job.record(&id("var:path"), CompletionState::Completed)
            .expect("recorded");
        let unvalidated = Package::new(
            "p1",
            "fixture",
            PackageManifest {
                format_version: SUPPORTED_FORMAT_VERSION,
                items: vec![],
                entries: vec![],
            },
        );
        assert_eq!(
            resume_restore(
                &mut job,
                &unvalidated,
                &approval(),
                &payloads(),
                None,
                &mut store
            ),
            Err(RestoreError::Package(RestoreBlocker::NotValidated))
        );
        let other = RestoreApproval::new("p2", DeviceId::new("new-pc").expect("id"));
        assert_eq!(
            resume_restore(&mut job, &package(), &other, &payloads(), None, &mut store),
            Err(RestoreError::NotApproved)
        );
        let mut pending = MigrationJob::new(JobId::new("j2").expect("id"), plan(), &snapshot())
            .expect("ready plan");
        assert_eq!(
            resume_restore(
                &mut pending,
                &package(),
                &approval(),
                &payloads(),
                None,
                &mut store
            ),
            Err(RestoreError::JobNotRunning(JobState::Pending))
        );
        assert!(store.values.is_empty());
    }

    #[test]
    fn resume_of_an_uninterrupted_job_restores_everything() {
        let mut store = FakeStore::default();
        let mut job = running(plan());
        let report = resume_restore(
            &mut job,
            &package(),
            &approval(),
            &payloads(),
            None,
            &mut store,
        )
        .expect("resumed");
        assert!(
            report
                .items
                .iter()
                .all(|r| r.result != ItemResult::AlreadyRestored)
        );
        assert_eq!(store.values.len(), 3);
    }

    /// Git's item copied as files, restored into a temporary profile folder.
    pub(crate) mod git {
        use super::*;
        use crate::domain::entities::configuration::{ConfigFile, Configuration};
        use crate::domain::entities::conflict::ConflictResolution;
        use crate::domain::entities::package_manifest::EntryPath;
        use std::fs;

        pub(crate) fn files(list: &[(&str, &str)]) -> Vec<ConfigFile> {
            list.iter()
                .map(|&(path, text)| ConfigFile {
                    path: EntryPath::new(path).expect("path"),
                    bytes: text.as_bytes().to_vec(),
                    sensitive: false,
                })
                .collect()
        }

        pub(crate) fn job(resolution: Option<ConflictResolution>) -> MigrationJob {
            let copy = MigrationMethod::FileBased;
            let mut plan = plan();
            plan.items = vec![item("config:git", copy, MethodChoice::Migrate(copy))];
            if let Some(resolution) = resolution {
                let kind = ConflictKind::ExistingConfiguration;
                let options = vec![
                    ConflictResolution::Overwrite,
                    ConflictResolution::KeepDestination,
                ];
                let mut conflict =
                    Conflict::new("c1", Configuration::item_id(), kind, options).expect("valid");
                conflict.resolve(resolution).expect("allowed");
                plan.conflicts = vec![conflict];
            }
            job_of(plan, &[])
        }

        fn job_of(plan: MigrationPlan, variables: &[&str]) -> MigrationJob {
            let found = Configuration {
                files: files(&[(".gitconfig", "new")]),
                skipped: Vec::new(),
                redirected: Vec::new(),
            };
            let snapshot = ScanSnapshot::first(
                DeviceId::new("old-pc").expect("id"),
                ScanResults {
                    configuration: AreaScan::Scanned(Findings::complete(found)),
                    applications: AreaScan::Scanned(Findings::complete(Vec::new())),
                    environment: AreaScan::Scanned(Findings::complete(
                        variables.iter().map(|n| variable(n)).collect(),
                    )),
                    capabilities: AreaScan::Unsupported,
                    fingerprints: Vec::new(),
                },
            );
            let mut job =
                MigrationJob::new(JobId::new("g1").expect("id"), plan, &snapshot).expect("ready");
            job.advance(JobState::Preparing, UNIX_EPOCH)
                .expect("allowed");
            job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
            job
        }

        /// Git's item and a `HOME` variable, in either order; `recorded` as after
        /// an interrupted run that wrote the variable.
        fn job_with_home(home_first: bool, recorded: bool) -> MigrationJob {
            let mut plan = job(None).plan().clone();
            let home = named(
                "var:home",
                "HOME",
                MigrationMethod::ConfigurationExportImport,
                export(),
            );
            plan.items.insert(usize::from(!home_first), home);
            let mut snapshot_job = job_of(plan, &["HOME"]);
            if recorded {
                snapshot_job
                    .record(&id("var:home"), CompletionState::Completed)
                    .expect("recorded");
            }
            snapshot_job
        }

        pub(crate) fn store() -> FakeStore {
            FakeStore::default()
        }

        pub(crate) fn destination() -> Device {
            super::device("new-pc", DeviceRole::Destination)
        }

        pub(crate) fn approval() -> RestoreApproval {
            super::approval()
        }

        pub(crate) fn package() -> Package {
            let mut package = super::package();
            package.manifest.items = vec![Configuration::item_id()];
            package
        }

        /// Restores `list` into `profile` and returns the report and what was kept.
        fn run(
            job: &mut MigrationJob,
            profile: &Path,
            list: &[(&str, &str)],
        ) -> (Result<RestoreReport, RestoreError>, Vec<String>) {
            let files = files(list);
            let mut kept = Vec::new();
            let mut keep = |original: Original<'_>| {
                kept.push(original.path.to_owned());
                Ok(())
            };
            let git = GitRestore {
                profile,
                files: &files,
                environment: &[],
                keep: &mut keep,
            };
            let mut store = FakeStore::default();
            let report = restore(job, &package(), &approval(), &[], Some(git), &mut store);
            assert_eq!(store.announced, 0, "no variable changed");
            (report, kept)
        }

        fn only(
            report: Result<RestoreReport, RestoreError>,
        ) -> (ItemResult, Option<CompletionState>) {
            let report = report.expect("ran");
            let item = &report.items[0];
            (item.result.clone(), item.outcome)
        }

        #[test]
        fn files_are_written_and_the_report_names_them() {
            let home = tempfile::tempdir().expect("profile");
            let mut job = job(None);
            let (report, kept) = run(&mut job, home.path(), &[(".gitconfig", "new")]);
            let report = report.expect("ran");
            assert_eq!(kept, [".gitconfig"]);
            assert_eq!(report.items[0].outcome, Some(CompletionState::Completed));
            assert_eq!(
                report.for_report().items[0].1,
                RestoreResult::Files {
                    written: vec![".gitconfig".to_owned()],
                    unchanged: Vec::new(),
                    failed: Vec::new(),
                    not_read: Vec::new(),
                }
            );
            assert_eq!(
                fs::read_to_string(home.path().join(".gitconfig")).expect("file"),
                "new"
            );
            // Nothing puts files back yet, so a rollback does not claim to be complete.
            let rolled = roll_back(&report, &mut FakeStore::default());
            assert_eq!(rolled.items[0].1, RollbackResult::NotUndone);
            assert!(!rolled.is_complete());
        }

        #[test]
        fn a_differing_file_is_replaced_only_when_the_user_chose_to() {
            use ConflictResolution::{KeepDestination, Overwrite};
            for (resolution, result, outcome, after) in [
                (
                    None,
                    Some(ItemResult::DestinationDiffers),
                    CompletionState::Failed,
                    "old",
                ),
                (
                    Some(KeepDestination),
                    Some(ItemResult::KeptDestination),
                    CompletionState::Skipped,
                    "old",
                ),
                (Some(Overwrite), None, CompletionState::Completed, "new"),
            ] {
                let home = tempfile::tempdir().expect("profile");
                fs::write(home.path().join(".gitconfig"), "old").expect("file");
                let mut job = job(resolution);
                let (report, _) = run(&mut job, home.path(), &[(".gitconfig", "new")]);
                let (got, got_outcome) = only(report);
                if let Some(result) = result {
                    assert_eq!(got, result);
                }
                assert_eq!(got_outcome, Some(outcome), "{resolution:?}");
                let held = fs::read_to_string(home.path().join(".gitconfig")).expect("file");
                assert_eq!(held, after, "{resolution:?}");
            }
        }

        #[test]
        fn the_outcome_says_what_is_missing() {
            let home = tempfile::tempdir().expect("profile");
            let list = [(".gitconfig", "new"), (".config/git/hooks/x", "sh")];
            let (report, _) = run(&mut job(None), home.path(), &list);
            assert_eq!(only(report).1, Some(CompletionState::CompletedWithWarnings));
            // Nothing Git would read: nothing is there, so the item failed.
            let home = tempfile::tempdir().expect("profile");
            let (report, _) = run(&mut job(None), home.path(), &list[1..]);
            assert_eq!(only(report).1, Some(CompletionState::Failed));
            let files = Written {
                created: vec!["a".to_owned()],
                failed: vec!["b".to_owned()],
                ..Written::default()
            };
            assert_eq!(files_outcome(&files, false), CompletionState::Failed);
        }

        #[test]
        fn a_path_that_must_not_be_written_stops_everything_first() {
            let home = tempfile::tempdir().expect("profile");
            let mut job = job(None);
            let list = [(".gitconfig", "new"), ("notes.txt", "x")];
            let (report, kept) = run(&mut job, home.path(), &list);
            assert_eq!(report, Err(RestoreError::BadPath("notes.txt".to_owned())));
            assert!(kept.is_empty());
            assert!(!home.path().join(".gitconfig").exists());
            assert_eq!(job.outcome(&Configuration::item_id()), None);
        }

        #[test]
        fn a_conflict_is_raised_only_for_a_file_that_would_be_replaced() {
            let home = tempfile::tempdir().expect("profile");
            let list = files(&[(".gitconfig", "new"), (".config/git/ignore", "new")]);
            // Nothing there, then the same content: nothing to decide.
            assert_eq!(git_conflict(home.path(), &list), Ok(None));
            fs::write(home.path().join(".gitconfig"), "new").expect("file");
            assert_eq!(git_conflict(home.path(), &list), Ok(None));
            fs::write(home.path().join(".gitconfig"), "old").expect("file");
            let conflict = git_conflict(home.path(), &list)
                .expect("read")
                .expect("differs");
            assert_eq!(*conflict.item(), Configuration::item_id());
            assert_eq!(conflict.kind(), ConflictKind::ExistingConfiguration);
            assert_eq!(conflict.resolution(), None);
            assert_eq!(
                conflict.options(),
                [
                    ConflictResolution::Overwrite,
                    ConflictResolution::KeepDestination
                ]
            );
            // Looking writes nothing.
            assert!(!home.path().join(".config").exists());
            let held = fs::read_to_string(home.path().join(".gitconfig")).expect("file");
            assert_eq!(held, "old");
        }

        #[test]
        fn verification_compares_the_destinations_files() {
            use crate::domain::value_objects::check_results::ItemVerification;
            use crate::migration::verification::verify;

            let home = tempfile::tempdir().expect("profile");
            // Two files Git reads, so that one can be wrong while the other holds.
            let list = [
                (".gitconfig", "new"),
                (".config/git/ignore", "new"),
                (".config/git/hooks/x", "sh"),
            ];
            let mut job = job(None);
            run(&mut job, home.path(), &list).0.expect("ran");
            let status = |job: &MigrationJob, list: &[(&str, &str)], profile: &Path| {
                let held = files(list);
                let git = Some((profile, held.as_slice(), &[][..]));
                verify(job, &[], git, &FakeStore::default()).items[0].1
            };
            // One file Git would not read, then none.
            assert_eq!(
                status(&job, &list, home.path()),
                ItemVerification::PassedWithWarnings
            );
            assert_eq!(
                status(&job, &list[..2], home.path()),
                ItemVerification::Passed
            );
            // A path that must not be read is no check, not a pass.
            assert_eq!(
                status(&job, &[("notes.txt", "x")], home.path()),
                ItemVerification::Unverified
            );
            fs::write(home.path().join(".gitconfig"), "changed").expect("edit");
            assert_eq!(status(&job, &list, home.path()), ItemVerification::Failed);
            fs::remove_file(home.path().join(".gitconfig")).expect("removed");
            assert_eq!(status(&job, &list, home.path()), ItemVerification::Failed);
            // Without the files there is nothing to compare.
            let none = verify(&job, &[], None, &FakeStore::default()).items[0].1;
            assert_eq!(none, ItemVerification::Unverified);
        }

        #[test]
        fn a_redirection_from_any_source_is_found() {
            let profile = Path::new(r"C:\Users\new");
            let elsewhere = Text(r"C:\Users\old".to_owned());
            let found = |env: &[(&str, &str)],
                         saved: &[(&str, ComponentValue)],
                         written: &[(&str, &ComponentValue)]| {
                let env: Vec<(String, String)> = env
                    .iter()
                    .map(|&(n, v)| (n.to_owned(), v.to_owned()))
                    .collect();
                git_redirected(profile, &env, &FakeStore::with(saved), written).expect("read")
            };
            assert_eq!(found(&[], &[], &[]), [""; 0]);
            assert_eq!(found(&[("home", r"D:\x")], &[], &[]), ["HOME"]);
            assert_eq!(found(&[], &[("HOME", elsewhere.clone())], &[]), ["HOME"]);
            assert_eq!(found(&[], &[], &[("Home", &elsewhere)]), ["HOME"]);
            // The profile, as a program would read it.
            for value in [r"%USERPROFILE%", r"%HOMEDRIVE%%HOMEPATH%"] {
                let env = [("HOMEDRIVE", "C:"), ("HOMEPATH", r"\Users\new")];
                let value = Expandable(value.to_owned());
                assert_eq!(found(&env, &[("HOME", value)], &[]), [""; 0]);
            }
            // Stored as plain text the reference stays, and an unknown one too.
            for value in [
                Text("%USERPROFILE%".to_owned()),
                Expandable("%NOWHERE%".to_owned()),
                Expandable(r"C:\Users\new%".to_owned()),
            ] {
                assert_eq!(found(&[], &[("HOME", value)], &[]), ["HOME"]);
            }
            let path = Text(r"\Users\old".to_owned());
            assert_eq!(
                found(&[("HOMEDRIVE", "C:")], &[], &[("HOMEPATH", &path)]),
                ["HOMEDRIVE and HOMEPATH"]
            );
            let git = Text("x".to_owned());
            assert_eq!(
                found(&[], &[("GIT_CONFIG_GLOBAL", git)], &[]),
                ["GIT_CONFIG_GLOBAL"]
            );
            let broken = FakeStore {
                fail_read: true,
                ..FakeStore::default()
            };
            assert!(git_redirected(profile, &[], &broken, &[]).is_err());
        }

        #[test]
        fn what_cannot_be_read_or_is_kept_is_not_called_redirected() {
            let moved = [("HOME".to_owned(), r"D:\x".to_owned())];
            for (resolution, fail_read, expected) in [
                (None, true, None),
                (
                    Some(ConflictResolution::KeepDestination),
                    false,
                    Some(ItemResult::KeptDestination),
                ),
            ] {
                let home = tempfile::tempdir().expect("profile");
                let mut job = job(resolution);
                let list = files(&[(".gitconfig", "new")]);
                let mut keep = |_: Original<'_>| Ok(());
                let git = GitRestore {
                    profile: home.path(),
                    files: &list,
                    environment: &moved,
                    keep: &mut keep,
                };
                let mut store = FakeStore {
                    fail_read,
                    ..FakeStore::default()
                };
                let report = restore(
                    &mut job,
                    &package(),
                    &approval(),
                    &[],
                    Some(git),
                    &mut store,
                );
                let got = only(report).0;
                match expected {
                    Some(expected) => assert_eq!(got, expected),
                    None => assert!(matches!(got, ItemResult::ReadFailed(_)), "{got:?}"),
                }
                assert!(!home.path().join(".gitconfig").exists());
            }
        }

        #[test]
        fn a_home_that_this_job_restores_keeps_git_from_being_written() {
            let elsewhere = r"C:\Users\old";
            // Before Git's item in the plan, after it, and already written by an
            // interrupted run.
            for (home_first, resumed) in [(true, false), (false, false), (false, true)] {
                // Recorded before the interruption and not saved: not about to be.
                if resumed {
                    let home = tempfile::tempdir().expect("profile");
                    let mut job = job_with_home(home_first, true);
                    let list = files(&[(".gitconfig", "new")]);
                    let mut keep = |_: Original<'_>| Ok(());
                    let git = GitRestore {
                        profile: home.path(),
                        files: &list,
                        environment: &[],
                        keep: &mut keep,
                    };
                    let mut package = package();
                    package.manifest.items.push(id("var:home"));
                    resume_restore(
                        &mut job,
                        &package,
                        &approval(),
                        &[payload("HOME", Text(elsewhere.to_owned()))],
                        Some(git),
                        &mut FakeStore::default(),
                    )
                    .expect("ran");
                    assert!(home.path().join(".gitconfig").exists());
                }
                let home = tempfile::tempdir().expect("profile");
                let mut job = job_with_home(home_first, resumed);
                let list = files(&[(".gitconfig", "new")]);
                let mut keep = |_: Original<'_>| Ok(());
                let git = GitRestore {
                    profile: home.path(),
                    files: &list,
                    environment: &[],
                    keep: &mut keep,
                };
                let payloads = [payload("HOME", Text(elsewhere.to_owned()))];
                let mut package = package();
                package.manifest.items.push(id("var:home"));
                let saved = [("HOME", Text(elsewhere.to_owned()))];
                let mut store = FakeStore::with(if resumed { &saved } else { &[] });
                let restore = if resumed { resume_restore } else { restore };
                let report = restore(
                    &mut job,
                    &package,
                    &approval(),
                    &payloads,
                    Some(git),
                    &mut store,
                )
                .expect("ran");
                let item = report
                    .items
                    .iter()
                    .find(|i| i.item == Configuration::item_id())
                    .expect("reported");
                assert_eq!(item.result, ItemResult::Redirected(vec!["HOME"]));
                assert_eq!(item.outcome, Some(CompletionState::Failed));
                assert!(!home.path().join(".gitconfig").exists());
            }
        }

        #[test]
        fn verification_fails_files_git_would_not_read_from_there() {
            use crate::domain::value_objects::check_results::ItemVerification;
            use crate::migration::verification::verify;

            let home = tempfile::tempdir().expect("profile");
            let mut job = job(None);
            run(&mut job, home.path(), &[(".gitconfig", "new")])
                .0
                .expect("ran");
            let held = files(&[(".gitconfig", "new")]);
            let moved = [("XDG_CONFIG_HOME".to_owned(), r"D:\x".to_owned())];
            let git = Some((home.path(), held.as_slice(), &moved[..]));
            let found = verify(&job, &[], git, &FakeStore::default());
            assert_eq!(found.items[0].1, ItemVerification::Failed);
            let broken = FakeStore {
                fail_read: true,
                ..FakeStore::default()
            };
            let found = verify(&job, &[], git, &broken);
            assert_eq!(found.items[0].1, ItemVerification::Unverified);
        }

        #[test]
        fn without_its_files_the_item_waits() {
            let mut job = job(None);
            let report = restore(
                &mut job,
                &package(),
                &approval(),
                &[],
                None,
                &mut FakeStore::default(),
            );
            assert_eq!(
                only(report),
                (ItemResult::Waiting(MigrationMethod::FileBased), None)
            );
        }
    }
}
