//! The job queue (`SPEC.md` §13, `ARCHITECTURE.md` §11): every migration job on this
//! PC, the order queued jobs will run in, and how many may run at once.
//!
//! The queue owns the jobs and is the only way to move them between states, so the
//! parallel limit cannot be bypassed. A preparing or running job takes a slot; a
//! paused one does not, as on the approved Job Center ("Pause or finish a running job,
//! or raise the limit"). Nothing here runs a job or persists anything.

use std::fmt;
use std::time::SystemTime;

use crate::domain::entities::device::{DestinationBlocker, Device};
use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::migration_job::{JobId, MigrationJob};
use crate::domain::entities::scan_snapshot::ScanSnapshot;
use crate::domain::errors::JobError;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;

/// How many jobs may prepare or run at once: 1 to 3, the approved Job Center's choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParallelLimit(usize);

impl ParallelLimit {
    pub const MAX: usize = 3;

    pub fn new(limit: usize) -> Option<Self> {
        (1..=Self::MAX).contains(&limit).then_some(Self(limit))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Earlier,
    Later,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueError {
    UnknownJob(JobId),
    DuplicateJob(JobId),
    /// Only a new (pending) job can be queued.
    NotNew(JobId),
    /// The job is not waiting in the queue.
    NotQueued(JobId),
    /// Every slot is taken by a preparing or running job, or a worker still stopping.
    LimitReached(ParallelLimit),
    /// The job's worker has not stopped yet; running it again, or retrying it, would
    /// overlap that worker.
    StillStopping(JobId),
    /// The job is not in the state the operation needs: running needs a prepared
    /// job, resuming a paused one.
    WrongState(JobId, JobState),
    /// Only a failed job can be retried.
    NotRetryable(JobId, JobState),
    /// A retry names other devices than the failed job. A retry on another
    /// destination needs a new plan and compatibility check, not this retry.
    OtherDevices(JobId),
    /// A start, run or resume named another destination than the job's.
    OtherDestination(JobId),
    /// The job's destination cannot receive it now (`SECURITY.md` §14: revalidate
    /// the destination before resuming).
    DestinationNotReady(JobId, Vec<DestinationBlocker>),
    Job(JobId, JobError),
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownJob(id) => write!(f, "there is no job {}", id.as_str()),
            Self::DuplicateJob(id) => write!(f, "job {} already exists", id.as_str()),
            Self::NotNew(id) => write!(f, "job {} has already started", id.as_str()),
            Self::NotQueued(id) => write!(f, "job {} is not in the queue", id.as_str()),
            Self::LimitReached(limit) => write!(
                f,
                "the parallel limit ({}) is reached: pause or finish a running job, or raise the limit",
                limit.get()
            ),
            Self::NotRetryable(id, state) => {
                write!(
                    f,
                    "job {} is {state:?}; only a failed job can be retried",
                    id.as_str()
                )
            }
            Self::WrongState(id, state) => {
                write!(
                    f,
                    "job {} is {state:?}, which this action does not apply to",
                    id.as_str()
                )
            }
            Self::OtherDevices(id) => write!(
                f,
                "a retry of job {} must use its source and destination",
                id.as_str()
            ),
            Self::OtherDestination(id) => {
                write!(f, "job {} runs only on its own destination", id.as_str())
            }
            Self::StillStopping(id) => {
                write!(
                    f,
                    "job {} is still stopping; try again when it has stopped",
                    id.as_str()
                )
            }
            Self::DestinationNotReady(id, blockers) => write!(
                f,
                "the destination of job {} cannot receive it now: {blockers:?}",
                id.as_str()
            ),
            Self::Job(id, e) => write!(f, "job {}: {e}", id.as_str()),
        }
    }
}

impl std::error::Error for QueueError {}

pub struct JobQueue {
    jobs: Vec<MigrationJob>,
    /// Pending jobs, in the order they will start, each with the time it was queued.
    /// The Job Center shows that time ("Queued 14:20").
    queued: Vec<(JobId, SystemTime)>,
    limit: ParallelLimit,
    /// For a retry job, the failed job it retries.
    retries: Vec<(JobId, JobId)>,
    /// Jobs whose worker has not stopped. A paused, cancelled or failed job leaves its
    /// state at once, but its worker may still be finishing a step that cannot be
    /// interrupted; it keeps its slot until [`Self::release`].
    held: Vec<JobId>,
}

impl JobQueue {
    pub fn new(limit: ParallelLimit) -> Self {
        Self {
            jobs: Vec::new(),
            queued: Vec::new(),
            limit,
            retries: Vec::new(),
            held: Vec::new(),
        }
    }

