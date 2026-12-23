//! The report of a migration job (`SPEC.md` §15), assembled from the job and its checks.
//!
//! The report holds no secrets by construction: it is built only from domain data that
//! carries none (`SECURITY.md` §6.3, §7.2).

use super::dependency::{Dependency, DependencyDecision, DependencyStatus};
use super::device::Device;
use super::migration_item::{ItemId, MethodChoice, MigrationItem, MigrationMethod, SupportLevel};
use std::time::{Duration, SystemTime};

use super::migration_job::{JobId, MigrationJob, summarize};
use super::transfer_session::{TransferMethod, TransferSession, TransferState};
use crate::domain::errors::ReportError;
use crate::domain::value_objects::check_results::{
    ItemVerification, ValidationResult, VerificationResult,
};
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;

/// One selected item and how it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportItem {
    pub id: ItemId,
    pub name: String,
    pub choice: Option<MethodChoice>,
    /// `None` when the job ended before the item ran.
    pub outcome: Option<CompletionState>,
}

/// One dependency, its state on the destination, and the user's decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportDependency {
    pub id: String,
    pub name: String,
    pub status: DependencyStatus,
    pub decision: Option<DependencyDecision>,
}

/// The package's transfer to the destination (`SPEC.md` §15, transfer results): how it
/// travelled, how far it got, and whether its integrity check passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportTransfer {
    pub method: TransferMethod,
    pub state: TransferState,
    pub transferred_bytes: u64,
    pub total_bytes: u64,
}

/// What restore did with one item (`SPEC.md` §15, restore results). It never holds a
/// variable's value, before or after: values can be secrets, and reports are shown and
/// exported (`SECURITY.md` §15). Error messages hold no values by contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreResult {
    SkippedByUser,
    Written,
    AlreadyPresent,
    KeptDestination,
    DestinationDiffers,
    NotText,
    ReadFailed(String),
    WriteFailed(String),
    /// The item's method has no restore step yet.
    Waiting(MigrationMethod),
    /// The job was resumed from its recorded progress: the item's outcome was
    /// recorded before the interruption, and restore wrote nothing for it now
    /// (`SECURITY.md` §14).
    AlreadyRestored,
    /// Git reads its settings elsewhere because of these variables, so nothing was
    /// written.
    Redirected(Vec<String>),
    /// Files by path: what is there now, what failed and what Git would not read.
    Files {
        written: Vec<String>,
        unchanged: Vec<String>,
        failed: Vec<String>,
        not_read: Vec<String>,
    },
}

/// Whether running programs were told about restored values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportAnnouncement {
    NotNeeded,
    Sent,
    /// Programs started before the user signs out again may not see the new values.
    Failed(String),
}

/// The restore's results, for the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportRestore {
    pub items: Vec<(ItemId, RestoreResult)>,
    /// Dependencies approved for install that were not installed.
    pub not_installed: Vec<String>,
    pub announcement: ReportAnnouncement,
}

/// Item totals, as in the Results and Reports mockups' tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemCounts {
    pub completed: usize,
    pub with_warnings: usize,
    pub failed: usize,
    pub skipped: usize,
    pub unsupported: usize,
    /// Selected items with no outcome, because the job ended early.
    pub not_finished: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationReport {
    pub job: JobId,
    pub state: JobState,
    /// When the job first started running; `None` if it never ran.
    pub started_at: Option<SystemTime>,
    /// When the job reached a final state; `None` while it can still change.
    pub ended_at: Option<SystemTime>,
    pub source: Device,
    pub destination: Device,
    pub items: Vec<ReportItem>,
    /// Scanned items that could not be migrated. Listed so none is silently dropped.
    pub unsupported: Vec<ReportItem>,
    pub dependencies: Vec<ReportDependency>,
    pub validation: Option<ValidationResult>,
    pub verification: Option<VerificationResult>,
    /// `None` until a transfer is added, or when the job never transferred a package.
    pub transfer: Option<ReportTransfer>,
    /// `None` until restore results are added, or when restore never ran.
    pub restore: Option<ReportRestore>,
}

