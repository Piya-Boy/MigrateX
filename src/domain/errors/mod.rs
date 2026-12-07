//! Domain error types.

use std::fmt;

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
