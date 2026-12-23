//! Rolling a restore back at the user's request, recorded in the security audit log
//! (`SECURITY.md` §14: record rollback events). The rollback itself is the engine's
//! (`migration::engine::restore::roll_back`); this records it once it has run, as
//! complete or partial. Asking the user first, behind a confirmation dialog, is the
//! caller's (item 16).
//!
//! A variable is undone from the job's own record of what it last wrote, which is on
//! disk: it needs no restore report, so it works after a crash or a restart. With
//! backups off the report is all there is, and without it nothing that may have been
//! written is called undone.
//!
//! A rollback ends the job: one still going is cancelled, and saved, before anything
//! is undone. A resume would otherwise skip the items with recorded outcomes although
//! their values are gone. A rollback that stopped partway is run again.

use std::io::Write;
use std::time::SystemTime;

use crate::application::use_cases::back_up_restore::RestoreBackup;
use crate::domain::entities::configuration::Configuration;
use crate::domain::entities::migration_item::{MethodChoice, MigrationItem, MigrationMethod};
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;
use crate::infrastructure::logging::audit::{AuditError, AuditLog, SecurityEvent};
use crate::migration::engine::restore::{
    self, Announcement, ItemResult, RestoreReport, RollbackReport, RollbackResult,
};
use crate::platform::abstraction::VariableStore;

/// What the rollback did, and whether the audit log recorded it. A rollback the log
/// missed has still happened: the caller must tell the user.
#[derive(Debug)]
pub struct RolledBack {
    pub report: RollbackReport,
    pub recorded: Result<(), AuditError>,
}

///
/// `save` keeps the job's state, and nothing is undone if it cannot.
pub fn roll_back<W: Write, E>(
    job: &mut MigrationJob,
    restored: Option<&RestoreReport>,
    backup: &RestoreBackup<'_>,
    store: &mut dyn VariableStore,
    log: &mut AuditLog<W>,
    at: SystemTime,
    save: impl FnOnce(&MigrationJob) -> Result<(), E>,
) -> Result<RolledBack, E> {
    if !job.state().is_terminal() {
        // Every state that is not terminal may be cancelled.
        job.advance(JobState::Cancelled, at)
            .expect("a job that has not ended can be cancelled");
    }
    // Saved every time: an earlier try may have cancelled it and failed to save.
    save(job)?;
    let report = match restored {
        Some(restored) if !backup.is_on() => from_report(restored, store),
        _ => from_job(job, restored, backup, store),
    };
    let event = SecurityEvent::RestoreRolledBack {
        job: job.id().as_str().to_owned(),
        complete: report.is_complete(),
    };
    Ok(RolledBack {
        recorded: log.record(at, &event),
        report,
    })
}

/// The job's plan undone, latest item first: each variable from its last recorded
/// change, and the rest as the report has it, or without one as not undone.
fn from_job(
    job: &MigrationJob,
    restored: Option<&RestoreReport>,
    backup: &RestoreBackup<'_>,
    store: &mut dyn VariableStore,
) -> RollbackReport {
    let method = |item: &MigrationItem| match item.choice() {
        Some(MethodChoice::Migrate(method)) => Some(method),
        _ => None,
    };
    let is_variable =
        |item: &MigrationItem| method(item) == Some(MigrationMethod::ConfigurationExportImport);
    let mut items = Vec::new();
    for planned in job.plan().items.iter().rev() {
        let id = planned.id();
        let reported = restored.and_then(|r| r.items.iter().find(|i| i.item == *id));
        // Without a report or a record, only a recorded skip says nothing was
        // written: the app may have stopped between a write and its outcome.
        let maybe_written = job.outcome(id) != Some(CompletionState::Skipped);
        let result = if is_variable(planned) {
            let name = planned.name();
            match backup.last_change(name) {
                Ok(Some(change)) => Some(restore::roll_back_variable(
                    name,
                    change.before.as_ref(),
                    &change.after,
                    store,
                )),
                // A write this job did not make through its backup: what it
                // replaced is not known here.
                Ok(None) if matches!(reported, Some(i) if matches!(i.result, ItemResult::Written { .. })) => {
                    Some(RollbackResult::NotUndone)
                }
                // Nothing was kept, so nothing was written.
                Ok(None) if backup.is_on() => None,
                Ok(None) => maybe_written.then_some(RollbackResult::NotUndone),
                Err(_) => Some(RollbackResult::NotUndone),
            }
        } else if restored.is_none() {
            // Git's files are the only other thing a restore writes.
            (method(planned) == Some(MigrationMethod::FileBased)
                && *id == Configuration::item_id()
                && maybe_written)
                .then_some(RollbackResult::NotUndone)
        } else {
            None
        };
        items.extend(result.map(|result| (id.clone(), result)));
    }
    if let Some(restored) = restored {
        let others = RestoreReport {
            items: restored
                .items
                .iter()
                .filter(|i| {
                    !job.plan()
                        .items
                        .iter()
                        .any(|p| *p.id() == i.item && is_variable(p))
                })
                .cloned()
                .collect(),
            not_installed: Vec::new(),
            announcement: Announcement::NotNeeded,
            resumed: restored.resumed,
        };
        items.extend(restore::roll_back(&others, store).items);
    }
    let changed = items
        .iter()
        .any(|(_, r)| matches!(r, RollbackResult::Restored | RollbackResult::Removed));
    RollbackReport {
        announcement: restore::announce(changed, store),
        items,
    }
}