impl MigrationReport {
    /// Builds the report of `job`. `unsupported` are the scanned items that could not be
    /// selected; each must be unsupported.
    pub fn new(
        job: &MigrationJob,
        unsupported: &[MigrationItem],
        validation: Option<ValidationResult>,
        verification: Option<VerificationResult>,
    ) -> Result<Self, ReportError> {
        if let Some(item) = unsupported
            .iter()
            .find(|i| i.support() != SupportLevel::Unsupported)
        {
            return Err(ReportError::NotUnsupported(item.id().clone()));
        }
        let plan = job.plan();
        Ok(Self {
            job: job.id().clone(),
            state: job.state(),
            started_at: job.started_at(),
            ended_at: job.ended_at(),
            source: plan.source.clone(),
            destination: plan.destination.clone(),
            items: plan
                .items
                .iter()
                .map(|i| ReportItem {
                    id: i.id().clone(),
                    name: i.name().to_owned(),
                    choice: i.choice(),
                    outcome: job.outcome(i.id()),
                })
                .collect(),
            unsupported: unsupported
                .iter()
                .map(|i| ReportItem {
                    id: i.id().clone(),
                    name: i.name().to_owned(),
                    choice: None,
                    outcome: Some(CompletionState::Unsupported),
                })
                .collect(),
            dependencies: plan.dependencies.iter().map(report_dependency).collect(),
            validation,
            verification,
            transfer: None,
            restore: None,
        })
    }

    /// Adds the restore's results. Each item must be in the job's plan.
    pub fn with_restore(mut self, restore: ReportRestore) -> Result<Self, ReportError> {
        if let Some((id, _)) = restore
            .items
            .iter()
            .find(|(id, _)| !self.items.iter().any(|i| i.id == *id))
        {
            return Err(ReportError::NotInPlan(id.clone()));
        }
        self.restore = Some(restore);
        Ok(self)
    }

    /// Adds the job's package transfer. A transfer of another job is refused. Replaces
    /// any earlier transfer: pass the job's latest session, such as the one recovery
    /// started after an interruption.
    pub fn with_transfer(mut self, transfer: &TransferSession) -> Result<Self, ReportError> {
        if *transfer.job() != self.job {
            return Err(ReportError::OtherJob(transfer.id().to_owned()));
        }
        let (transferred_bytes, total_bytes) = transfer.progress();
        self.transfer = Some(ReportTransfer {
            method: transfer.method(),
            state: transfer.state(),
            transferred_bytes,
            total_bytes,
        });
        Ok(self)
    }

    /// From the first start to the end, paused time included. `None` while the job has
    /// not started or not ended, or when the clock moved back in between.
    pub fn duration(&self) -> Option<Duration> {
        self.ended_at?.duration_since(self.started_at?).ok()
    }

    /// The state shown as the report's headline: the reported outcomes of the items
    /// (`reported_outcome`), summarized with the job's own rule. Completed means
    /// "everything finished and was verified" (Results mockup); a failed check is never
    /// shown as success (`SPEC.md` §18). A job that did not finish keeps its state.
    pub fn summary(&self) -> JobState {
        if !self.finished() {
            return self.state;
        }
        let state = summarize(
            self.items
                .iter()
                .filter_map(|item| self.reported_outcome(item)),
        );
        let unannounced = self
            .restore
            .as_ref()
            .is_some_and(|r| matches!(r.announcement, ReportAnnouncement::Failed(_)));
        if state == JobState::Completed && unannounced {
            // The values are restored, but programs may not see them until the user
            // signs out and in again.
            return JobState::CompletedWithWarnings;
        }
        state
    }

    /// An item's outcome as the report shows it, in the headline, the tiles and the rows.
    /// In a finished job the restore outcome is lowered by the item's verification: a
    /// failed check makes it Failed; verified with warnings, unverified, missing from the
    /// verification, or no verification at all gives Completed with Warnings at best.
    /// Restore failures stay Failed and skipped items need no check. In a job that did
    /// not finish, the restore outcome is shown as recorded.
    pub fn reported_outcome(&self, item: &ReportItem) -> Option<CompletionState> {
        let outcome = item.outcome?;
        if !self.finished() {
            return Some(outcome);
        }
        let checked = self.verification.as_ref().and_then(|v| {
            v.items
                .iter()
                .find(|(id, _)| *id == item.id)
                .map(|(_, status)| *status)
        });
        Some(match (outcome, checked) {
            (CompletionState::Skipped | CompletionState::Failed, _) => outcome,
            (_, Some(ItemVerification::Failed)) => CompletionState::Failed,
            (_, Some(ItemVerification::Passed)) => outcome,
            _ => CompletionState::CompletedWithWarnings,
        })
    }

