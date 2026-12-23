//! A run of a ready migration plan: its lifecycle and per-item outcomes
//! (`SPEC.md` §13, §18; `ARCHITECTURE.md` §11).

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use super::checkpoint::Checkpoint;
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
    /// When the job first started running. A resume does not change it.
    started_at: Option<SystemTime>,
    /// When the job reached a final state.
    ended_at: Option<SystemTime>,
    /// The full path of the package folder this job owns.
    package: Option<String>,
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
            started_at: None,
            ended_at: None,
            package: None,
        })
    }

    /// Moves the job to `next`. The success states are set only by [`MigrationJob::finish`],
    /// so a job cannot claim success without its item outcomes.
    pub fn advance(&mut self, next: JobState, at: SystemTime) -> Result<(), JobError> {
        if matches!(next, JobState::Completed | JobState::CompletedWithWarnings) {
            return Err(JobError::SuccessOnlyByFinish);
        }
        self.state = self.state.transition(next)?;
        self.stamp(at);
        Ok(())
    }

    /// Records `at`, the time of the transition just made: the first start, or the
    /// end. The time is the caller's clock, stored as given; a clock that moved back
    /// never stops a transition.
    fn stamp(&mut self, at: SystemTime) {
        if self.state == JobState::Running && self.started_at.is_none() {
            self.started_at = Some(at);
        }
        if self.state.is_terminal() {
            self.ended_at = Some(at);
        }
    }

    /// Records how one item ended. Once per item, and only an outcome an item of a
    /// ready plan can have. While running, or after a pause, cancel or failure: work
    /// may still finish an item it had begun, and that item really changed, so its
    /// outcome is kept, never dropped (`SPEC.md` §18). A job that never ran, or has
    /// finished, takes none.
    pub fn record(&mut self, item: &ItemId, outcome: CompletionState) -> Result<(), JobError> {
        if !matches!(
            self.state,
            JobState::Running | JobState::Paused | JobState::Cancelled | JobState::Failed
        ) {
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
    pub fn finish(&mut self, at: SystemTime) -> Result<JobState, JobError> {
        if self.state != JobState::Running {
            return Err(JobError::NotRunning(self.state));
        }
        let missing = self.plan.items.len() - self.outcomes.len();
        if missing > 0 {
            return Err(JobError::OutcomesMissing(missing));
        }
        self.state = summarize(self.outcomes.values().copied());
        self.stamp(at);
        Ok(self.state)
    }

    /// The job's progress now, kept for resuming after an interruption. Only a running
    /// or paused job has one.
    pub fn checkpoint(&self, at: SystemTime) -> Result<Checkpoint, JobError> {
        if !matches!(self.state, JobState::Running | JobState::Paused) {
            return Err(JobError::NoCheckpoint(self.state));
        }
        let outcomes = self
            .plan
            .items
            .iter()
            .filter_map(|i| Some((i.id().clone(), self.outcome(i.id())?)))
            .collect();
        Ok(Checkpoint::new(
            self.id.clone(),
            self.plan.destination.id.clone(),
            self.state,
            outcomes,
            at,
        ))
    }

    /// Rebuilds a job read back from storage (`SECURITY.md` §14). Only the
    /// persistence store calls this. The stored parts are checked the way a live
    /// job would have kept them: every outcome is for an item of the plan, each
    /// item once, and every outcome kind is one a job can record (never
    /// Unsupported or Cancelled, `MigrationJob::record`). A start time without a
    /// state that ran is refused, and a terminal end time without a terminal state.
    /// The state is taken as stored; whether the job may still resume is checked
    /// later, against the devices as they are then, and only with the user's
    /// approval (`recovery::checkpoint::validate`).
    pub(crate) fn from_stored(
        id: JobId,
        plan: MigrationPlan,
        state: JobState,
        outcomes: Vec<(ItemId, CompletionState)>,
        started_at: Option<SystemTime>,
        ended_at: Option<SystemTime>,
    ) -> Result<Self, JobError> {
        let mut recorded = HashMap::new();
        for (item, outcome) in outcomes {
            if !plan.items.iter().any(|i| i.id() == &item) {
                return Err(JobError::UnknownItem(item));
            }
            if matches!(
                outcome,
                CompletionState::Unsupported | CompletionState::Cancelled
            ) {
                return Err(JobError::InvalidOutcome(outcome));
            }
            if recorded.insert(item.clone(), outcome).is_some() {
                return Err(JobError::OutcomeAlreadyRecorded(item));
            }
        }
        if started_at.is_some() && state == JobState::Pending {
            return Err(JobError::NotStarted(state));
        }
        if ended_at.is_some() && !state.is_terminal() {
            return Err(JobError::NotEnded(state));
        }
        Ok(Self {
            id,
            plan,
            state,
            outcomes: recorded,
            started_at,
            ended_at,
            package: None,
        })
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

    /// Where this job's package is. It may no longer be there.
    pub fn package(&self) -> Option<&str> {
        self.package.as_deref()
    }

    /// Records the package folder this job owns. Only a full path is taken, since a
    /// stored job with any other does not load: `false` leaves the job as it was. A
    /// retry is a new job and starts with none.
    #[must_use]
    pub fn keep_package(&mut self, location: &str) -> bool {
        let full = Path::new(location).is_absolute();
        if full {
            self.package = Some(location.to_owned());
        }
        full
    }

    pub fn started_at(&self) -> Option<SystemTime> {
        self.started_at
    }

    pub fn ended_at(&self) -> Option<SystemTime> {
        self.ended_at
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
pub(crate) mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::{
        MethodChoice, MigrationItem, MigrationMethod, SupportLevel,
    };
    use CompletionState::*;
    use std::time::{Duration, UNIX_EPOCH};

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
    pub(crate) fn item_id(s: &str) -> ItemId {
        ItemId::new(format!("app:{s}")).expect("valid id")
    }

    /// The source's snapshot, with every item of the fixtures found current.
    pub(crate) fn snapshot() -> ScanSnapshot {
        snapshot_of_apps("old-pc", &["a", "b"])
    }

    /// A ready plan with the given items, each set to copy files.
    pub(crate) fn plan(ids: &[&str]) -> MigrationPlan {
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
            backup: Default::default(),
        }
    }

    pub(crate) fn running_job(ids: &[&str]) -> MigrationJob {
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan(ids),
            &snapshot(),
        )
        .expect("ready");
        job.advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
        job
    }

    #[test]
    fn a_checkpoint_keeps_the_progress_in_plan_order() {
        let mut job = running_job(&["a", "b"]);
        job.record(&item_id("b"), Failed).expect("recorded");
        let at = UNIX_EPOCH + Duration::from_secs(9);
        let checkpoint = job.checkpoint(at).expect("running");
        assert_eq!(checkpoint.job(), job.id());
        assert_eq!(checkpoint.destination().as_str(), "new-pc");
        assert_eq!(checkpoint.state(), JobState::Running);
        assert_eq!(checkpoint.outcomes(), [(item_id("b"), Failed)]);
        assert_eq!(checkpoint.taken_at(), at);
        job.record(&item_id("a"), Completed).expect("recorded");
        job.advance(JobState::Paused, at).expect("allowed");
        let checkpoint = job.checkpoint(at).expect("paused");
        assert_eq!(checkpoint.state(), JobState::Paused);
        assert_eq!(
            checkpoint.outcomes(),
            [(item_id("a"), Completed), (item_id("b"), Failed)]
        );
    }

    #[test]
    fn only_a_running_or_paused_job_has_a_checkpoint() {
        let job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan(&["a"]),
            &snapshot(),
        )
        .expect("ready");
        assert_eq!(
            job.checkpoint(UNIX_EPOCH),
            Err(JobError::NoCheckpoint(JobState::Pending))
        );
        let mut job = running_job(&["a"]);
        job.record(&item_id("a"), Completed).expect("recorded");
        job.finish(UNIX_EPOCH).expect("finished");
        assert_eq!(
            job.checkpoint(UNIX_EPOCH),
            Err(JobError::NoCheckpoint(JobState::Completed))
        );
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
            assert_eq!(
                job.advance(success, UNIX_EPOCH),
                Err(JobError::SuccessOnlyByFinish)
            );
        }
        job.record(&item_id("a"), Completed).expect("running");
        assert_eq!(job.finish(UNIX_EPOCH), Err(JobError::OutcomesMissing(1)));
        job.record(&item_id("b"), Completed).expect("running");
        assert_eq!(job.finish(UNIX_EPOCH), Ok(JobState::Completed));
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

    fn at(secs: u64) -> std::time::SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn the_first_start_and_the_end_are_recorded() {
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan(&["a"]),
            &snapshot(),
        )
        .expect("ready");
        job.advance(JobState::Preparing, at(5)).expect("allowed");
        assert_eq!((job.started_at(), job.ended_at()), (None, None));
        job.advance(JobState::Running, at(10)).expect("allowed");
        job.advance(JobState::Paused, at(20)).expect("allowed");
        job.advance(JobState::Running, at(30)).expect("allowed");
        assert_eq!(
            job.started_at(),
            Some(at(10)),
            "a resume keeps the first start"
        );
        assert_eq!(job.ended_at(), None, "a pause is not an end");
        job.record(
            &ItemId::new("app:a").expect("valid id"),
            CompletionState::Completed,
        )
        .expect("running");
        job.finish(at(40)).expect("all recorded");
        assert_eq!(
            (job.started_at(), job.ended_at()),
            (Some(at(10)), Some(at(40)))
        );
    }

    #[test]
    fn a_cancel_or_failure_is_an_end() {
        let mut cancelled = running_job(&["a"]);
        cancelled
            .advance(JobState::Cancelled, at(7))
            .expect("allowed");
        assert_eq!(cancelled.ended_at(), Some(at(7)));
        let mut failed = running_job(&["a"]);
        failed.advance(JobState::Failed, at(8)).expect("allowed");
        assert_eq!(failed.ended_at(), Some(at(8)));

        // A job cancelled before it ran has an end but no start.
        let mut queued = MigrationJob::new(
            JobId::new("MX-2").expect("valid id"),
            plan(&["a"]),
            &snapshot(),
        )
        .expect("ready");
        queued.advance(JobState::Cancelled, at(3)).expect("allowed");
        assert_eq!(
            (queued.started_at(), queued.ended_at()),
            (None, Some(at(3)))
        );
    }

    #[test]
    fn a_clock_that_moved_back_never_blocks_a_transition() {
        let mut job = running_job(&["a"]);
        job.advance(JobState::Paused, at(100)).expect("allowed");
        job.advance(JobState::Running, at(50)).expect("allowed");
        job.advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("allowed");
        assert_eq!(job.ended_at(), Some(UNIX_EPOCH));
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        let mut job = running_job(&["a", "b"]);
        job.record(&item_id("b"), Completed).expect("recorded");
        job.finish(UNIX_EPOCH).expect_err("a has no outcome");
        job.advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("allowed");
        job.record(&item_id("a"), Completed)
            .expect("an item finished after the cancel is kept");
        assert_eq!(job.outcome(&item_id("a")), Some(Completed));
        assert!(matches!(
            job.advance(JobState::Running, UNIX_EPOCH),
            Err(JobError::Transition(_))
        ));
        assert_eq!(
            job.finish(UNIX_EPOCH),
            Err(JobError::NotRunning(JobState::Cancelled))
        );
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

    #[test]
    fn a_stored_job_rebuilds_with_its_parts() {
        let mut job = running_job(&["a", "b"]);
        job.record(&item_id("b"), Failed).expect("recorded");
        job.record(&item_id("a"), Completed).expect("recorded");
        job.finish(at(9)).expect("finished");
        let rebuilt = MigrationJob::from_stored(
            job.id().clone(),
            job.plan().clone(),
            job.state(),
            vec![(item_id("b"), Failed), (item_id("a"), Completed)],
            job.started_at(),
            job.ended_at(),
        )
        .expect("consistent");
        assert_eq!(rebuilt, job);
    }

    #[test]
    fn inconsistent_stored_jobs_are_refused() {
        let plan = plan(&["a", "b"]);
        let id = JobId::new("MX-1").expect("valid id");
        let good = |outcomes: Vec<(ItemId, CompletionState)>| {
            MigrationJob::from_stored(
                id.clone(),
                plan.clone(),
                JobState::Paused,
                outcomes,
                Some(at(5)),
                None,
            )
        };
        // An outcome for an item outside the plan.
        assert_eq!(
            good(vec![(item_id("zzz"), Completed)]),
            Err(JobError::UnknownItem(item_id("zzz")))
        );
        // An outcome kind a job cannot record.
        for outcome in [Unsupported, Cancelled] {
            assert_eq!(
                good(vec![(item_id("a"), outcome)]),
                Err(JobError::InvalidOutcome(outcome))
            );
        }
        // One item twice.
        assert_eq!(
            good(vec![(item_id("a"), Completed), (item_id("a"), Failed)]),
            Err(JobError::OutcomeAlreadyRecorded(item_id("a")))
        );
        // A start time on a state that never ran, and an end on a live state.
        assert_eq!(
            MigrationJob::from_stored(
                id.clone(),
                plan.clone(),
                JobState::Pending,
                vec![],
                Some(at(5)),
                None,
            ),
            Err(JobError::NotStarted(JobState::Pending))
        );
        assert_eq!(
            MigrationJob::from_stored(
                id.clone(),
                plan,
                JobState::Paused,
                vec![],
                None,
                Some(at(5)),
            ),
            Err(JobError::NotEnded(JobState::Paused))
        );
    }
}
