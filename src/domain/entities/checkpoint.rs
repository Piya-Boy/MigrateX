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
