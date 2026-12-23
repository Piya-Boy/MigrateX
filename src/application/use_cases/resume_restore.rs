//! Resuming an interrupted restore from its stored checkpoint, recorded in the
//! security audit log (`SECURITY.md` §14: never resume an unverified job
//! automatically; record recovery events). The checkpoint is validated against the
//! job and the destination as it is now before anything runs, and the user's
//! approval to restore this package to this destination is a parameter: the
//! confirmation that offers the resume belongs to the caller (item 16).

use std::io::Write;
use std::time::SystemTime;

use crate::domain::entities::checkpoint::Checkpoint;
use crate::domain::entities::device::Device;
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::entities::package::Package;
use crate::infrastructure::logging::audit::{AuditError, AuditLog, SecurityEvent};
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
    /// Git's files, with the keeper the first run used (`back_up_restore`).
    pub git: Option<GitRestore<'a>>,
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
    } = inputs;
    match validate(checkpoint, job, destination) {
        Ok(_verified) => {}
        Err(problems) => return Err(ResumeProblem::Checkpoint(problems)),
    }
    let report = match restore::resume_restore(job, package, approval, variables, git, store) {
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
    use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole, TrustState};
    use crate::domain::entities::inventory::ComponentValue;
    use crate::domain::value_objects::job_state::JobState;
    use crate::infrastructure::logging::audit::{ChainEnd, verify};
    use crate::migration::engine::restore::tests as fixtures;
    use crate::platform::abstraction::StoreError;
    use std::collections::HashMap;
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

    #[test]
    fn a_rollback_after_a_resume_is_partial() {
        use crate::application::use_cases::roll_back_restore::roll_back;
        use crate::domain::value_objects::completion_state::CompletionState;
        use crate::migration::engine::restore::RollbackResult;

        // What was recorded before the interruption, and whether a rollback can
        // then be complete: nothing was changed for a skipped item.
        for (recorded, complete) in [
            (CompletionState::Completed, false),
            (CompletionState::Failed, false),
            (CompletionState::Skipped, true),
        ] {
            let mut job = fixtures::running(fixtures::plan());
            job.record(&fixtures::id("var:path"), recorded)
                .expect("recorded");
            let checkpoint = job.checkpoint(UNIX_EPOCH).expect("running");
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
                },
                &mut store,
                &mut log,
                UNIX_EPOCH,
            )
            .expect("resumed");
            let undone = roll_back(job.id(), &done.report, &mut store, &mut log, UNIX_EPOCH);
            assert_eq!(undone.report.is_complete(), complete, "{recorded:?}");
            let listed = undone
                .report
                .items
                .iter()
                .any(|(_, r)| *r == RollbackResult::NotUndone);
            assert_eq!(listed, !complete, "{recorded:?}");
            assert!(store.0.is_empty(), "what the resume wrote is undone");
        }
    }

    #[test]
    fn a_restore_gate_refuses_with_its_own_error() {
        let (mut job, checkpoint) = interrupted();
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
