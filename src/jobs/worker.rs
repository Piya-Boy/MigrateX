//! Workers run jobs off the UI thread (`ARCHITECTURE.md` §12): one `std::thread` per
//! job, reporting item outcomes through one bounded channel.
//!
//! The UI thread owns the [`JobQueue`] and calls [`Workers::poll`] every frame, which
//! applies the workers' outcomes and ends to the queue. Nothing waits on a worker:
//! `poll` reads the channel with `try_recv` and joins a thread only once
//! `JoinHandle::is_finished` says its function has returned. A worker holds its job's
//! slot from [`Workers::spawn`] until `poll` reaps it, whatever the job's state.
//!
//! Stopping is cooperative: [`Workers::stop`] and [`Workers::shutdown`] set a flag the
//! task checks between steps, and return at once. A worker blocked on a full channel
//! sees the flag only after `poll` drains it, so the UI keeps polling until
//! [`Workers::is_idle`]; outcomes are never dropped to hurry a stop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::SystemTime;

use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::migration_job::JobId;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::jobs::queue::{JobQueue, QueueError};

/// Outcomes waiting for the UI thread, across all workers. A full channel makes a
/// worker wait, which bounds memory.
const CHANNEL_CAPACITY: usize = 64;

/// How a task ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskEnd {
    /// Every item has an outcome; the job is finished.
    Done,
    /// The task stopped because it was asked to.
    Stopped,
    /// The task cannot go on; the job fails.
    CannotGoOn,
}

/// How a worker ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerEnd {
    Task(TaskEnd),
    /// The task panicked; the job fails.
    Panicked,
}

/// What `poll` reports to the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerNotice {
    /// The queue refused an outcome. It is shown to the user, never dropped.
    OutcomeRefused {
        job: JobId,
        item: ItemId,
        outcome: CompletionState,
        error: QueueError,
    },
    /// A worker ended and its slot is free. `applied` is the queue's answer to the
    /// end: finishing or failing the job (nothing for a stop).
    Ended {
        job: JobId,
        end: WorkerEnd,
        applied: Result<(), QueueError>,
    },
}

/// What a task sees: its stop flag and its outcome channel.
pub struct TaskContext {
    job: JobId,
    stop: Arc<AtomicBool>,
    out: SyncSender<(JobId, ItemId, CompletionState)>,
}

/// The UI side is gone; the task should end.
#[derive(Debug, PartialEq, Eq)]
pub struct Disconnected;

impl TaskContext {
    /// Whether the user asked this job to stop, or the app is shutting down. Check it
    /// between steps.
    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// Report how an item ended. Waits while the channel is full.
    pub fn report(&self, item: ItemId, outcome: CompletionState) -> Result<(), Disconnected> {
        self.out
            .send((self.job.clone(), item, outcome))
            .map_err(|_| Disconnected)
    }
}

struct Running {
    job: JobId,
    stop: Arc<AtomicBool>,
    handle: JoinHandle<TaskEnd>,
}

pub struct Workers {
    out: SyncSender<(JobId, ItemId, CompletionState)>,
    outcomes: Receiver<(JobId, ItemId, CompletionState)>,
    running: Vec<Running>,
}

impl Default for Workers {
    fn default() -> Self {
        Self::with_capacity(CHANNEL_CAPACITY)
    }
}

impl Workers {
    fn with_capacity(capacity: usize) -> Self {
        let (out, outcomes) = mpsc::sync_channel(capacity);
        Self {
            out,
            outcomes,
            running: Vec::new(),
        }
    }

    /// Run `task` for `job`, which must be preparing or running, on its own thread.
    /// The job's slot is held until the worker is reaped. A job has one worker at a
    /// time.
    pub fn spawn<F>(&mut self, queue: &mut JobQueue, job: &JobId, task: F) -> Result<(), QueueError>
    where
        F: FnOnce(&TaskContext) -> TaskEnd + Send + 'static,
    {
        if self.running.iter().any(|r| r.job == *job) {
            return Err(QueueError::StillStopping(job.clone()));
        }
        queue.hold(job)?;
        let stop = Arc::new(AtomicBool::new(false));
        let context = TaskContext {
            job: job.clone(),
            stop: Arc::clone(&stop),
            out: self.out.clone(),
        };
        let handle = thread::spawn(move || task(&context));
        self.running.push(Running {
            job: job.clone(),
            stop,
            handle,
        });
        Ok(())
    }

    /// Ask `job`'s worker to stop. Returns at once; the worker stops at its next check.
    pub fn stop(&self, job: &JobId) {
        for r in self.running.iter().filter(|r| r.job == *job) {
            r.stop.store(true, Ordering::Release);
        }
    }

