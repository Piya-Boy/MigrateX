//! Domain error types.

use std::fmt;

use crate::domain::entities::conflict::ConflictResolution;
use crate::domain::entities::migration_item::{ItemId, MigrationMethod};
use crate::domain::entities::migration_plan::PlanBlocker;
use crate::domain::entities::plugin::{PluginPermission, ToolDependency};
use crate::domain::entities::transfer_session::{TransferMethod, TransferState};
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;

/// A job state change that `ARCHITECTURE.md` §11 does not allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobTransitionError {
    pub from: JobState,
    pub to: JobState,
}

impl fmt::Display for JobTransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "job cannot move from {:?} to {:?}", self.from, self.to)
    }
}

impl std::error::Error for JobTransitionError {}

/// A migration item that is inconsistent, or a method choice it cannot take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationItemError {
    BlankId,
    /// A supported item needs at least one method.
    NoMethods,
    /// An unsupported item cannot offer methods.
    UnsupportedWithMethods,
    /// The item does not offer this method.
    MethodNotAvailable(MigrationMethod),
    /// Unsupported items cannot be migrated or skipped; they are reported.
    Unsupported,
    /// An item MigrateX cannot fully migrate must say what is left out.
    MissingNote,
}

impl fmt::Display for MigrationItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankId => f.write_str("migration item id is blank"),
            Self::NoMethods => f.write_str("supported migration item has no methods"),
            Self::UnsupportedWithMethods => {
                f.write_str("unsupported migration item cannot have methods")
            }
            Self::MethodNotAvailable(m) => write!(f, "method {m:?} is not available for this item"),
            Self::Unsupported => f.write_str("migration item is unsupported"),
            Self::MissingNote => {
                f.write_str("migration item that is not fully supported has no note")
            }
        }
    }
}

impl std::error::Error for MigrationItemError {}

/// An invalid dependency, or a decision it cannot take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyError {
    BlankId,
    /// No migration item requires it.
    NotRequired,
    /// It is already on the destination, so there is nothing to decide.
    AlreadyPresent,
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BlankId => "dependency id is blank",
            Self::NotRequired => "dependency is not required by any migration item",
            Self::AlreadyPresent => "dependency is already present on the destination",
        })
    }
}

impl std::error::Error for DependencyError {}

/// An invalid conflict, or a resolution it does not offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictError {
    BlankId,
    NoOptions,
    NotOffered(ConflictResolution),
}

impl fmt::Display for ConflictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankId => f.write_str("conflict id is blank"),
            Self::NoOptions => f.write_str("conflict offers no resolution"),
            Self::NotOffered(r) => write!(f, "resolution {r:?} is not offered for this conflict"),
        }
    }
}

impl std::error::Error for ConflictError {}

/// A migration job operation that is not allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    /// Only a plan with no blockers can become a job.
    PlanNotReady(Vec<PlanBlocker>),
    Transition(JobTransitionError),
    /// Completed and Completed with Warnings come only from finishing the job.
    SuccessOnlyByFinish,
    NotRunning(JobState),
    UnknownItem(ItemId),
    InvalidOutcome(CompletionState),
    OutcomeAlreadyRecorded(ItemId),
    /// Items that have no outcome yet.
    OutcomesMissing(usize),
    /// Only a running or paused job has progress to keep in a checkpoint.
    NoCheckpoint(JobState),
    /// A stored job reports a start time, but a job in this state never ran.
    NotStarted(JobState),
    /// A stored job reports an end time, but its state is not terminal.
    NotEnded(JobState),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlanNotReady(b) => {
                write!(f, "migration plan is not ready ({} blockers)", b.len())
            }
            Self::Transition(e) => e.fmt(f),
            Self::SuccessOnlyByFinish => {
                f.write_str("a job reaches a success state only by finishing")
            }
            Self::NotRunning(s) => write!(f, "job is {s:?}, not running"),
            Self::UnknownItem(i) => write!(f, "item {i:?} is not in this job"),
            Self::InvalidOutcome(o) => write!(f, "{o:?} is not a valid item outcome in a job"),
            Self::OutcomeAlreadyRecorded(i) => write!(f, "item {i:?} already has an outcome"),
            Self::OutcomesMissing(n) => write!(f, "{n} items have no outcome yet"),
            Self::NoCheckpoint(s) => {
                write!(
                    f,
                    "job is {s:?}; only a running or paused job has a checkpoint"
                )
            }
            Self::NotStarted(s) => {
                write!(f, "job is {s:?}; a job in this state has not started")
            }
            Self::NotEnded(s) => {
                write!(f, "job is {s:?}; a job in this state has not ended")
            }
        }
    }
}

impl std::error::Error for JobError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transition(e) => Some(e),
            _ => None,
        }
    }
}

impl From<JobTransitionError> for JobError {
    fn from(e: JobTransitionError) -> Self {
        Self::Transition(e)
    }
}

/// Why a path cannot be used inside a migration package (`SECURITY.md` §8.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryPathError {
    Empty,
    Absolute,
    /// `a//b` or a trailing `/`.
    EmptyComponent,
    /// `.` or `..`.
    DotComponent,
    Backslash,
    /// A drive letter or an alternate data stream.
    Colon,
    ControlCharacter,
    TrailingDotOrSpace,
    /// One of `< > " | ? *`.
    ReservedCharacter,
    /// A Windows device name such as `CON` or `COM1`.
    ReservedName,
}

