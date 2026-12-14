//! A checkpoint: what a running or paused job had recorded at one moment, kept so
//! that it can be resumed after an interruption (`ARCHITECTURE.md` §11,
//! `SECURITY.md` §14). Only a job makes one, so a checkpoint built in memory is
//! intact; checking one read back from storage belongs with checkpoint storage.

use std::time::SystemTime;

use super::device::DeviceId;
use super::migration_item::ItemId;
use super::migration_job::JobId;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;

/// Why a checkpoint read back from storage is refused before it is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredCheckpointError {
    /// Only a running or paused job has a checkpoint; a stored state outside those
    /// was never written by one.
    NotARunningState(JobState),
    /// The outcome kind is one a job cannot record (`MigrationJob::record`), so a
    /// job never wrote it: the stored data was changed or was not written by a job.
    UnrecordableOutcome(ItemId),
    /// One item holds two outcomes; a job records at most one per item.
    DuplicateItem(ItemId),
}

impl std::fmt::Display for StoredCheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotARunningState(state) => {
                write!(
                    f,
                    "a checkpoint can hold only a running or paused state, not {state:?}"
                )
            }
            Self::UnrecordableOutcome(item) => {
                write!(
                    f,
                    "item {} holds an outcome a job cannot record",
                    item.as_str()
                )
            }
            Self::DuplicateItem(item) => {
                write!(f, "item {} holds two outcomes", item.as_str())
            }
        }
    }
}

impl std::error::Error for StoredCheckpointError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    job: JobId,
    destination: DeviceId,
    state: JobState,
    /// Outcomes recorded so far, in plan order.
    outcomes: Vec<(ItemId, CompletionState)>,
    taken_at: SystemTime,
}

impl Checkpoint {
    pub(super) fn new(
        job: JobId,
        destination: DeviceId,
        state: JobState,
        outcomes: Vec<(ItemId, CompletionState)>,
        taken_at: SystemTime,
    ) -> Self {
        Self {
            job,
            destination,
            state,
            outcomes,
            taken_at,
        }
    }

    /// Rebuilds a checkpoint read back from storage (`SECURITY.md` §14). Only the
    /// persistence store calls this, after its strict read: the state must be one a
    /// job that holds a checkpoint has, every outcome kind must be one a job can
    /// record (never Unsupported or Cancelled, `MigrationJob::record`), no item twice,
    /// and no empty item id. `recovery::checkpoint::validate` then checks the rebuilt
    /// checkpoint against the job it claims.
    pub(crate) fn from_stored(
        job: JobId,
        destination: DeviceId,
        state: JobState,
        outcomes: Vec<(ItemId, CompletionState)>,
        taken_at: SystemTime,
    ) -> Result<Self, StoredCheckpointError> {
        if !matches!(state, JobState::Running | JobState::Paused) {
            return Err(StoredCheckpointError::NotARunningState(state));
        }
        let mut seen = std::collections::HashSet::new();
        for (item, outcome) in &outcomes {
            if matches!(
                outcome,
                CompletionState::Unsupported | CompletionState::Cancelled
            ) {
                return Err(StoredCheckpointError::UnrecordableOutcome(item.clone()));
            }
            if !seen.insert(item) {
                return Err(StoredCheckpointError::DuplicateItem(item.clone()));
            }
        }
        Ok(Self {
            job,
            destination,
            state,
            outcomes,
            taken_at,
        })
    }

    pub fn job(&self) -> &JobId {
        &self.job
    }

    pub fn destination(&self) -> &DeviceId {
        &self.destination
    }

    /// Running or Paused.
    pub fn state(&self) -> JobState {
        self.state
    }

    pub fn outcomes(&self) -> &[(ItemId, CompletionState)] {
        &self.outcomes
    }

    pub fn taken_at(&self) -> SystemTime {
        self.taken_at
    }
}
