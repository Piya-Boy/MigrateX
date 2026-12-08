//! A run of a ready migration plan: its lifecycle and per-item outcomes
//! (`SPEC.md` §13, §18; `ARCHITECTURE.md` §11).

use std::collections::HashMap;

use super::migration_item::ItemId;
use super::migration_plan::MigrationPlan;
use super::scan_snapshot::ScanSnapshot;
use crate::domain::errors::JobError;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct JobId(String);

impl JobId {
    /// Returns `None` for an empty or blank id.
    pub fn new(id: impl Into<String>) -> Option<Self> {
        let id = id.into();
        (!id.trim().is_empty()).then_some(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A migration job. It owns a copy of the plan, taken when the job is created, so the
/// plan cannot change under a running job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationJob {
    id: JobId,
    plan: MigrationPlan,
    state: JobState,
    outcomes: HashMap<ItemId, CompletionState>,
}

impl MigrationJob {
    /// Creates a pending job. Only a plan with no blockers against `snapshot`, the
    /// source's latest scan, can become a job.
    pub fn new(id: JobId, plan: MigrationPlan, snapshot: &ScanSnapshot) -> Result<Self, JobError> {
        let blockers = plan.blockers(snapshot);
        if !blockers.is_empty() {
            return Err(JobError::PlanNotReady(blockers));
        }
        Ok(Self {
            id,
            plan,
            state: JobState::Pending,
            outcomes: HashMap::new(),
        })
    }

    /// Moves the job to `next`. The success states are set only by [`MigrationJob::finish`],
    /// so a job cannot claim success without its item outcomes.
    pub fn advance(&mut self, next: JobState) -> Result<(), JobError> {
        if matches!(next, JobState::Completed | JobState::CompletedWithWarnings) {
            return Err(JobError::SuccessOnlyByFinish);
        }
        self.state = self.state.transition(next)?;
        Ok(())
    }

    /// Records how one item ended. Only while running, once per item, and only an
    /// outcome an item of a ready plan can have.
    pub fn record(&mut self, item: &ItemId, outcome: CompletionState) -> Result<(), JobError> {
        if self.state != JobState::Running {
            return Err(JobError::NotRunning(self.state));
        }
        if !self.plan.items.iter().any(|i| i.id() == item) {
            return Err(JobError::UnknownItem(item.clone()));
        }
        // A ready plan has no unsupported items; a cancelled job ends as a whole.
        if matches!(
            outcome,
            CompletionState::Unsupported | CompletionState::Cancelled
        ) {
            return Err(JobError::InvalidOutcome(outcome));
        }
        if self.outcomes.contains_key(item) {
            return Err(JobError::OutcomeAlreadyRecorded(item.clone()));
        }
        self.outcomes.insert(item.clone(), outcome);
        Ok(())
    }

    /// Ends a running job once every item has an outcome, with the overall state
    /// from [`summarize`].
    pub fn finish(&mut self) -> Result<JobState, JobError> {
        if self.state != JobState::Running {
            return Err(JobError::NotRunning(self.state));
        }
        let missing = self.plan.items.len() - self.outcomes.len();
        if missing > 0 {
            return Err(JobError::OutcomesMissing(missing));
        }
        self.state = summarize(self.outcomes.values().copied());
        Ok(self.state)
    }

    pub fn id(&self) -> &JobId {
        &self.id
    }

    pub fn plan(&self) -> &MigrationPlan {
        &self.plan
    }

    pub fn state(&self) -> JobState {
        self.state
    }

    pub fn outcome(&self, item: &ItemId) -> Option<CompletionState> {
        self.outcomes.get(item).copied()
    }
}

/// Overall state of a finished job, as in the mockup's `jobFinalStatus`
/// (`design/mockups/Main.dc.html`):
///
/// - Failed when items were attempted and all of them failed.
/// - Completed with Warnings when any item failed or has warnings.
/// - Completed otherwise. Items the user chose to skip do not count against it.
///
/// Partial success is never reported as full success (`SPEC.md` §18).
pub(crate) fn summarize(outcomes: impl IntoIterator<Item = CompletionState>) -> JobState {
    let (mut attempted, mut failed, mut not_full) = (0, 0, false);
    for outcome in outcomes {
        match outcome {
            CompletionState::Skipped => continue,
            CompletionState::Completed => {}
            CompletionState::Failed => {
                failed += 1;
                not_full = true;
            }
            _ => not_full = true,
        }
        attempted += 1;
    }
    if failed > 0 && failed == attempted {
        JobState::Failed
    } else if not_full {
        JobState::CompletedWithWarnings
    } else {
        JobState::Completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::{
        MethodChoice, MigrationItem, MigrationMethod, SupportLevel,
    };
    use CompletionState::*;

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("valid id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    /// Items are applications found on the source, keyed by `s`.
    fn item_id(s: &str) -> ItemId {
        ItemId::new(format!("app:{s}")).expect("valid id")
    }

    /// The source's snapshot, with every item of the fixtures found current.
    fn snapshot() -> ScanSnapshot {
        snapshot_of_apps("old-pc", &["a", "b"])
    }

    /// A ready plan with the given items, each set to copy files.
    fn plan(ids: &[&str]) -> MigrationPlan {
        let items = ids
            .iter()
            .map(|id| {
                let mut item = MigrationItem::new(
                    format!("app:{id}"),
                    *id,
                    SupportLevel::Full,
                    vec![MigrationMethod::FileBased],
                    None,
                    "",
                )
                .expect("valid item");
                item.choose(MethodChoice::Migrate(MigrationMethod::FileBased))
                    .expect("offered");
                item
            })
            .collect();
        MigrationPlan {
            source: device("old-pc", DeviceRole::Source),
            destination: device("new-pc", DeviceRole::Destination),
            items,
            dependencies: vec![],
            conflicts: vec![],
            include_secrets: false,
        }
    }

    fn running_job(ids: &[&str]) -> MigrationJob {
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan(ids),
            &snapshot(),
        )
        .expect("ready");
        job.advance(JobState::Preparing).expect("allowed");
        job.advance(JobState::Running).expect("allowed");
        job
    }

    #[test]
    fn plan_with_blockers_is_not_a_job() {
        let mut p = plan(&["a"]);
        p.items.clear();
        let err = MigrationJob::new(JobId::new("MX-1").expect("valid id"), p, &snapshot());
        assert!(matches!(err, Err(JobError::PlanNotReady(b)) if !b.is_empty()));
    }

    #[test]
    fn plan_not_ready_against_the_snapshot_is_not_a_job() {
        let gone = snapshot_of_apps("old-pc", &["b"]);
        let err = MigrationJob::new(JobId::new("MX-1").expect("valid id"), plan(&["a"]), &gone);
        assert_eq!(
            err,
            Err(JobError::PlanNotReady(vec![
                crate::domain::entities::migration_plan::PlanBlocker::NotInSnapshot(item_id("a"))
            ]))
        );
    }

    #[test]
    fn success_is_set_only_by_finish_after_all_outcomes() {
        let mut job = running_job(&["a", "b"]);
        for success in [JobState::Completed, JobState::CompletedWithWarnings] {
            assert_eq!(job.advance(success), Err(JobError::SuccessOnlyByFinish));
        }
        job.record(&item_id("a"), Completed).expect("running");
        assert_eq!(job.finish(), Err(JobError::OutcomesMissing(1)));
        job.record(&item_id("b"), Completed).expect("running");
        assert_eq!(job.finish(), Ok(JobState::Completed));
        assert_eq!(job.state(), JobState::Completed);
        assert_eq!(job.outcome(&item_id("b")), Some(Completed));
    }

    #[test]
    fn invalid_records_are_rejected() {
        let mut pending = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan(&["a"]),
            &snapshot(),
        )
        .expect("ready");
        assert_eq!(
            pending.record(&item_id("a"), Completed),
            Err(JobError::NotRunning(JobState::Pending))
        );

        let mut job = running_job(&["a"]);
        assert_eq!(
            job.record(&item_id("zzz"), Completed),
            Err(JobError::UnknownItem(item_id("zzz")))
        );
        for outcome in [Unsupported, Cancelled] {
            assert_eq!(
                job.record(&item_id("a"), outcome),
                Err(JobError::InvalidOutcome(outcome))
            );
        }
        job.record(&item_id("a"), Failed).expect("running");
        assert_eq!(
            job.record(&item_id("a"), Completed),
            Err(JobError::OutcomeAlreadyRecorded(item_id("a")))
        );
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        let mut job = running_job(&["a"]);
        job.advance(JobState::Cancelled).expect("allowed");
        assert!(matches!(
            job.advance(JobState::Running),
            Err(JobError::Transition(_))
        ));
        assert_eq!(job.finish(), Err(JobError::NotRunning(JobState::Cancelled)));
    }

    #[test]
    fn summary_never_reports_partial_success_as_full() {
        let cases: [(&[CompletionState], JobState); 7] = [
            (&[Completed, Completed], JobState::Completed),
            (&[Completed, Skipped], JobState::Completed),
            (&[Skipped], JobState::Completed),
            (
                &[Completed, CompletedWithWarnings],
                JobState::CompletedWithWarnings,
            ),
            (&[Completed, Failed], JobState::CompletedWithWarnings),
            (&[Failed, Skipped], JobState::Failed),
            (&[Failed, Failed], JobState::Failed),
        ];
        for (outcomes, expected) in cases {
            assert_eq!(
                summarize(outcomes.iter().copied()),
                expected,
                "{outcomes:?}"
            );
        }
    }
}