    /// Ask every worker to stop, before the app closes. Returns at once: keep calling
    /// [`Self::poll`] until [`Self::is_idle`].
    pub fn shutdown(&self) {
        for r in &self.running {
            r.stop.store(true, Ordering::Release);
        }
    }

    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
    }

    /// Apply waiting outcomes to the queue, then reap workers whose task has returned:
    /// finish or fail their job, and release its slot. Never blocks on a worker.
    pub fn poll(&mut self, queue: &mut JobQueue, at: SystemTime) -> Vec<WorkerNotice> {
        // Taken before draining: a task that has returned sent everything it will
        // send, so its outcomes are applied before its end.
        let finished: Vec<usize> = (0..self.running.len())
            .filter(|&i| self.running[i].handle.is_finished())
            .collect();
        let mut notices = Vec::new();
        // `self.out` keeps the channel connected, so an error means it is empty.
        while let Ok((job, item, outcome)) = self.outcomes.try_recv() {
            if let Err(error) = queue.record(&job, &item, outcome) {
                notices.push(WorkerNotice::OutcomeRefused {
                    job,
                    item,
                    outcome,
                    error,
                });
            }
        }
        for i in finished.into_iter().rev() {
            let Running { job, handle, .. } = self.running.remove(i);
            let end = match handle.join() {
                Ok(end) => WorkerEnd::Task(end),
                Err(_) => WorkerEnd::Panicked,
            };
            queue.release(&job);
            let applied = match end {
                WorkerEnd::Task(TaskEnd::Done) => queue.finish(&job, at).map(|_| ()),
                WorkerEnd::Task(TaskEnd::Stopped) => Ok(()),
                WorkerEnd::Task(TaskEnd::CannotGoOn) | WorkerEnd::Panicked => queue.fail(&job, at),
            };
            notices.push(WorkerNotice::Ended { job, end, applied });
        }
        notices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::value_objects::job_state::JobState;
    use crate::jobs::queue::tests::{destination, id, queue, state};
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant, UNIX_EPOCH};

    fn item() -> ItemId {
        ItemId::new("app:editor").expect("id")
    }

    /// A queue with job `a` running.
    fn running() -> JobQueue {
        let mut q = queue(1, &["a"]);
        q.start(&id("a"), &destination(), UNIX_EPOCH)
            .expect("started");
        q.run(&id("a"), &destination(), UNIX_EPOCH)
            .expect("running");
        q
    }

    /// Poll as the UI does, every frame, until every worker has been reaped.
    fn poll_until_idle(workers: &mut Workers, q: &mut JobQueue) -> Vec<WorkerNotice> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut notices = Vec::new();
        while !workers.is_idle() {
            assert!(Instant::now() < deadline, "a worker never ended");
            notices.extend(workers.poll(q, UNIX_EPOCH));
            thread::yield_now();
        }
        notices
    }

    fn ended(notices: &[WorkerNotice]) -> (WorkerEnd, Result<(), QueueError>) {
        notices
            .iter()
            .find_map(|n| match n {
                WorkerNotice::Ended { end, applied, .. } => Some((*end, applied.clone())),
                WorkerNotice::OutcomeRefused { .. } => None,
            })
            .expect("ended")
    }

    #[test]
    fn a_worker_records_its_outcomes_then_finishes_the_job() {
        let mut q = running();
        let mut workers = Workers::default();
        workers
            .spawn(&mut q, &id("a"), |task| {
                task.report(item(), CompletionState::Completed)
                    .expect("connected");
                TaskEnd::Done
            })
            .expect("spawned");
        let notices = poll_until_idle(&mut workers, &mut q);
        assert_eq!(ended(&notices), (WorkerEnd::Task(TaskEnd::Done), Ok(())));
        assert_eq!(state(&q, "a"), JobState::Completed);
        assert_eq!(q.active(), 0);
    }

    #[test]
    fn a_task_that_cannot_go_on_fails_its_job() {
        let mut q = running();
        let mut workers = Workers::default();
        workers
            .spawn(&mut q, &id("a"), |_| TaskEnd::CannotGoOn)
            .expect("spawned");
        let notices = poll_until_idle(&mut workers, &mut q);
        assert_eq!(ended(&notices).0, WorkerEnd::Task(TaskEnd::CannotGoOn));
        assert_eq!(state(&q, "a"), JobState::Failed);
    }

    /// A task that waits for `gate`, reports its item, and stops if asked to.
    fn gated(gate: Receiver<()>) -> impl FnOnce(&TaskContext) -> TaskEnd + Send + 'static {
        move |task| {
            gate.recv().expect("opened");
            task.report(item(), CompletionState::Completed)
                .expect("connected");
            if task.stop_requested() {
                TaskEnd::Stopped
            } else {
                TaskEnd::Done
            }
        }
    }

    #[test]
    fn a_paused_job_keeps_its_slot_and_its_late_outcome_until_the_worker_stops() {
        let mut q = running();
        let mut workers = Workers::default();
        let (open, gate) = mpsc::channel();
        workers
            .spawn(&mut q, &id("a"), gated(gate))
            .expect("spawned");
        q.pause(&id("a"), UNIX_EPOCH).expect("paused");
        workers.stop(&id("a"));
        assert!(workers.poll(&mut q, UNIX_EPOCH).is_empty());
        assert_eq!(q.active(), 1, "the worker has not stopped");
        assert_eq!(
            workers.spawn(&mut q, &id("a"), |_| TaskEnd::Done),
            Err(QueueError::StillStopping(id("a")))
        );
        open.send(()).expect("open");
        let notices = poll_until_idle(&mut workers, &mut q);
        assert_eq!(ended(&notices), (WorkerEnd::Task(TaskEnd::Stopped), Ok(())));
        assert_eq!(q.active(), 0);
        let job = q.job(&id("a")).expect("job");
        assert_eq!(job.state(), JobState::Paused);
        assert_eq!(
            job.outcome(&item()),
            Some(CompletionState::Completed),
            "an item finished after the pause is kept"
        );
    }

    #[test]
    fn a_panicked_worker_fails_its_job_and_frees_its_slot() {
        let mut q = running();
        let mut workers = Workers::default();
        workers
            .spawn(&mut q, &id("a"), |_| panic!("fixture task broke"))
            .expect("spawned");
        let notices = poll_until_idle(&mut workers, &mut q);
        assert_eq!(ended(&notices), (WorkerEnd::Panicked, Ok(())));
        assert_eq!(state(&q, "a"), JobState::Failed);
        assert_eq!(q.active(), 0);
    }

    #[test]
    fn a_worker_that_panics_after_a_pause_still_frees_its_slot() {
        let mut q = running();
        let mut workers = Workers::default();
        let (open, gate) = mpsc::channel::<()>();
        workers
            .spawn(&mut q, &id("a"), move |_| {
                gate.recv().expect("opened");
                panic!("fixture task broke")
            })
            .expect("spawned");
        q.pause(&id("a"), UNIX_EPOCH).expect("paused");
        open.send(()).expect("open");
        let notices = poll_until_idle(&mut workers, &mut q);
        let (end, applied) = ended(&notices);
        assert_eq!(end, WorkerEnd::Panicked);
        assert!(matches!(applied, Err(QueueError::Job(..))), "{applied:?}");
        assert_eq!(state(&q, "a"), JobState::Paused);
        assert_eq!(q.active(), 0);
    }

    #[test]
    fn shutdown_returns_at_once_and_no_outcome_is_dropped_from_a_full_channel() {
        let mut q = running();
        let mut workers = Workers::with_capacity(1);
        let (open, gate) = mpsc::channel::<()>();
        workers
            .spawn(&mut q, &id("a"), move |task| {
                gate.recv().expect("opened");
                for _ in 0..3 {
                    if task.report(item(), CompletionState::Completed).is_err() {
                        return TaskEnd::Stopped;
                    }
                }
                if task.stop_requested() {
                    TaskEnd::Stopped
                } else {
                    TaskEnd::Done
                }
            })
            .expect("spawned");
        workers.shutdown();
        assert!(!workers.is_idle(), "shutdown did not wait for the worker");
        open.send(()).expect("open");
        let notices = poll_until_idle(&mut workers, &mut q);
        let refused = notices
            .iter()
            .filter(|n| matches!(n, WorkerNotice::OutcomeRefused { .. }))
            .count();
        assert_eq!(
            refused, 2,
            "the second and third reports are shown, not dropped"
        );
        assert_eq!(
            q.job(&id("a")).expect("job").outcome(&item()),
            Some(CompletionState::Completed)
        );
        assert_eq!(ended(&notices).0, WorkerEnd::Task(TaskEnd::Stopped));
        assert_eq!(
            state(&q, "a"),
            JobState::Running,
            "a stop leaves the job as it was; the app is closing"
        );
    }

    #[test]
    fn one_poll_applies_every_outcome_before_the_end() {
        let mut q = running();
        let mut workers = Workers::default();
        workers
            .spawn(&mut q, &id("a"), |task| {
                for _ in 0..3 {
                    task.report(item(), CompletionState::Completed)
                        .expect("connected");
                }
                TaskEnd::Done
            })
            .expect("spawned");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !workers.running[0].handle.is_finished() {
            assert!(Instant::now() < deadline, "the worker never returned");
            thread::yield_now();
        }
        let notices = workers.poll(&mut q, UNIX_EPOCH);
        assert_eq!(notices.len(), 3, "{notices:?}");
        assert_eq!(ended(&notices), (WorkerEnd::Task(TaskEnd::Done), Ok(())));
        assert_eq!(state(&q, "a"), JobState::Completed);
    }
}
