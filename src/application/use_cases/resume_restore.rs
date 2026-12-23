//! Resuming an interrupted restore from its stored checkpoint, recorded in the
//! security audit log (`SECURITY.md` §14: never resume an unverified job
//! automatically; record recovery events). The checkpoint is validated against the
//! job and the destination as it is now before anything runs, and the user's
//! approval to restore this package to this destination is a parameter: the
//! confirmation that offers the resume belongs to the caller (item 16).

use std::io::Write;
use std::time::SystemTime;

use crate::application::use_cases::back_up_restore::{BackedUpStore, GitFiles, RestoreBackup};
use crate::domain::entities::checkpoint::Checkpoint;
use crate::domain::entities::device::Device;
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::entities::package::Package;
use crate::infrastructure::logging::audit::{AuditError, AuditLog, SecurityEvent};
use crate::migration::engine::git_files::Original;
use crate::migration::engine::restore::VariablePayload;
use crate::migration::engine::restore::{
    self, GitRestore, ItemResult, RestoreApproval, RestoreError, RestoreReport,
};
use crate::platform::abstraction::VariableStore;
use crate::recovery::checkpoint::{RecoveryProblem, validate};

/// Why the resume did not start. The checkpoint problems are all of them at once;
/// a restore error names the gate that refused. Nothing was written.
#[derive(Debug)]
pub enum ResumeProblem {
    Checkpoint(Vec<RecoveryProblem>),
    Restore(RestoreError),
}

/// What the resume did, and whether the audit log recorded it. A resume the log
/// missed has still happened: the caller must tell the user.
#[derive(Debug)]
pub struct Resumed {
    pub report: RestoreReport,
    pub recorded: Result<(), AuditError>,
}

/// What the resume writes, as the caller gathered it. Every field is a value the
/// restore engine itself takes; this carries them as one.
pub struct ResumeInputs<'a> {
    /// The stored checkpoint, read back by the persistence store.
    pub checkpoint: Checkpoint,
    /// The job's destination as it is now.
    pub destination: &'a Device,
    pub package: &'a Package,
    pub approval: &'a RestoreApproval,
    pub variables: &'a [VariablePayload],
    pub git: Option<GitFiles<'a>>,
    /// The job's backup, the one the first run used: the resume writes through it.
    pub backup: &'a RestoreBackup<'a>,
}

