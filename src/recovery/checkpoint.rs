//! Recovery validation (`SECURITY.md` §14, `ARCHITECTURE.md` §11): a checkpoint's
//! existence does not prove that it fits. A checkpoint is checked against the job it
//! claims and against the destination as it is now, and every problem is reported at
//! once. Only [`validate`] makes a [`VerifiedCheckpoint`].

use crate::domain::entities::checkpoint::Checkpoint;
use crate::domain::entities::device::{DestinationBlocker, Device};
use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::value_objects::completion_state::CompletionState;

/// Why a checkpoint cannot be used to resume a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryProblem {
    /// The checkpoint belongs to another job.
    OtherJob,
    /// The checkpoint was taken for another destination than the job's.
    OtherDestination,
    /// The device given as the destination is not the job's destination.
    NotTheDestination,
    /// The destination cannot receive the job now.
    DestinationNotReady(Vec<DestinationBlocker>),
    /// An outcome for an item the job's plan does not have.
    UnknownItem(ItemId),
    /// The checkpoint disagrees with an outcome the job already holds. The job's own
    /// result is kept (`SECURITY.md` §14: preserve original migration results).
    Contradicts {
        item: ItemId,
        recorded: CompletionState,
        checkpoint: CompletionState,
    },
}

/// A checkpoint that fits its job and destination.
#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedCheckpoint(Checkpoint);

impl VerifiedCheckpoint {
    pub fn checkpoint(&self) -> &Checkpoint {
        &self.0
    }
}

/// Checks `checkpoint` against `job` and `destination`, the job's destination as it is
/// now. A job may hold more outcomes than its checkpoint: it went on after it.
pub fn validate(
    checkpoint: Checkpoint,
    job: &MigrationJob,
    destination: &Device,
) -> Result<VerifiedCheckpoint, Vec<RecoveryProblem>> {
    let mut problems = Vec::new();
    let plan = job.plan();
    if checkpoint.job() != job.id() {
        problems.push(RecoveryProblem::OtherJob);
    }
    if *checkpoint.destination() != plan.destination.id {
        problems.push(RecoveryProblem::OtherDestination);
    }
    if destination.id != plan.destination.id {
        problems.push(RecoveryProblem::NotTheDestination);
    }
    let blockers = destination.destination_blockers();
    if !blockers.is_empty() {
        problems.push(RecoveryProblem::DestinationNotReady(blockers));
    }
    for (item, outcome) in checkpoint.outcomes() {
        if !plan.items.iter().any(|i| i.id() == item) {
            problems.push(RecoveryProblem::UnknownItem(item.clone()));
        } else if let Some(recorded) = job.outcome(item).filter(|r| r != outcome) {
            problems.push(RecoveryProblem::Contradicts {
                item: item.clone(),
                recorded,
                checkpoint: *outcome,
            });
        }
    }
    if problems.is_empty() {
        Ok(VerifiedCheckpoint(checkpoint))
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::{ConnectionStatus, TrustState};
    use crate::domain::entities::migration_job::JobId;
    use crate::domain::entities::migration_job::tests::{plan, running_job, snapshot};
    use crate::domain::value_objects::completion_state::CompletionState::*;
    use crate::domain::value_objects::job_state::JobState;
    use std::time::UNIX_EPOCH;

    fn item(s: &str) -> ItemId {
        ItemId::new(format!("app:{s}")).expect("valid id")
    }

    fn job_with(id: &str, ids: &[&str]) -> MigrationJob {
        let mut job =
            MigrationJob::new(JobId::new(id).expect("id"), plan(ids), &snapshot()).expect("ready");
        job.advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
        job
    }

    fn destination(job: &MigrationJob) -> Device {
        job.plan().destination.clone()
    }

    #[test]
    fn a_fitting_checkpoint_is_verified() {
        let mut job = running_job(&["a", "b"]);
        job.record(&item("a"), Completed).expect("recorded");
        let checkpoint = job.checkpoint(UNIX_EPOCH).expect("running");
        // The job went on after the checkpoint.
        job.record(&item("b"), Failed).expect("recorded");
        let verified = validate(checkpoint.clone(), &job, &destination(&job)).expect("fits");
        assert_eq!(verified.checkpoint(), &checkpoint);
    }

    #[test]
    fn a_checkpoint_of_another_job_or_destination_is_refused() {
        let other = job_with("MX-2", &["a"]);
        let job = running_job(&["a"]);
        let checkpoint = other.checkpoint(UNIX_EPOCH).expect("running");
        assert_eq!(
            validate(checkpoint, &job, &destination(&job)),
            Err(vec![RecoveryProblem::OtherJob])
        );

        let mut moved = plan(&["a"]);
        moved.destination.id =
            crate::domain::entities::device::DeviceId::new("third-pc").expect("id");
        let elsewhere = {
            let mut j = MigrationJob::new(JobId::new("MX-1").expect("id"), moved, &snapshot())
                .expect("ready");
            j.advance(JobState::Preparing, UNIX_EPOCH).expect("allowed");
            j.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
            j
        };
        let checkpoint = elsewhere.checkpoint(UNIX_EPOCH).expect("running");
        assert_eq!(
            validate(checkpoint.clone(), &job, &destination(&job)),
            Err(vec![RecoveryProblem::OtherDestination])
        );
        assert_eq!(
            validate(checkpoint, &job, &destination(&elsewhere)),
            Err(vec![
                RecoveryProblem::OtherDestination,
                RecoveryProblem::NotTheDestination
            ])
        );
    }

    #[test]
    fn the_destination_is_checked_as_it_is_now() {
        let job = running_job(&["a"]);
        let checkpoint = job.checkpoint(UNIX_EPOCH).expect("running");
        let mut gone = destination(&job);
        gone.status = ConnectionStatus::Offline;
        gone.trust = TrustState::Untrusted;
        assert_eq!(
            validate(checkpoint, &job, &gone),
            Err(vec![RecoveryProblem::DestinationNotReady(vec![
                DestinationBlocker::Offline,
                DestinationBlocker::NotTrusted
            ])])
        );
    }

    #[test]
    fn outcomes_must_fit_the_plan_and_the_job_results() {
        let mut wider = running_job(&["a", "b"]);
        wider.record(&item("a"), Failed).expect("recorded");
        wider.record(&item("b"), Completed).expect("recorded");
        let checkpoint = wider.checkpoint(UNIX_EPOCH).expect("running");
        let mut job = running_job(&["a"]);
        job.record(&item("a"), Completed).expect("recorded");
        assert_eq!(
            validate(checkpoint, &job, &destination(&job)),
            Err(vec![
                RecoveryProblem::Contradicts {
                    item: item("a"),
                    recorded: Completed,
                    checkpoint: Failed,
                },
                RecoveryProblem::UnknownItem(item("b")),
            ])
        );
    }
}
