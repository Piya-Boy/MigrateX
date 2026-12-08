//! Rolling a restore back at the user's request, recorded in the security audit log
//! (`SECURITY.md` §14: record rollback events). The rollback itself is the engine's
//! (`migration::engine::restore::roll_back`); this records it once it has run, as
//! complete or partial. Asking the user first, behind a confirmation dialog, is the
//! caller's (item 16).

use std::io::Write;
use std::time::SystemTime;

use crate::domain::entities::migration_job::JobId;
use crate::infrastructure::logging::audit::{AuditError, AuditLog, SecurityEvent};
use crate::migration::engine::restore::{self, RestoreReport, RollbackReport};
use crate::platform::abstraction::VariableStore;

/// What the rollback did, and whether the audit log recorded it. A rollback the log
/// missed has still happened: the caller must tell the user.
#[derive(Debug)]
pub struct RolledBack {
    pub report: RollbackReport,
    pub recorded: Result<(), AuditError>,
}

pub fn roll_back<W: Write>(
    job: &JobId,
    restored: &RestoreReport,
    store: &mut dyn VariableStore,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> RolledBack {
    let report = restore::roll_back(restored, store);
    let event = SecurityEvent::RestoreRolledBack {
        job: job.as_str().to_owned(),
        complete: report.is_complete(),
    };
    RolledBack {
        recorded: log.record(at, &event),
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::inventory::ComponentValue;
    use crate::domain::entities::migration_item::ItemId;
    use crate::infrastructure::logging::audit::{ChainEnd, verify};
    use crate::migration::engine::restore::{Announcement, ItemReport, ItemResult, RollbackResult};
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
        }
    }

    /// The destination as the restore left it.
    fn after_restore() -> Store {
        let mut store = Store::default();
        store.0.insert("GOPATH".to_owned(), text("C:\\go"));
        store.0.insert("EDITOR".to_owned(), text("code"));
        store
    }

    fn job() -> JobId {
        JobId::new("MX-7").expect("id")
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
        let done = roll_back(&job(), &restored(), &mut store, &mut log, UNIX_EPOCH);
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
        let done = roll_back(&job(), &restored(), &mut store, &mut log, UNIX_EPOCH);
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
        let done = roll_back(&job(), &restored(), &mut store, &mut log, before_1970);
        assert!(matches!(done.recorded, Err(AuditError::ClockBeforeEpoch)));
        assert_eq!(
            store.0.get("EDITOR"),
            Some(&text("vi")),
            "the rollback happened"
        );
    }
}