/// Validates the checkpoint, resumes the restore, records the event. A checkpoint
/// that does not fit the job or the destination refuses the whole resume before
/// anything is written; the problems are returned, all of them at once.
pub fn resume_restore<W: Write>(
    job: &mut MigrationJob,
    inputs: ResumeInputs<'_>,
    store: &mut dyn VariableStore,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> Result<Resumed, ResumeProblem> {
    let ResumeInputs {
        checkpoint,
        destination,
        package,
        approval,
        variables,
        git,
        backup,
    } = inputs;
    match validate(checkpoint, job, destination) {
        Ok(_verified) => {}
        Err(problems) => return Err(ResumeProblem::Checkpoint(problems)),
    }
    let mut keep = |original: Original<'_>| backup.keep(original);
    let git = git.map(|git| GitRestore {
        profile: git.profile,
        files: git.files,
        environment: git.environment,
        keep: &mut keep,
    });
    let mut store = BackedUpStore {
        inner: store,
        backup,
    };
    let report = match restore::resume_restore(job, package, approval, variables, git, &mut store) {
        Ok(report) => report,
        Err(e) => return Err(ResumeProblem::Restore(e)),
    };
    let skipped = report
        .items
        .iter()
        .filter(|r| r.result == ItemResult::AlreadyRestored)
        .count();
    let event = SecurityEvent::RestoreResumed {
        job: job.id().as_str().to_owned(),
        items: skipped,
    };
    Ok(Resumed {
        recorded: log.record(at, &event),
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::backup_registry::BackupStore;
    use crate::application::use_cases::roll_back_restore::roll_back;
    use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole, TrustState};
    use crate::domain::entities::inventory::ComponentValue;
    use crate::domain::value_objects::job_state::JobState;
    use crate::infrastructure::logging::audit::{ChainEnd, verify};
    use crate::migration::engine::restore::tests as fixtures;
    use crate::migration::engine::restore::{Announcement, RollbackReport, RollbackResult};
    use crate::platform::abstraction::StoreError;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, UNIX_EPOCH};

    #[derive(Default)]
    struct Store(HashMap<String, ComponentValue>);

    impl VariableStore for Store {
        fn read_variable(&self, name: &str) -> Result<Option<ComponentValue>, StoreError> {
            Ok(self.0.get(name).cloned())
        }
        fn write_variable(&mut self, name: &str, value: &ComponentValue) -> Result<(), StoreError> {
            self.0.insert(name.to_owned(), value.clone());
            Ok(())
        }
        fn remove_variable(&mut self, name: &str) -> Result<(), StoreError> {
            self.0.remove(name);
            Ok(())
        }
        fn announce_changes(&mut self) -> Result<(), StoreError> {
            Ok(())
        }
    }

    fn destination() -> Device {
        Device {
            id: DeviceId::new("new-pc").expect("id"),
            name: "new-pc".to_owned(),
            role: DeviceRole::Destination,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    /// A running job with one variable already recorded, and its checkpoint.
    fn interrupted() -> (MigrationJob, Checkpoint) {
        let mut job = fixtures::running(fixtures::plan());
        job.record(
            &fixtures::id("var:path"),
            crate::domain::value_objects::completion_state::CompletionState::Completed,
        )
        .expect("recorded");
        let checkpoint = job
            .checkpoint(UNIX_EPOCH + Duration::from_secs(5))
            .expect("running");
        (job, checkpoint)
    }

    fn entries(log: AuditLog<Vec<u8>>) -> Vec<String> {
        let bytes = log.into_inner();
        verify(bytes.as_slice()).expect("chain holds");
        String::from_utf8(bytes)
            .expect("ascii")
            .lines()
            .map(|l| l.split('\t').skip(2).take(3).collect::<Vec<_>>().join(" "))
            .collect()
    }

    #[test]
    fn a_validated_checkpoint_resumes_and_is_recorded() {
        let (mut job, checkpoint) = interrupted();
        let backups = Backups::new();
        let backup = backups.of(&job);
        let mut store = Store::default();
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let done = resume_restore(
            &mut job,
            ResumeInputs {
                checkpoint,
                destination: &destination(),
                package: &fixtures::package(),
                approval: &fixtures::approval(),
                variables: &fixtures::payloads(),
                git: None,
                backup: &backup,
            },
            &mut store,
            &mut log,
            UNIX_EPOCH + Duration::from_secs(9),
        )
        .expect("resumed");
        // The recorded variable was not written again; the other two were.
        assert_eq!(store.0.len(), 2);
        assert!(store.0.contains_key("EDITOR"));
        assert!(store.0.contains_key("LANG"));
        assert!(
            done.report
                .items
                .iter()
                .any(|r| r.result == ItemResult::AlreadyRestored)
        );
        // The event is in the log, and the chain still verifies.
        assert!(done.recorded.is_ok(), "the log took the event");
        let lines = entries(log);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("restore-resumed"), "{}", lines[0]);
        assert!(lines[0].contains("j1"), "{}", lines[0]);
    }

    /// Where a test's backups go.
    struct Backups {
        folder: tempfile::TempDir,
        registry: Mutex<BackupStore>,
    }

    impl Backups {
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("dir");
            let registry = Mutex::new(BackupStore::new(folder.path()).expect("registry"));
            Self { folder, registry }
        }

        fn of(&self, job: &MigrationJob) -> RestoreBackup<'_> {
            RestoreBackup::new(&self.registry, self.folder.path(), job, UNIX_EPOCH).expect("backup")
        }
    }

    fn text(s: &str) -> ComponentValue {
        ComponentValue::Text(s.to_owned())
    }

    fn resume(
        job: &mut MigrationJob,
        backup: &RestoreBackup<'_>,
        store: &mut Store,
    ) -> RestoreReport {
        let checkpoint = job.checkpoint(UNIX_EPOCH).expect("running");
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        resume_restore(
            job,
            ResumeInputs {
                checkpoint,
                destination: &destination(),
                package: &fixtures::package(),
                approval: &fixtures::approval(),
                variables: &fixtures::payloads(),
                git: None,
                backup,
            },
            store,
            &mut log,
            UNIX_EPOCH,
        )
        .expect("resumed")
        .report
    }

    fn saved(_: &MigrationJob) -> Result<(), ()> {
        Ok(())
    }

    fn undo(
        job: &mut MigrationJob,
        report: &RestoreReport,
        backup: &RestoreBackup<'_>,
        store: &mut Store,
    ) -> RollbackReport {
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        roll_back(
            job,
            Some(report),
            backup,
            store,
            &mut log,
            UNIX_EPOCH,
            saved,
        )
        .expect("saved")
        .report
    }

    /// A rollback after a crash or restart: no restore report is left.
    fn undo_without_report(
        job: &mut MigrationJob,
        backup: &RestoreBackup<'_>,
        store: &mut Store,
    ) -> RollbackReport {
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        roll_back(job, None, backup, store, &mut log, UNIX_EPOCH, saved)
            .expect("saved")
            .report
    }

    /// The first run's write of `name`, which stopped before its outcome was saved.
    fn write_then_stop(backup: &RestoreBackup<'_>, store: &mut Store, name: &str, value: &str) {
        BackedUpStore {
            inner: store,
            backup,
        }
        .write_variable(name, &text(value))
        .expect("written");
    }

    #[test]
    fn a_write_made_before_the_interruption_is_undone_after_the_resume() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        write_then_stop(&backup, &mut store, "EDITOR", "code");

        let report = resume(&mut job, &backup, &mut store);
        assert!(
            report
                .items
                .iter()
                .any(|i| i.result == ItemResult::AlreadyPresent)
        );
        let undone = undo(&mut job, &report, &backup, &mut store);
        assert!(undone.is_complete(), "{undone:?}");
        assert!(store.0.is_empty(), "nothing was there before");
    }

    #[test]
    fn a_rollback_returns_what_the_resume_replaced() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        store.0.insert("PATH".to_owned(), text(r"C:\old"));
        write_then_stop(&backup, &mut store, "PATH", r"C:\old;C:\tools");
        // The user's own edit between the interruption and the resume.
        store.0.insert("PATH".to_owned(), text(r"C:\mine"));

        let report = resume(&mut job, &backup, &mut store);
        assert_ne!(store.0["PATH"], text(r"C:\mine"), "merged again");
        let undone = undo(&mut job, &report, &backup, &mut store);
        assert!(undone.is_complete(), "{undone:?}");
        assert_eq!(store.0.len(), 1);
        assert_eq!(store.0["PATH"], text(r"C:\mine"));
    }

    #[test]
    fn an_edit_after_the_restore_is_left_alone() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        let report = resume(&mut job, &backup, &mut store);
        store.0.insert("EDITOR".to_owned(), text("nano"));

        let undone = undo(&mut job, &report, &backup, &mut store);
        assert!(!undone.is_complete());
        assert_eq!(store.0.len(), 1);
        assert_eq!(store.0["EDITOR"], text("nano"));
    }

    #[test]
    fn an_unreadable_newest_record_is_not_replaced_by_an_older_one() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        write_then_stop(&backup, &mut store, "EDITOR", "old");
        let records = backups
            .folder
            .path()
            .join("backups/job-j1/variables/records");
        let names = |records: &std::path::Path| -> Vec<std::path::PathBuf> {
            std::fs::read_dir(records)
                .expect("records")
                .map(|e| e.expect("entry").path())
                .collect()
        };
        let older = names(&records);
        write_then_stop(&backup, &mut store, "EDITOR", "code");
        let newest: Vec<_> = names(&records)
            .into_iter()
            .filter(|path| !older.contains(path))
            .collect();
        assert_eq!(newest.len(), 1);
        std::fs::write(&newest[0], b"damaged").expect("damaged");

        let report = resume(&mut job, &backup, &mut store);
        let undone = undo(&mut job, &report, &backup, &mut store);
        assert!(!undone.is_complete());
        assert_eq!(store.0["EDITOR"], text("code"), "left as it is");
    }

    #[test]
    fn a_write_that_missed_the_backup_is_reported_not_undone() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        let report = resume(&mut job, &backup, &mut store);
        // The same report against a job folder that holds no records.
        let elsewhere = Backups::new();
        let kept = elsewhere.of(&job);
        let undone = undo(&mut job, &report, &kept, &mut store);
        assert!(!undone.is_complete());
        assert_eq!(store.0.len(), 3);
    }

    #[test]
    fn a_rollback_after_a_resume_without_backups_is_partial() {
        use crate::domain::value_objects::completion_state::CompletionState;

        // What was recorded before the interruption, and whether a rollback can
        // then be complete: nothing was changed for a skipped item.
        for (recorded, complete) in [
            (CompletionState::Completed, false),
            (CompletionState::Failed, false),
            (CompletionState::Skipped, true),
        ] {
            let backups = Backups::new();
            let mut plan = fixtures::plan();
            plan.backup.before_overwrite = false;
            let mut job = fixtures::running(plan);
            job.record(&fixtures::id("var:path"), recorded)
                .expect("recorded");
            let backup = backups.of(&job);
            let mut store = Store::default();
            // LANG is already there: the interrupted run may have written it.
            store.0.insert("LANG".to_owned(), text("th_TH"));
            let report = resume(&mut job, &backup, &mut store);
            let undone = undo(&mut job, &report, &backup, &mut store);
            assert!(!undone.is_complete(), "{recorded:?}");
            let not_undone: Vec<_> = undone
                .items
                .iter()
                .filter(|(_, r)| *r == RollbackResult::NotUndone)
                .map(|(i, _)| i.clone())
                .collect();
            assert!(not_undone.contains(&fixtures::id("var:lang")));
            assert_eq!(
                not_undone.contains(&fixtures::id("var:path")),
                !complete,
                "{recorded:?}"
            );
            assert_eq!(store.0.len(), 1, "what the resume wrote is undone");
        }
    }

    #[test]
    fn a_write_is_undone_after_a_crash_without_a_resume() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let mut store = Store::default();
        write_then_stop(&backups.of(&job), &mut store, "EDITOR", "code");

        let kept = backups.of(&job);
        let undone = undo_without_report(&mut job, &kept, &mut store);
        assert!(undone.is_complete(), "{undone:?}");
        assert_eq!(undone.items.len(), 1);
        assert_eq!(undone.announcement, Announcement::Sent);
        assert!(store.0.is_empty());
    }

    #[test]
    fn a_finished_restore_is_undone_after_its_report_is_gone() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let mut store = Store::default();
        let backup = backups.of(&job);
        resume(&mut job, &backup, &mut store);
        assert_eq!(store.0.len(), 3);

        let kept = backups.of(&job);
        let undone = undo_without_report(&mut job, &kept, &mut store);
        assert!(undone.is_complete(), "{undone:?}");
        assert!(store.0.is_empty());
    }

    #[test]
    fn without_backups_or_a_report_nothing_written_is_called_undone() {
        use crate::domain::value_objects::completion_state::CompletionState;

        let backups = Backups::new();
        let mut plan = fixtures::plan();
        plan.backup.before_overwrite = false;
        let mut job = fixtures::running(plan);
        job.record(&fixtures::id("var:path"), CompletionState::Skipped)
            .expect("recorded");
        job.record(&fixtures::id("var:editor"), CompletionState::Completed)
            .expect("recorded");
        let mut store = Store::default();

        // LANG has no outcome: the app may have stopped after writing it.
        let kept = backups.of(&job);
        let undone = undo_without_report(&mut job, &kept, &mut store);
        let mut listed: Vec<_> = undone.items.iter().map(|(i, _)| i.clone()).collect();
        listed.sort_by_key(|i| i.as_str().to_owned());
        assert_eq!(
            listed,
            [fixtures::id("var:editor"), fixtures::id("var:lang")]
        );
        assert!(!undone.is_complete());
    }

    #[test]
    fn git_files_are_not_called_undone_without_a_report() {
        use crate::domain::entities::conflict::ConflictResolution;
        use crate::domain::value_objects::completion_state::CompletionState;
        use crate::migration::engine::restore::tests::git;

        let backups = Backups::new();
        for (recorded, listed) in [
            (None, 1),
            (Some(CompletionState::Completed), 1),
            (Some(CompletionState::Skipped), 0),
        ] {
            let mut job = git::job(Some(ConflictResolution::Overwrite));
            if let Some(recorded) = recorded {
                job.record(&job.plan().items[0].id().clone(), recorded)
                    .expect("recorded");
            }
            let kept = backups.of(&job);
            let undone = undo_without_report(&mut job, &kept, &mut Store::default());
            assert_eq!(undone.items.len(), listed, "{recorded:?}");
            assert_eq!(undone.is_complete(), listed == 0, "{recorded:?}");
        }
    }

    #[test]
    fn a_rolled_back_job_cannot_be_resumed() {
        let backups = Backups::new();
        let (mut job, checkpoint) = interrupted();
        let backup = backups.of(&job);
        let mut store = Store::default();
        write_then_stop(&backup, &mut store, "EDITOR", "code");
        undo_without_report(&mut job, &backup, &mut store);
        assert_eq!(job.state(), JobState::Cancelled);

        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let refused = resume_restore(
            &mut job,
            ResumeInputs {
                checkpoint,
                destination: &destination(),
                package: &fixtures::package(),
                approval: &fixtures::approval(),
                variables: &fixtures::payloads(),
                git: None,
                backup: &backup,
            },
            &mut store,
            &mut log,
            UNIX_EPOCH,
        );
        assert!(matches!(refused, Err(ResumeProblem::Restore(_))));
        assert!(store.0.is_empty());
    }

    #[test]
    fn nothing_is_undone_until_the_cancelled_job_is_saved() {
        let backups = Backups::new();
        let (mut job, _) = interrupted();
        let backup = backups.of(&job);
        let mut store = Store::default();
        write_then_stop(&backup, &mut store, "EDITOR", "code");
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        // Twice: the second try finds the job cancelled already and still saves.
        for _ in 0..2 {
            let refused = roll_back(
                &mut job,
                None,
                &backup,
                &mut store,
                &mut log,
                UNIX_EPOCH,
                |job: &MigrationJob| Err(job.state()),
            );
            assert_eq!(refused.expect_err("not saved"), JobState::Cancelled);
            assert_eq!(store.0["EDITOR"], text("code"));
        }
        assert!(entries(log).is_empty(), "no rollback to record");
    }

    #[test]
    fn a_rollback_that_stopped_partway_is_finished_by_running_it_again() {
        let backups = Backups::new();
        let mut job = fixtures::running(fixtures::plan());
        let backup = backups.of(&job);
        let mut store = Store::default();
        write_then_stop(&backup, &mut store, "PATH", r"C:\tools");
        write_then_stop(&backup, &mut store, "EDITOR", "code");
        undo_without_report(&mut job, &backup, &mut store);
        // As if the app had stopped before the second value was put back.
        store.0.insert("PATH".to_owned(), text(r"C:\tools"));

        let again = undo_without_report(&mut job, &backup, &mut store);
        assert!(again.is_complete(), "{again:?}");
        assert!(store.0.is_empty());
    }

    #[test]
    fn a_restore_gate_refuses_with_its_own_error() {
        let (mut job, checkpoint) = interrupted();
        let backups = Backups::new();
        let backup = backups.of(&job);
        // The approval names another package: the restore gate, not the checkpoint.
        let other = crate::migration::engine::restore::RestoreApproval::new(
            "p2",
            DeviceId::new("new-pc").expect("id"),
        );
        let mut store = Store::default();
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let refused = resume_restore(
            &mut job,
            ResumeInputs {
                checkpoint,
                destination: &destination(),
                package: &fixtures::package(),
                approval: &other,
                variables: &fixtures::payloads(),
                git: None,
                backup: &backup,
            },
            &mut store,
            &mut log,
            UNIX_EPOCH,
        )
        .expect_err("refused");
        assert!(matches!(
            refused,
            ResumeProblem::Restore(crate::migration::engine::restore::RestoreError::NotApproved)
        ));
        assert!(store.0.is_empty());
        assert_eq!(entries(log).len(), 0);
    }

    #[test]
    fn a_checkpoint_for_another_job_refuses_before_anything_runs() {
        let (mut job, _) = interrupted();
        let backups = Backups::new();
        let backup = backups.of(&job);
        // A checkpoint of a job that does not exist here.
        let other = crate::domain::entities::checkpoint::Checkpoint::from_stored(
            crate::domain::entities::migration_job::JobId::new("j2").expect("id"),
            DeviceId::new("new-pc").expect("id"),
            JobState::Paused,
            Vec::new(),
            UNIX_EPOCH,
        )
        .expect("readable");
        let mut store = Store::default();
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let refused = resume_restore(
            &mut job,
            ResumeInputs {
                checkpoint: other,
                destination: &destination(),
                package: &fixtures::package(),
                approval: &fixtures::approval(),
                variables: &fixtures::payloads(),
                git: None,
                backup: &backup,
            },
            &mut store,
            &mut log,
            UNIX_EPOCH,
        )
        .expect_err("refused");
        assert!(matches!(refused, ResumeProblem::Checkpoint(problems) if !problems.is_empty()));
        assert!(store.0.is_empty(), "nothing was written");
        assert_eq!(entries(log).len(), 0, "nothing was recorded");
    }
}