    /// A queue rebuilt from state a store read back (`jobs::persistence`), so a
    /// restart shows the same jobs, start order with their queued times, and retry
    /// links. The store's decode already checked every rule this constructor relies
    /// on (no job twice, every queued job pending, retry links naming stored jobs),
    /// so it is `pub(crate)` and only that read-back calls it. Held slots are absent:
    /// no worker survives a restart.
    pub(crate) fn from_stored(
        limit: ParallelLimit,
        jobs: Vec<MigrationJob>,
        queued: Vec<(JobId, SystemTime)>,
        retries: Vec<(JobId, JobId)>,
    ) -> Self {
        Self {
            jobs,
            queued,
            limit,
            retries,
            held: Vec::new(),
        }
    }

    /// Add a new job at the end of the queue, queued at `at`.
    pub fn enqueue(&mut self, job: MigrationJob, at: SystemTime) -> Result<(), QueueError> {
        if self.find(job.id()).is_some() {
            return Err(QueueError::DuplicateJob(job.id().clone()));
        }
        if job.state() != JobState::Pending {
            return Err(QueueError::NotNew(job.id().clone()));
        }
        self.queued.push((job.id().clone(), at));
        self.jobs.push(job);
        Ok(())
    }

    /// Queued jobs in the order they will start, each with the time it was queued.
    pub fn queued(&self) -> &[(JobId, SystemTime)] {
        &self.queued
    }

    pub fn job(&self, id: &JobId) -> Option<&MigrationJob> {
        self.find(id).map(|i| &self.jobs[i])
    }

    /// Every job, in no particular order. For saving the queue's state; the order
    /// that decides starts is [`Self::queued`].
    pub fn jobs(&self) -> &[MigrationJob] {
        &self.jobs
    }

    /// The parallel limit as it is now.
    pub fn limit(&self) -> ParallelLimit {
        self.limit
    }

    /// Every retry link: `(retry, failed job it retries)`.
    pub fn retries(&self) -> &[(JobId, JobId)] {
        &self.retries
    }

    /// The failed job that `retry` retries, if it is a retry.
    pub fn retry_of(&self, retry: &JobId) -> Option<&JobId> {
        self.retries
            .iter()
            .find(|(r, _)| r == retry)
            .map(|(_, original)| original)
    }

    /// Change the limit. Jobs already running keep running; fewer start until they fit.
    pub fn set_limit(&mut self, limit: ParallelLimit) {
        self.limit = limit;
    }