    fn finished(&self) -> bool {
        matches!(
            self.state,
            JobState::Completed | JobState::CompletedWithWarnings
        )
    }

    pub fn counts(&self) -> ItemCounts {
        let mut counts = ItemCounts::default();
        let outcomes = self
            .items
            .iter()
            .map(|item| self.reported_outcome(item))
            .chain(self.unsupported.iter().map(|item| item.outcome));
        for outcome in outcomes {
            let slot = match outcome {
                Some(CompletionState::Completed) => &mut counts.completed,
                Some(CompletionState::CompletedWithWarnings) => &mut counts.with_warnings,
                Some(CompletionState::Failed) => &mut counts.failed,
                Some(CompletionState::Skipped) => &mut counts.skipped,
                Some(CompletionState::Unsupported) => &mut counts.unsupported,
                Some(CompletionState::Cancelled) | None => &mut counts.not_finished,
            };
            *slot += 1;
        }
        counts
    }
}

fn report_dependency(d: &Dependency) -> ReportDependency {
    ReportDependency {
        id: d.id().to_owned(),
        name: d.name().to_owned(),
        status: d.status(),
        decision: d.decision(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole, TrustState};
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::MigrationMethod;
    use crate::domain::entities::migration_plan::MigrationPlan;
    use std::time::UNIX_EPOCH;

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

    fn chosen(id: &str, choice: MethodChoice) -> MigrationItem {
        let mut item = MigrationItem::new(
            format!("app:{id}"),
            id,
            SupportLevel::Full,
            vec![MigrationMethod::FileBased],
            None,
            "",
        )
        .expect("valid item");
        item.choose(choice).expect("offered");
        item
    }

    fn driver() -> MigrationItem {
        MigrationItem::new(
            "app:driver",
            "Driver",
            SupportLevel::Unsupported,
            vec![],
            None,
            "fixture note",
        )
        .expect("valid item")
    }

    /// A running job over items a, b, c (c skipped) with one installed dependency.
    fn running_job() -> MigrationJob {
        let copy = MethodChoice::Migrate(MigrationMethod::FileBased);
        let mut dep = Dependency::new(
            "rt",
            "Runtime",
            vec![item_id("a")],
            DependencyStatus::Missing,
            "",
        )
        .expect("valid");
        dep.decide(DependencyDecision::Install).expect("missing");
        let plan = MigrationPlan {
            source: device("old", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items: vec![
                chosen("a", copy),
                chosen("b", copy),
                chosen("c", MethodChoice::Skip),
            ],
            dependencies: vec![dep],
            conflicts: vec![],
            include_secrets: false,
            backup: Default::default(),
        };
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan,
            &snapshot_of_apps("old", &["a", "b"]),
        )
        .expect("ready");
        job.advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
        job
    }

    #[test]
    fn finished_job_report_counts_every_item() {
        let mut job = running_job();
        job.record(&item_id("a"), CompletionState::Completed)
            .expect("running");
        job.record(&item_id("b"), CompletionState::Failed)
            .expect("running");
        job.record(&item_id("c"), CompletionState::Skipped)
            .expect("running");
        job.finish(UNIX_EPOCH).expect("all recorded");

        let report = MigrationReport::new(&job, &[driver()], None, None).expect("valid");
        assert_eq!(report.state, JobState::CompletedWithWarnings);
        // Without a verification, item a is not shown as Completed.
        assert_eq!(
            report.counts(),
            ItemCounts {
                completed: 0,
                with_warnings: 1,
                failed: 1,
                skipped: 1,
                unsupported: 1,
                not_finished: 0,
            }
        );
        assert_eq!(report.unsupported[0].id, item_id("driver"));
        assert_eq!(
            report.dependencies,
            [ReportDependency {
                id: "rt".to_owned(),
                name: "Runtime".to_owned(),
                status: DependencyStatus::Missing,
                decision: Some(DependencyDecision::Install),
            }]
        );
        assert_eq!(
            report.items[2].choice,
            Some(MethodChoice::Skip),
            "methods are reported"
        );
    }

    #[test]
    fn cancelled_job_reports_unfinished_items() {
        let mut job = running_job();
        job.record(&item_id("a"), CompletionState::Completed)
            .expect("running");
        job.advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("allowed");

        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!(report.state, JobState::Cancelled);
        let counts = report.counts();
        assert_eq!((counts.completed, counts.not_finished), (1, 2));
        assert_eq!(report.items[1].outcome, None);
    }

    fn finished(a: CompletionState, b: CompletionState) -> MigrationJob {
        let mut job = running_job();
        job.record(&item_id("a"), a).expect("running");
        job.record(&item_id("b"), b).expect("running");
        job.record(&item_id("c"), CompletionState::Skipped)
            .expect("running");
        job.finish(UNIX_EPOCH).expect("all recorded");
        job
    }

    fn checked(a: ItemVerification, b: ItemVerification) -> Option<VerificationResult> {
        Some(VerificationResult {
            items: vec![
                (item_id("a"), a),
                (item_id("b"), b),
                (item_id("c"), ItemVerification::Skipped),
            ],
        })
    }

    #[test]
    fn completed_needs_every_item_verified() {
        use CompletionState::{Completed, CompletedWithWarnings};
        use ItemVerification::{Failed, Passed, PassedWithWarnings, Unverified};
        let summary = |job: &MigrationJob, v| {
            MigrationReport::new(job, &[], None, v)
                .expect("valid")
                .summary()
        };
        let done = finished(Completed, Completed);
        assert_eq!(done.state(), JobState::Completed);
        assert_eq!(summary(&done, checked(Passed, Passed)), JobState::Completed);
        assert_eq!(summary(&done, None), JobState::CompletedWithWarnings);
        for weaker in [PassedWithWarnings, Unverified] {
            assert_eq!(
                summary(&done, checked(Passed, weaker)),
                JobState::CompletedWithWarnings,
                "{weaker:?}"
            );
        }
        assert_eq!(
            summary(&done, checked(Passed, Failed)),
            JobState::CompletedWithWarnings
        );
        assert_eq!(summary(&done, checked(Failed, Failed)), JobState::Failed);
        let only_a = Some(VerificationResult {
            items: vec![(item_id("a"), Passed)],
        });
        assert_eq!(summary(&done, only_a), JobState::CompletedWithWarnings);

        // A skipped item needs no check.
        let without_c = Some(VerificationResult {
            items: vec![(item_id("a"), Passed), (item_id("b"), Passed)],
        });
        assert_eq!(summary(&done, without_c), JobState::Completed);

        // A restore failure stays a failure, whatever the check says.
        let mixed = finished(Completed, CompletionState::Failed);
        assert_eq!(
            summary(&mixed, checked(Failed, Unverified)),
            JobState::Failed
        );
        assert_eq!(
            summary(&mixed, checked(Passed, Passed)),
            JobState::CompletedWithWarnings
        );
        let warned = finished(CompletedWithWarnings, CompletedWithWarnings);
        assert_eq!(
            summary(&warned, checked(Passed, Passed)),
            JobState::CompletedWithWarnings
        );
    }

    #[test]
    fn tiles_count_the_reported_outcomes() {
        use ItemVerification::{Passed, Unverified};
        let done = finished(CompletionState::Completed, CompletionState::Completed);
        let report =
            MigrationReport::new(&done, &[], None, checked(Passed, Unverified)).expect("valid");
        assert_eq!(report.summary(), JobState::CompletedWithWarnings);
        let counts = report.counts();
        assert_eq!(
            (counts.completed, counts.with_warnings, counts.skipped),
            (1, 1, 1)
        );
        assert_eq!(
            report.reported_outcome(&report.items[1]),
            Some(CompletionState::CompletedWithWarnings)
        );
    }

    #[test]
    fn an_unfinished_job_keeps_its_state() {
        let mut job = running_job();
        job.advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("allowed");
        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!(report.summary(), JobState::Cancelled);
        let failed = finished(CompletionState::Failed, CompletionState::Failed);
        let report = MigrationReport::new(
            &failed,
            &[],
            None,
            checked(ItemVerification::Passed, ItemVerification::Passed),
        )
        .expect("valid");
        assert_eq!(report.summary(), JobState::Failed);
    }

    #[test]
    fn the_report_carries_the_job_times() {
        let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            running_job().plan().clone(),
            &snapshot_of_apps("old", &["a", "b"]),
        )
        .expect("ready");
        job.advance(JobState::Preparing, at(1)).expect("allowed");
        job.advance(JobState::Running, at(100)).expect("allowed");
        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!((report.started_at, report.ended_at), (Some(at(100)), None));
        assert_eq!(report.duration(), None, "not ended");

        job.advance(JobState::Cancelled, at(160)).expect("allowed");
        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!(report.ended_at, Some(at(160)));
        assert_eq!(report.duration(), Some(Duration::from_secs(60)));
    }

    #[test]
    fn a_clock_that_moved_back_gives_no_duration() {
        let mut job = running_job();
        job.advance(JobState::Cancelled, UNIX_EPOCH)
            .expect("allowed");
        let mut report = MigrationReport::new(&job, &[], None, None).expect("valid");
        report.started_at = Some(UNIX_EPOCH + Duration::from_secs(5));
        assert_eq!(report.duration(), None);
    }

    #[test]
    fn the_report_carries_the_job_transfer() {
        use crate::domain::entities::transfer_session::ChannelSecurity;
        let job = running_job();
        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!(report.transfer, None);

        let mut transfer = TransferSession::new(
            "t1",
            job.id().clone(),
            TransferMethod::Lan,
            ChannelSecurity::AuthenticatedEncrypted,
            100,
        )
        .expect("secure channel");
        transfer.record_progress(40).expect("in progress");
        transfer.interrupt().expect("in progress");
        let report = report.with_transfer(&transfer).expect("same job");
        assert_eq!(
            report.transfer,
            Some(ReportTransfer {
                method: TransferMethod::Lan,
                state: TransferState::Interrupted,
                transferred_bytes: 40,
                total_bytes: 100,
            })
        );

        let other = TransferSession::new(
            "t2",
            JobId::new("MX-9").expect("valid id"),
            TransferMethod::RemovableStorage,
            ChannelSecurity::Unprotected,
            1,
        )
        .expect("local");
        assert_eq!(
            report.with_transfer(&other),
            Err(ReportError::OtherJob("t2".to_owned()))
        );
    }

    fn restored(announcement: ReportAnnouncement) -> ReportRestore {
        ReportRestore {
            items: vec![(item_id("a"), RestoreResult::Written)],
            not_installed: vec![],
            announcement,
        }
    }

    #[test]
    fn restore_results_name_only_planned_items() {
        let job = running_job();
        let report = MigrationReport::new(&job, &[], None, None).expect("valid");
        assert_eq!(report.restore, None);
        let mut stray = restored(ReportAnnouncement::Sent);
        stray
            .items
            .push((item_id("x"), RestoreResult::AlreadyPresent));
        assert_eq!(
            report.clone().with_restore(stray),
            Err(ReportError::NotInPlan(item_id("x")))
        );
        let report = report
            .with_restore(restored(ReportAnnouncement::Sent))
            .expect("planned");
        assert_eq!(report.restore, Some(restored(ReportAnnouncement::Sent)));
    }

    #[test]
    fn a_failed_announcement_is_never_full_success() {
        use ItemVerification::Passed;
        let done = finished(CompletionState::Completed, CompletionState::Completed);
        let report = |announcement| {
            MigrationReport::new(&done, &[], None, checked(Passed, Passed))
                .expect("valid")
                .with_restore(restored(announcement))
                .expect("planned")
                .summary()
        };
        assert_eq!(report(ReportAnnouncement::Sent), JobState::Completed);
        assert_eq!(report(ReportAnnouncement::NotNeeded), JobState::Completed);
        assert_eq!(
            report(ReportAnnouncement::Failed("not told".to_owned())),
            JobState::CompletedWithWarnings
        );
        // It never lifts a headline that failed verification.
        let summary = MigrationReport::new(
            &done,
            &[],
            None,
            checked(ItemVerification::Failed, ItemVerification::Failed),
        )
        .expect("valid")
        .with_restore(restored(ReportAnnouncement::Failed("not told".to_owned())))
        .expect("planned")
        .summary();
        assert_eq!(summary, JobState::Failed);
    }

    #[test]
    fn supported_item_cannot_be_listed_as_unsupported() {
        let job = running_job();
        let supported = chosen("x", MethodChoice::Skip);
        assert_eq!(
            MigrationReport::new(&job, &[supported], None, None),
            Err(ReportError::NotUnsupported(item_id("x")))
        );
    }
}