impl fmt::Display for EntryPathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "package path is empty",
            Self::Absolute => "package path is absolute",
            Self::EmptyComponent => "package path has an empty component",
            Self::DotComponent => "package path has a . or .. component",
            Self::Backslash => "package path contains a backslash",
            Self::Colon => "package path contains a colon",
            Self::ControlCharacter => "package path contains a control character",
            Self::TrailingDotOrSpace => "package path component ends with a dot or space",
            Self::ReservedCharacter => "package path contains a reserved character",
            Self::ReservedName => "package path uses a reserved device name",
        })
    }
}

impl std::error::Error for EntryPathError {}

/// An invalid plugin, or a permission change it does not allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginError {
    BlankId,
    /// The id is not safe as a storage folder name (`Plugin::new`).
    UnsafeId,
    BlankVersion,
    /// The version is longer than `plugin::MAX_VERSION_LEN` bytes.
    VersionTooLong,
    /// The plugin already has this version.
    SameVersion,
    /// The plugin is pinned to its version; unpin it to update.
    Pinned,
    /// A rollback goes only to a version installed before.
    NotInHistory(String),
    /// The same permission is declared twice.
    DuplicatePermission(PluginPermission),
    /// The same tool is declared twice.
    DuplicateDependency(ToolDependency),
    /// The plugin does not declare this permission, so it cannot be granted or revoked.
    NotDeclared(PluginPermission),
    /// Enabling needs every declared permission granted; these are not.
    PermissionsNotGranted(Vec<PluginPermission>),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankId => f.write_str("plugin id is blank"),
            Self::UnsafeId => f.write_str(
                "plugin id must be lowercase letters, digits, '-', '_' or '.', and not a device name",
            ),
            Self::BlankVersion => f.write_str("plugin version is blank"),
            Self::VersionTooLong => f.write_str("plugin version is too long"),
            Self::SameVersion => f.write_str("the plugin already has this version"),
            Self::Pinned => f.write_str("the plugin is pinned to its version; unpin it to update"),
            Self::NotInHistory(v) => write!(f, "version {v:?} was not installed before"),
            Self::DuplicateDependency(t) => {
                write!(f, "tool {:?} is declared twice", t.as_str())
            }
            Self::DuplicatePermission(p) => write!(f, "permission {:?} is declared twice", p.scope),
            Self::NotDeclared(p) => write!(f, "plugin does not declare permission {:?}", p.scope),
            Self::PermissionsNotGranted(p) => {
                write!(f, "{} declared permissions are not granted", p.len())
            }
        }
    }
}

impl std::error::Error for PluginError {}

/// A migration report that cannot be built from the given data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportError {
    /// An item passed as unsupported has a migration method.
    NotUnsupported(ItemId),
    /// The transfer belongs to another job.
    OtherJob(String),
    /// A restore result names an item the job did not plan.
    NotInPlan(ItemId),
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUnsupported(i) => write!(f, "item {i:?} is not unsupported"),
            Self::OtherJob(t) => write!(f, "transfer {t:?} belongs to another job"),
            Self::NotInPlan(i) => write!(f, "item {i:?} is not in the job's plan"),
        }
    }
}

impl std::error::Error for ReportError {}

/// Why a scan finding cannot be used yet (`SPEC.md` §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshnessBlocker {
    /// The source changed after the snapshot. Rescan first.
    Stale,
    /// Kept from an earlier scan; the user must approve using it.
    NeedsApproval,
}

impl fmt::Display for FreshnessBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stale => "scan finding is stale; rescan the source",
            Self::NeedsApproval => "scan finding is unverified; it needs your approval",
        })
    }
}

impl std::error::Error for FreshnessBlocker {}

/// Why the user cannot approve using a scan finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalError {
    /// No finding in the snapshot has this id.
    UnknownItem,
    /// Only unverified findings need or accept approval. Stale ones must be rescanned.
    NotUnverified,
}

impl fmt::Display for ApprovalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownItem => "no scan finding has this id",
            Self::NotUnverified => "only an unverified scan finding can be approved",
        })
    }
}

impl std::error::Error for ApprovalError {}

/// A package operation that is not allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageError {
    /// A validation that did not run cannot be recorded.
    ValidationNotRun,
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ValidationNotRun => f.write_str("package validation did not run"),
        }
    }
}

impl std::error::Error for PackageError {}

/// A transfer that cannot start, or a step it cannot take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferError {
    /// A network transfer without an authenticated, encrypted channel.
    InsecureChannel(TransferMethod),
    /// The step is not allowed in this state.
    WrongState(TransferState),
    /// More bytes than the transfer declared.
    MoreThanDeclared,
    Incomplete {
        transferred: u64,
        total: u64,
    },
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsecureChannel(m) => {
                write!(
                    f,
                    "{m:?} transfer needs an authenticated, encrypted channel"
                )
            }
            Self::WrongState(s) => write!(f, "transfer step not allowed while {s:?}"),
            Self::MoreThanDeclared => f.write_str("more bytes received than the transfer declared"),
            Self::Incomplete { transferred, total } => {
                write!(f, "transfer incomplete: {transferred} of {total} bytes")
            }
        }
    }
}

impl std::error::Error for TransferError {}