    /// Jobs taking a slot: preparing, running, or with a worker not yet stopped.
    pub fn active(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| {
                matches!(j.state(), JobState::Preparing | JobState::Running)
                    || self.held.contains(j.id())
            })
            .count()
    }

    /// A worker started for the job, which must be preparing or running: it keeps the
    /// job's slot until [`Self::release`].
    pub fn hold(&mut self, id: &JobId) -> Result<(), QueueError> {
        let job = self
            .job(id)
            .ok_or_else(|| QueueError::UnknownJob(id.clone()))?;
        if !matches!(job.state(), JobState::Preparing | JobState::Running) {
            return Err(QueueError::WrongState(id.clone(), job.state()));
        }
        if !self.held.contains(id) {
            self.held.push(id.clone());
        }
        Ok(())
    }

    /// The job's worker has stopped; its slot is free unless the job is still
    /// preparing or running.
    pub fn release(&mut self, id: &JobId) {
        self.held.retain(|h| h != id);
    }

    fn ensure_stopped(&self, id: &JobId) -> Result<(), QueueError> {
        if self.held.contains(id) {
            return Err(QueueError::StillStopping(id.clone()));
        }
        Ok(())
    }

    /// Move a queued job one place earlier or later. At either end nothing changes.
    pub fn reorder(&mut self, id: &JobId, direction: Move) -> Result<(), QueueError> {
        let at = self.queue_position(id)?;
        let to = match direction {
            Move::Earlier => at.checked_sub(1),
            Move::Later => Some(at + 1).filter(|&to| to < self.queued.len()),
        };
        if let Some(to) = to {
            self.queued.swap(at, to);
        }
        Ok(())
    }

    /// Start a queued job now, ahead of its place, if its destination can receive it
    /// and a slot is free. `destination` is that device as it is now: a queued job may
    /// wait long after its plan was checked (`SPEC.md` §5: offline devices are never
    /// available destinations). A refused job keeps its place.
    pub fn start(
        &mut self,
        id: &JobId,
        destination: &Device,
        at: SystemTime,
    ) -> Result<(), QueueError> {
        let position = self.queue_position(id)?;
        self.check_destination(id, destination)?;
        self.ensure_slot()?;
        self.advance(id, JobState::Preparing, at)?;
        self.queued.remove(position);
        Ok(())
    }

    /// Start queued jobs in queue order until every slot is taken. Returns those started.
    /// `devices` are the devices as they are now. The first job whose destination is
    /// not among them or cannot receive it stops the starts, so the queue order holds.
    pub fn start_next(
        &mut self,
        devices: &[Device],
        at: SystemTime,
    ) -> Result<Vec<JobId>, QueueError> {
        let mut started = Vec::new();
        while self.active() < self.limit.get() {
            let Some(id) = self.queued.first().map(|(id, _)| id.clone()) else {
                break;
            };
            let job = self
                .job(&id)
                .ok_or_else(|| QueueError::UnknownJob(id.clone()))?;
            let wanted = &job.plan().destination.id;
            let Some(destination) = devices.iter().find(|d| d.id == *wanted) else {
                break;
            };
            if self.check_destination(&id, destination).is_err() {
                break;
            }
            self.start(&id, destination, at)?;
            started.push(id);
        }
        Ok(started)
    }

    /// A prepared job begins running, which begins writing to the destination, so the
    /// destination is checked again: preparing can take long. A paused job is resumed
    /// with [`Self::resume`], which checks for a free slot.
    pub fn run(
        &mut self,
        id: &JobId,
        destination: &Device,
        at: SystemTime,
    ) -> Result<(), QueueError> {
        self.require(id, JobState::Preparing)?;
        self.check_destination(id, destination)?;
        self.advance(id, JobState::Running, at)
    }

    /// A paused job frees its slot.
    pub fn pause(&mut self, id: &JobId, at: SystemTime) -> Result<(), QueueError> {
        self.advance(id, JobState::Paused, at)
    }

    /// A paused job needs a free slot to run again, and its destination is checked
    /// again first: `destination` is that device as it is now, which may have gone
    /// offline or lost its trust while the job was paused (`SECURITY.md` §14).
    pub fn resume(
        &mut self,
        id: &JobId,
        destination: &Device,
        at: SystemTime,
    ) -> Result<(), QueueError> {
        self.require(id, JobState::Paused)?;
        self.ensure_stopped(id)?;
        self.check_destination(id, destination)?;
        self.ensure_slot()?;
        self.advance(id, JobState::Running, at)
    }

    /// Cancel a job. A queued job leaves the queue; nothing has run for it.
    pub fn cancel(&mut self, id: &JobId, at: SystemTime) -> Result<(), QueueError> {
        self.advance(id, JobState::Cancelled, at)?;
        self.queued.retain(|(q, _)| q != id);
        Ok(())
    }

    /// A preparing or running job that cannot go on.
    pub fn fail(&mut self, id: &JobId, at: SystemTime) -> Result<(), QueueError> {
        self.advance(id, JobState::Failed, at)
    }

    /// Records an item's outcome. A job that is no longer running takes one only while
    /// its worker is held: the worker finished an item it had begun before the pause,
    /// cancel or failure.
    pub fn record(
        &mut self,
        id: &JobId,
        item: &ItemId,
        outcome: CompletionState,
    ) -> Result<(), QueueError> {
        let held = self.held.contains(id);
        let job = self.job_mut(id)?;
        if job.state() != JobState::Running && !held {
            return Err(QueueError::WrongState(id.clone(), job.state()));
        }
        job.record(item, outcome)
            .map_err(|e| QueueError::Job(id.clone(), e))
    }

    pub fn finish(&mut self, id: &JobId, at: SystemTime) -> Result<JobState, QueueError> {
        let job = self.job_mut(id)?;
        job.finish(at).map_err(|e| QueueError::Job(id.clone(), e))
    }

    /// Queue a separate job, `new_id`, queued at `at`, for a failed job's plan, checked
    /// again against the devices as they are now (`source`, `destination`) and
    /// `snapshot`, a new scan of the source (`ARCHITECTURE.md` §11, `SECURITY.md` §14).
    /// The failed job and its results stay as they are.
    pub fn retry(
        &mut self,
        failed: &JobId,
        new_id: JobId,
        source: &Device,
        destination: &Device,
        snapshot: &ScanSnapshot,
        at: SystemTime,
    ) -> Result<(), QueueError> {
        let original = self
            .job(failed)
            .ok_or_else(|| QueueError::UnknownJob(failed.clone()))?;
        if original.state() != JobState::Failed {
            return Err(QueueError::NotRetryable(failed.clone(), original.state()));
        }
        self.ensure_stopped(failed)?;
        let mut plan = original.plan().clone();
        if plan.source.id != source.id || plan.destination.id != destination.id {
            return Err(QueueError::OtherDevices(failed.clone()));
        }
        plan.source = source.clone();
        plan.destination = destination.clone();
        let job = MigrationJob::new(new_id.clone(), plan, snapshot)
            .map_err(|e| QueueError::Job(new_id.clone(), e))?;
        self.enqueue(job, at)?;
        self.retries.push((new_id, failed.clone()));
        Ok(())
    }

    fn find(&self, id: &JobId) -> Option<usize> {
        self.jobs.iter().position(|j| j.id() == id)
    }

    fn job_mut(&mut self, id: &JobId) -> Result<&mut MigrationJob, QueueError> {
        let at = self
            .find(id)
            .ok_or_else(|| QueueError::UnknownJob(id.clone()))?;
        Ok(&mut self.jobs[at])
    }

    fn queue_position(&self, id: &JobId) -> Result<usize, QueueError> {
        if self.find(id).is_none() {
            return Err(QueueError::UnknownJob(id.clone()));
        }
        self.queued
            .iter()
            .position(|(q, _)| q == id)
            .ok_or_else(|| QueueError::NotQueued(id.clone()))
    }

    fn require(&self, id: &JobId, state: JobState) -> Result<(), QueueError> {
        let actual = self
            .job(id)
            .ok_or_else(|| QueueError::UnknownJob(id.clone()))?
            .state();
        if actual != state {
            return Err(QueueError::WrongState(id.clone(), actual));
        }
        Ok(())
    }

    /// `destination`, as it is now, is the job's destination and can receive it.
    fn check_destination(&self, id: &JobId, destination: &Device) -> Result<(), QueueError> {
        let job = self
            .job(id)
            .ok_or_else(|| QueueError::UnknownJob(id.clone()))?;
        if job.plan().destination.id != destination.id {
            return Err(QueueError::OtherDestination(id.clone()));
        }
        let blockers = destination.destination_blockers();
        if !blockers.is_empty() {
            return Err(QueueError::DestinationNotReady(id.clone(), blockers));
        }
        Ok(())
    }

    fn ensure_slot(&self) -> Result<(), QueueError> {
        if self.active() >= self.limit.get() {
            return Err(QueueError::LimitReached(self.limit));
        }
        Ok(())
    }

    fn advance(&mut self, id: &JobId, next: JobState, at: SystemTime) -> Result<(), QueueError> {
        let job = self.job_mut(id)?;
        job.advance(next, at)
            .map_err(|e| QueueError::Job(id.clone(), e))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, DestinationBlocker, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::{
        MethodChoice, MigrationItem, MigrationMethod, SupportLevel,
    };
    use crate::domain::entities::migration_plan::{MigrationPlan, PlanBlocker};
    use std::time::{Duration, UNIX_EPOCH};

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn source() -> Device {
        device("old-pc", DeviceRole::Source)
    }

    pub(in crate::jobs) fn destination() -> Device {
        device("new-pc", DeviceRole::Destination)
    }

    /// The devices as they are now.
    fn devices() -> Vec<Device> {
        vec![source(), destination()]
    }

    fn snapshot() -> ScanSnapshot {
        snapshot_of_apps("old-pc", &["editor"])
    }

    fn plan() -> MigrationPlan {
        let mut item = MigrationItem::new(
            "app:editor",
            "Editor",
            SupportLevel::Full,
            vec![MigrationMethod::FileBased],
            None,
            "",
        )
        .expect("item");
        item.choose(MethodChoice::Migrate(MigrationMethod::FileBased))
            .expect("offered");
        MigrationPlan {
            source: device("old-pc", DeviceRole::Source),
            destination: device("new-pc", DeviceRole::Destination),
            items: vec![item],
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            include_secrets: false,
            backup: Default::default(),
        }
    }

    pub(in crate::jobs) fn id(s: &str) -> JobId {
        JobId::new(s).expect("id")
    }

    fn job(s: &str) -> MigrationJob {
        MigrationJob::new(id(s), plan(), &snapshot()).expect("ready")
    }

    pub(in crate::jobs) fn queue(limit: usize, jobs: &[&str]) -> JobQueue {
        let mut queue = JobQueue::new(ParallelLimit::new(limit).expect("limit"));
        for s in jobs {
            queue.enqueue(job(s), UNIX_EPOCH).expect("queued");
        }
        queue
    }

    /// The queued job ids, in start order, without their queued times.
    fn queued_ids(queue: &JobQueue) -> Vec<JobId> {
        queue.queued().iter().map(|(id, _)| id.clone()).collect()
    }

    pub(in crate::jobs) fn state(queue: &JobQueue, s: &str) -> JobState {
        queue.job(&id(s)).expect("job").state()
    }

    /// Run `s` to a failed state.
    fn failed(queue: &mut JobQueue, s: &str) {
        queue
            .start(&id(s), &destination(), UNIX_EPOCH)
            .expect("started");
        queue.fail(&id(s), UNIX_EPOCH).expect("failed");
    }

    #[test]
    fn the_limit_is_one_to_three() {
        assert_eq!(ParallelLimit::new(0), None);
        assert_eq!(ParallelLimit::new(1).map(ParallelLimit::get), Some(1));
        assert_eq!(ParallelLimit::new(3).map(ParallelLimit::get), Some(3));
        assert_eq!(ParallelLimit::new(4), None);
    }

    #[test]
    fn queued_jobs_start_in_order_up_to_the_limit() {
        let mut queue = queue(2, &["a", "b", "c"]);
        assert_eq!(
            queue.start_next(&devices(), UNIX_EPOCH).expect("started"),
            [id("a"), id("b")]
        );
        assert_eq!(queued_ids(&queue), [id("c")]);
        assert_eq!(state(&queue, "a"), JobState::Preparing);
        assert_eq!(
            queue.start_next(&devices(), UNIX_EPOCH).expect("started"),
            []
        );
        assert_eq!(
            queue.start(&id("c"), &destination(), UNIX_EPOCH),
            Err(QueueError::LimitReached(
                ParallelLimit::new(2).expect("limit")
            ))
        );
        assert_eq!(state(&queue, "c"), JobState::Pending);
    }

    #[test]
    fn a_job_can_start_ahead_of_its_place() {
        let mut queue = queue(1, &["a", "b"]);
        queue
            .start(&id("b"), &destination(), UNIX_EPOCH)
            .expect("started");
        assert_eq!(queued_ids(&queue), [id("a")]);
        assert_eq!(
            queue.start(&id("b"), &destination(), UNIX_EPOCH),
            Err(QueueError::NotQueued(id("b")))
        );
        assert_eq!(
            queue.start(&id("x"), &destination(), UNIX_EPOCH),
            Err(QueueError::UnknownJob(id("x")))
        );
    }

    #[test]
    fn the_queue_order_can_be_changed() {
        let mut queue = queue(1, &["a", "b", "c"]);
        queue.reorder(&id("c"), Move::Earlier).expect("moved");
        assert_eq!(queued_ids(&queue), [id("a"), id("c"), id("b")]);
        queue.reorder(&id("a"), Move::Later).expect("moved");
        assert_eq!(queued_ids(&queue), [id("c"), id("a"), id("b")]);
        queue
            .reorder(&id("c"), Move::Earlier)
            .expect("at the front");
        queue.reorder(&id("b"), Move::Later).expect("at the back");
        assert_eq!(queued_ids(&queue), [id("c"), id("a"), id("b")]);
        assert_eq!(
            queue.start_next(&devices(), UNIX_EPOCH).expect("started"),
            [id("c")]
        );
    }

    #[test]
    fn a_paused_job_frees_its_slot_and_needs_one_to_resume() {
        let mut queue = queue(1, &["a", "b"]);
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        queue.pause(&id("a"), UNIX_EPOCH).expect("paused");
        assert_eq!(queue.active(), 0);
        assert_eq!(
            queue.start_next(&devices(), UNIX_EPOCH).expect("started"),
            [id("b")]
        );
        assert_eq!(
            queue.resume(&id("a"), &destination(), UNIX_EPOCH),
            Err(QueueError::LimitReached(
                ParallelLimit::new(1).expect("limit")
            ))
        );
        queue.set_limit(ParallelLimit::new(2).expect("limit"));
        queue
            .resume(&id("a"), &destination(), UNIX_EPOCH)
            .expect("resumed");
        let job = queue.job(&id("a")).expect("queued");
        assert_eq!(job.started_at(), Some(UNIX_EPOCH));
        assert_eq!(state(&queue, "a"), JobState::Running);
        assert_eq!(queue.active(), 2);
    }

    #[test]
    fn a_worker_keeps_its_slot_until_it_stops() {
        let mut queue = queue(1, &["a", "b"]);
        assert_eq!(
            queue.hold(&id("a")),
            Err(QueueError::WrongState(id("a"), JobState::Pending)),
            "a queued job has no worker"
        );
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        queue.hold(&id("a")).expect("held");
        assert_eq!(queue.active(), 1, "a held running job counts once");
        queue.pause(&id("a"), UNIX_EPOCH).expect("paused");
        assert_eq!(queue.active(), 1);
        assert!(
            queue
                .start_next(&devices(), UNIX_EPOCH)
                .expect("none")
                .is_empty()
        );
        assert_eq!(
            queue.start(&id("b"), &destination(), UNIX_EPOCH),
            Err(QueueError::LimitReached(
                ParallelLimit::new(1).expect("limit")
            ))
        );
        queue.set_limit(ParallelLimit::new(2).expect("limit"));
        assert_eq!(
            queue.resume(&id("a"), &destination(), UNIX_EPOCH),
            Err(QueueError::StillStopping(id("a"))),
            "a second worker would overlap the first"
        );
        queue.set_limit(ParallelLimit::new(1).expect("limit"));
        queue.release(&id("a"));
        assert_eq!(queue.active(), 0);
        let item = ItemId::new("app:editor").expect("id");
        assert_eq!(
            queue.record(&id("a"), &item, CompletionState::Completed),
            Err(QueueError::WrongState(id("a"), JobState::Paused)),
            "a paused job with no worker takes no outcome"
        );
        assert_eq!(
            queue.start_next(&devices(), UNIX_EPOCH).expect("started"),
            [id("b")]
        );
    }

    #[test]
    fn a_failed_job_is_retried_only_once_its_worker_stopped() {
        let mut queue = queue(2, &["a"]);
        queue
            .start(&id("a"), &destination(), UNIX_EPOCH)
            .expect("started");
        queue.hold(&id("a")).expect("held");
        queue.fail(&id("a"), UNIX_EPOCH).expect("failed");
        let retry = |queue: &mut JobQueue| {
            queue.retry(
                &id("a"),
                id("a2"),
                &source(),
                &destination(),
                &snapshot(),
                UNIX_EPOCH,
            )
        };
        assert_eq!(retry(&mut queue), Err(QueueError::StillStopping(id("a"))));
        queue.release(&id("a"));
        retry(&mut queue).expect("retried");
        assert_eq!(queue.hold(&id("zz")), Err(QueueError::UnknownJob(id("zz"))));
    }

    /// A queued job for another destination, `nas`.
    fn job_for_nas(s: &str) -> MigrationJob {
        let mut plan = plan();
        plan.destination = device("nas", DeviceRole::Destination);
        MigrationJob::new(id(s), plan, &snapshot()).expect("ready")
    }

    #[test]
    fn starting_and_running_check_the_destination_again() {
        let mut queue = queue(2, &["a"]);
        let mut offline = destination();
        offline.status = ConnectionStatus::Offline;
        assert_eq!(
            queue.start(&id("a"), &offline, UNIX_EPOCH),
            Err(QueueError::DestinationNotReady(
                id("a"),
                vec![DestinationBlocker::Offline]
            ))
        );
        let other = device("other-pc", DeviceRole::Destination);
        assert_eq!(
            queue.start(&id("a"), &other, UNIX_EPOCH),
            Err(QueueError::OtherDestination(id("a")))
        );
        assert_eq!(
            queued_ids(&queue),
            [id("a")],
            "a refused job keeps its place"
        );
        assert_eq!(queue.active(), 0);

        queue
            .start(&id("a"), &destination(), UNIX_EPOCH)
            .expect("started");
        let mut untrusted = destination();
        untrusted.trust = TrustState::Untrusted;
        assert_eq!(
            queue.run(&id("a"), &untrusted, UNIX_EPOCH),
            Err(QueueError::DestinationNotReady(
                id("a"),
                vec![DestinationBlocker::NotTrusted]
            ))
        );
        assert_eq!(
            queue.run(&id("a"), &other, UNIX_EPOCH),
            Err(QueueError::OtherDestination(id("a")))
        );
        assert_eq!(state(&queue, "a"), JobState::Preparing);
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
    }

    #[test]
    fn a_job_whose_destination_is_away_holds_the_queue() {
        let mut queue = JobQueue::new(ParallelLimit::new(3).expect("limit"));
        queue.enqueue(job_for_nas("a"), UNIX_EPOCH).expect("queued");
        queue.enqueue(job("b"), UNIX_EPOCH).expect("queued");
        // The NAS is not among the devices.
        assert_eq!(
            queue
                .start_next(&devices(), UNIX_EPOCH)
                .expect("nothing failed"),
            []
        );
        let mut nas = device("nas", DeviceRole::Destination);
        nas.status = ConnectionStatus::Offline;
        let mut with_nas = devices();
        with_nas.push(nas.clone());
        assert_eq!(
            queue
                .start_next(&with_nas, UNIX_EPOCH)
                .expect("nothing failed"),
            []
        );
        assert_eq!(queued_ids(&queue), [id("a"), id("b")]);
        assert_eq!(queue.active(), 0);
        nas.status = ConnectionStatus::Online;
        with_nas.pop();
        with_nas.push(nas);
        assert_eq!(
            queue.start_next(&with_nas, UNIX_EPOCH).expect("started"),
            [id("a"), id("b")]
        );
    }

    #[test]
    fn resuming_checks_the_destination_again() {
        let mut queue = queue(2, &["a"]);
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        queue.pause(&id("a"), UNIX_EPOCH).expect("paused");
        let other = device("other-pc", DeviceRole::Destination);
        assert_eq!(
            queue.resume(&id("a"), &other, UNIX_EPOCH),
            Err(QueueError::OtherDestination(id("a")))
        );
        let mut gone = destination();
        gone.status = ConnectionStatus::Offline;
        gone.trust = TrustState::Untrusted;
        assert_eq!(
            queue.resume(&id("a"), &gone, UNIX_EPOCH),
            Err(QueueError::DestinationNotReady(
                id("a"),
                vec![DestinationBlocker::Offline, DestinationBlocker::NotTrusted]
            ))
        );
        let mut untrusted = destination();
        untrusted.trust = TrustState::Untrusted;
        assert_eq!(
            queue.resume(&id("a"), &untrusted, UNIX_EPOCH),
            Err(QueueError::DestinationNotReady(
                id("a"),
                vec![DestinationBlocker::NotTrusted]
            ))
        );
        assert_eq!(state(&queue, "a"), JobState::Paused);
        assert_eq!(queue.active(), 0);
        queue
            .resume(&id("a"), &destination(), UNIX_EPOCH)
            .expect("same destination, ready again");
        assert_eq!(state(&queue, "a"), JobState::Running);
    }

    #[test]
    fn running_a_paused_job_is_refused_so_the_limit_holds() {
        let mut queue = queue(1, &["a", "b"]);
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        queue.pause(&id("a"), UNIX_EPOCH).expect("paused");
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        assert_eq!(
            queue.run(&id("a"), &destination(), UNIX_EPOCH),
            Err(QueueError::WrongState(id("a"), JobState::Paused))
        );
        assert_eq!(state(&queue, "a"), JobState::Paused);
        assert_eq!(queue.active(), 1);
        queue
            .run(&id("b"), &destination(), UNIX_EPOCH)
            .expect("prepared");
        assert_eq!(
            queue.resume(&id("b"), &destination(), UNIX_EPOCH),
            Err(QueueError::WrongState(id("b"), JobState::Running))
        );
    }

    #[test]
    fn cancelling_a_queued_job_removes_it_from_the_queue() {
        let mut queue = queue(1, &["a", "b"]);
        queue.cancel(&id("b"), UNIX_EPOCH).expect("cancelled");
        assert_eq!(queued_ids(&queue), [id("a")]);
        assert_eq!(state(&queue, "b"), JobState::Cancelled);
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue.cancel(&id("a"), UNIX_EPOCH).expect("cancelled");
        assert_eq!(queue.active(), 0);
        assert!(matches!(
            queue.cancel(&id("a"), UNIX_EPOCH),
            Err(QueueError::Job(..))
        ));
    }

    #[test]
    fn only_new_unique_jobs_are_queued() {
        let mut queue = queue(1, &["a"]);
        assert_eq!(
            queue.enqueue(job("a"), UNIX_EPOCH),
            Err(QueueError::DuplicateJob(id("a")))
        );
        let mut started = job("b");
        started
            .advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        assert_eq!(
            queue.enqueue(started, UNIX_EPOCH),
            Err(QueueError::NotNew(id("b")))
        );
        assert_eq!(queued_ids(&queue), [id("a")]);
    }

    #[test]
    fn each_job_keeps_the_time_it_was_queued() {
        let later = UNIX_EPOCH + Duration::from_secs(1_800);
        let mut unordered = queue(1, &["a", "b"]);
        unordered.reorder(&id("b"), Move::Earlier).expect("moved");
        unordered.enqueue(job("c"), later).expect("queued");
        assert_eq!(
            unordered.queued(),
            [
                (id("b"), UNIX_EPOCH),
                (id("a"), UNIX_EPOCH),
                (id("c"), later)
            ],
            "a job keeps its queued time across a reorder and later jobs"
        );

        let mut retried = queue(1, &["a"]);
        failed(&mut retried, "a");
        retried
            .retry(
                &id("a"),
                id("r"),
                &source(),
                &destination(),
                &snapshot(),
                later,
            )
            .expect("retried");
        assert_eq!(
            retried.queued(),
            [(id("r"), later)],
            "a retry is queued when it is made, not when the failed job was"
        );
    }

    #[test]
    fn success_comes_only_from_recorded_outcomes() {
        let mut queue = queue(1, &["a"]);
        queue.start_next(&devices(), UNIX_EPOCH).expect("started");
        queue
            .run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        let editor = ItemId::new("app:editor").expect("id");
        queue
            .record(&id("a"), &editor, CompletionState::Completed)
            .expect("recorded");
        assert_eq!(queue.finish(&id("a"), UNIX_EPOCH), Ok(JobState::Completed));
        assert_eq!(queue.active(), 0);
    }

    #[test]
    fn a_retry_is_a_separate_job_checked_against_a_new_scan() {
        let mut queue = queue(1, &["a"]);
        failed(&mut queue, "a");
        // The first job owns its package, built from the earlier scan.
        queue
            .job_mut(&id("a"))
            .expect("stored")
            .keep_package(r"C:\store\work.mxpkg".to_owned());
        queue
            .retry(
                &id("a"),
                id("a-retry"),
                &source(),
                &destination(),
                &snapshot(),
                UNIX_EPOCH,
            )
            .expect("queued");
        assert_eq!(queue.job(&id("a-retry")).expect("queued").package(), None);
        assert_eq!(queued_ids(&queue), [id("a-retry")]);
        assert_eq!(queue.retry_of(&id("a-retry")), Some(&id("a")));
        assert_eq!(state(&queue, "a"), JobState::Failed);
        assert_eq!(state(&queue, "a-retry"), JobState::Pending);
    }

    #[test]
    fn a_retry_needs_a_failed_job_and_a_ready_plan() {
        let mut queue = queue(1, &["a", "b"]);
        assert_eq!(
            queue.retry(
                &id("a"),
                id("r"),
                &source(),
                &destination(),
                &snapshot(),
                UNIX_EPOCH
            ),
            Err(QueueError::NotRetryable(id("a"), JobState::Pending))
        );
        failed(&mut queue, "a");
        let gone = snapshot_of_apps("old-pc", &[]);
        assert_eq!(
            queue.retry(
                &id("a"),
                id("r"),
                &source(),
                &destination(),
                &gone,
                UNIX_EPOCH
            ),
            Err(QueueError::Job(
                id("r"),
                JobError::PlanNotReady(vec![PlanBlocker::NotInSnapshot(
                    ItemId::new("app:editor").expect("id")
                )])
            ))
        );
        assert_eq!(queued_ids(&queue), [id("b")]);
        assert_eq!(queue.retry_of(&id("r")), None);
    }

    #[test]
    fn a_retry_checks_the_devices_as_they_are_now() {
        let mut queue = queue(1, &["a"]);
        failed(&mut queue, "a");
        let mut untrusted = destination();
        untrusted.trust = TrustState::Untrusted;
        assert_eq!(
            queue.retry(
                &id("a"),
                id("r"),
                &source(),
                &untrusted,
                &snapshot(),
                UNIX_EPOCH
            ),
            Err(QueueError::Job(
                id("r"),
                JobError::PlanNotReady(vec![PlanBlocker::Destination(
                    DestinationBlocker::NotTrusted
                )])
            ))
        );
        assert!(queue.job(&id("r")).is_none());
        let other = device("other-pc", DeviceRole::Destination);
        assert_eq!(
            queue.retry(
                &id("a"),
                id("r"),
                &source(),
                &other,
                &snapshot(),
                UNIX_EPOCH
            ),
            Err(QueueError::OtherDevices(id("a")))
        );
        let other_source = device("other-old", DeviceRole::Source);
        assert_eq!(
            queue.retry(
                &id("a"),
                id("r"),
                &other_source,
                &destination(),
                &snapshot(),
                UNIX_EPOCH
            ),
            Err(QueueError::OtherDevices(id("a")))
        );
        assert!(queued_ids(&queue).is_empty());
    }
}
