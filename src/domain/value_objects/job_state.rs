//! Migration job lifecycle (`ARCHITECTURE.md` §11, ADR 0002).

use super::completion_state::CompletionState;
use crate::domain::errors::JobTransitionError;

/// State of a migration job. Transitions are explicit: see [`JobState::can_transition_to`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobState {
    Pending,
    Preparing,
    Running,
    Paused,
    Completed,
    CompletedWithWarnings,
    Failed,
    Cancelled,
}

impl JobState {
    pub const ALL: [JobState; 8] = [
        JobState::Pending,
        JobState::Preparing,
        JobState::Running,
        JobState::Paused,
        JobState::Completed,
        JobState::CompletedWithWarnings,
        JobState::Failed,
        JobState::Cancelled,
    ];

    /// Whether `self -> next` is an allowed transition.
    ///
    /// Terminal states have no outgoing transitions: a retry is a separate job
    /// (`SPEC.md` §13).
    pub const fn can_transition_to(self, next: JobState) -> bool {
        use JobState::*;
        matches!(
            (self, next),
            (Pending, Preparing | Cancelled)
                | (Preparing, Running | Failed | Cancelled)
                | (
                    Running,
                    Paused | Completed | CompletedWithWarnings | Failed | Cancelled
                )
                | (Paused, Running | Cancelled)
        )
    }

    /// Moves to `next`, or reports why the transition is not allowed.
    pub fn transition(self, next: JobState) -> Result<JobState, JobTransitionError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(JobTransitionError {
                from: self,
                to: next,
            })
        }
    }

    /// The job's final outcome, or `None` while it can still change.
    pub const fn completion(self) -> Option<CompletionState> {
        match self {
            JobState::Completed => Some(CompletionState::Completed),
            JobState::CompletedWithWarnings => Some(CompletionState::CompletedWithWarnings),
            JobState::Failed => Some(CompletionState::Failed),
            JobState::Cancelled => Some(CompletionState::Cancelled),
            JobState::Pending | JobState::Preparing | JobState::Running | JobState::Paused => None,
        }
    }

    pub const fn is_terminal(self) -> bool {
        self.completion().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::JobState::*;
    use super::*;

    /// Every allowed transition, and no others.
    const ALLOWED: &[(JobState, JobState)] = &[
        (Pending, Preparing),
        (Pending, Cancelled),
        (Preparing, Running),
        (Preparing, Failed),
        (Preparing, Cancelled),
        (Running, Paused),
        (Running, Completed),
        (Running, CompletedWithWarnings),
        (Running, Failed),
        (Running, Cancelled),
        (Paused, Running),
        (Paused, Cancelled),
    ];

    #[test]
    fn transition_table_is_exact() {
        for from in JobState::ALL {
            for to in JobState::ALL {
                let expected = ALLOWED.contains(&(from, to));
                assert_eq!(from.can_transition_to(to), expected, "{from:?} -> {to:?}");
                assert_eq!(from.transition(to).is_ok(), expected, "{from:?} -> {to:?}");
            }
        }
    }

    #[test]
    fn rejected_transition_names_both_states() {
        let err = Completed.transition(Running).expect_err("terminal state");
        assert_eq!(
            err,
            JobTransitionError {
                from: Completed,
                to: Running
            }
        );
        assert_eq!(err.to_string(), "job cannot move from Completed to Running");
    }

    #[test]
    fn terminal_states_map_to_completion_states() {
        let terminal: Vec<_> = JobState::ALL
            .into_iter()
            .filter(|s| s.is_terminal())
            .collect();
        assert_eq!(
            terminal,
            [Completed, CompletedWithWarnings, Failed, Cancelled]
        );
        assert_eq!(
            CompletedWithWarnings.completion(),
            Some(CompletionState::CompletedWithWarnings)
        );
        for state in terminal {
            assert!(
                JobState::ALL
                    .iter()
                    .all(|next| !state.can_transition_to(*next))
            );
        }
    }

    #[test]
    fn happy_path_with_pause() {
        let end = [Preparing, Running, Paused, Running, Completed]
            .into_iter()
            .try_fold(Pending, JobState::transition);
        assert_eq!(end, Ok(Completed));
    }
}