/// The report's own rollback. After a resume, a value already there may be one the
/// interrupted run wrote, and nothing says what it replaced.
fn from_report(restored: &RestoreReport, store: &mut dyn VariableStore) -> RollbackReport {
    let mut report = restore::roll_back(restored, store);
    if restored.resumed {
        let unknown = restored
            .items
            .iter()
            .filter(|i| i.result == ItemResult::AlreadyPresent)
            .map(|i| (i.item.clone(), RollbackResult::NotUndone));
        report.items.extend(unknown);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::backup_registry::BackupStore;
    use crate::domain::entities::inventory::ComponentValue;
    use crate::domain::entities::migration_item::ItemId;
    use crate::infrastructure::logging::audit::{ChainEnd, verify};
    use crate::migration::engine::restore::tests as fixtures;
    use crate::migration::engine::restore::{Announcement, ItemReport, ItemResult, RollbackResult};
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

    fn text(s: &str) -> ComponentValue {
        ComponentValue::Text(s.to_owned())
    }

    /// A restore that wrote `GOPATH` (not set before) and `EDITOR` (was "vi").
    fn restored() -> RestoreReport {
        let written = |item: &str, name: &str, previous: Option<&str>, value: &str| ItemReport {
            item: ItemId::new(item).expect("id"),
            result: ItemResult::Written {
                name: name.to_owned(),
                previous: previous.map(text),
                written: text(value),
            },
            outcome: None,
        };
        RestoreReport {
            items: vec![
                written("env:gopath", "GOPATH", None, "C:\\go"),
                written("env:editor", "EDITOR", Some("vi"), "code"),
            ],
            not_installed: vec![],
            announcement: Announcement::Sent,
            resumed: false,
        }
    }

    /// The destination as the restore left it.
    fn after_restore() -> Store {
        let mut store = Store::default();
        store.0.insert("GOPATH".to_owned(), text("C:\\go"));
        store.0.insert("EDITOR".to_owned(), text("code"));
        store
    }

    /// A job that keeps no backups: the report is all a rollback has.
    fn job() -> MigrationJob {
        let mut plan = fixtures::plan();
        plan.backup.before_overwrite = false;
        fixtures::running_as("MX-7", plan)
    }

    fn saved(_: &MigrationJob) -> Result<(), ()> {
        Ok(())
    }

    /// Rolls back `job()`'s restore.
    fn run(
        store: &mut Store,
        log: &mut AuditLog<Vec<u8>>,
        at: std::time::SystemTime,
    ) -> RolledBack {
        let folder = tempfile::tempdir().expect("dir");
        let registry = Mutex::new(BackupStore::new(folder.path()).expect("registry"));
        let mut job = job();
        let backup =
            RestoreBackup::new(&registry, folder.path(), &job, UNIX_EPOCH).expect("backup");
        roll_back(&mut job, Some(&restored()), &backup, store, log, at, saved).expect("saved")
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
    fn a_complete_rollback_is_recorded_as_complete() {
        let mut store = after_restore();
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let done = run(&mut store, &mut log, UNIX_EPOCH);
        assert!(done.recorded.is_ok());
        assert!(done.report.is_complete());
        assert_eq!(store.0.get("EDITOR"), Some(&text("vi")));
        assert!(!store.0.contains_key("GOPATH"));
        assert_eq!(entries(log), ["restore-rolled-back MX-7 complete"]);
    }

    #[test]
    fn a_value_changed_since_makes_it_partial() {
        let mut store = after_restore();
        store.0.insert("EDITOR".to_owned(), text("nano"));
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let done = run(&mut store, &mut log, UNIX_EPOCH);
        assert!(!done.report.is_complete());
        assert!(
            done.report
                .items
                .iter()
                .any(|(_, r)| *r == RollbackResult::ChangedSinceRestore)
        );
        assert_eq!(
            store.0.get("EDITOR"),
            Some(&text("nano")),
            "never overwritten"
        );
        assert_eq!(entries(log), ["restore-rolled-back MX-7 partial"]);
    }

    #[test]
    fn a_rollback_the_log_missed_says_so() {
        let mut store = after_restore();
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let before_1970 = UNIX_EPOCH - Duration::from_secs(1);
        let done = run(&mut store, &mut log, before_1970);
        assert!(matches!(done.recorded, Err(AuditError::ClockBeforeEpoch)));
        assert_eq!(
            store.0.get("EDITOR"),
            Some(&text("vi")),
            "the rollback happened"
        );
    }
}
