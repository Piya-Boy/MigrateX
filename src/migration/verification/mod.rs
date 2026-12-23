//! Post-migration verification (`ARCHITECTURE.md` §5, step 9; `SPEC.md` §4,
//! Verification Engine): the destination is read again after restore and compared with
//! what the package asked for.
//!
//! This slice verifies user environment variables and Git's files. Items no check exists for are
//! Unverified, as are guided manual steps, which only the user can check
//! (`ItemVerification::of`). A restore that failed is reported Failed without a check.

use std::path::Path;

use crate::domain::entities::configuration::{ConfigFile, Configuration};
use crate::domain::entities::inventory::ComponentValue;
use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};
use crate::domain::entities::migration_job::MigrationJob;
use crate::domain::value_objects::check_results::{
    CheckStatus, ItemVerification, VerificationResult,
};
use crate::domain::value_objects::completion_state::CompletionState;
use crate::migration::engine::git_files;
use crate::migration::engine::restore::{VariablePayload, git_redirected, incoming};
use crate::platform::abstraction::VariableStore;

/// The destination's profile folder, Git's files as the package holds them, and the
/// destination's process environment.
pub type GitCheck<'a> = (&'a Path, &'a [ConfigFile], &'a [(String, String)]);

/// Verifies every item of `job` after restore. A variable restored as Completed or
/// Completed with Warnings is read from `store` and must hold its payload's value; for
/// PATH, every payload entry must be present, and an expandable entry with a `%`
/// reference must still be expandable. A variable that cannot be read is Unverified.
/// `git` says where Git's files went: every one Git would read there must hold the
/// package's bytes, and Git must still read its settings from there.
pub fn verify(
    job: &MigrationJob,
    variables: &[VariablePayload],
    git: Option<GitCheck<'_>>,
    store: &dyn VariableStore,
) -> VerificationResult {
    let items = job
        .plan()
        .items
        .iter()
        .filter_map(|item| {
            let choice = item.choice()?;
            // Skipped covers items the user skipped and destination values the user
            // chose to keep; a skipped choice with no outcome is Skipped through `of`.
            let status = match (choice, job.outcome(item.id())) {
                (_, Some(CompletionState::Skipped)) => ItemVerification::Skipped,
                (_, Some(CompletionState::Failed)) => ItemVerification::Failed,
                (MethodChoice::Migrate(MigrationMethod::ConfigurationExportImport), Some(_)) => {
                    let checked = variables
                        .iter()
                        .find(|p| p.item == *item.id())
                        .and_then(|p| check_variable(p, store));
                    ItemVerification::of(choice, checked)
                }
                (MethodChoice::Migrate(MigrationMethod::FileBased), Some(_))
                    if *item.id() == Configuration::item_id() =>
                {
                    let checked = git.and_then(|git| check_files(git, store));
                    ItemVerification::of(choice, checked)
                }
                _ => ItemVerification::of(choice, None),
            };
            Some((item.id().clone(), status))
        })
        .collect();
    VerificationResult { items }
}

/// Compares the destination itself, not the restore's report, which says nothing of
/// an item finished before a resume. `None` when the destination cannot be read.
fn check_files(
    (profile, files, environment): GitCheck<'_>,
    store: &dyn VariableStore,
) -> Option<CheckStatus> {
    if !git_redirected(profile, environment, store, &[])
        .ok()?
        .is_empty()
    {
        return Some(CheckStatus::Failed);
    }
    let found = git_files::inspect(profile, &incoming(files)).ok()?;
    let missing = !found.created.is_empty() || !found.replaced.is_empty();
    Some(if missing || found.unchanged.is_empty() {
        CheckStatus::Failed
    } else if !found.not_read.is_empty() {
        CheckStatus::Warning
    } else {
        CheckStatus::Passed
    })
}

/// `None` when the destination cannot be read.
fn check_variable(payload: &VariablePayload, store: &dyn VariableStore) -> Option<CheckStatus> {
    let current = store.read_variable(&payload.name).ok()?;
    let holds = match &current {
        None => false,
        Some(current) if payload.name.eq_ignore_ascii_case("path") => {
            path_holds(current, &payload.value)
        }
        Some(current) => *current == payload.value,
    };
    Some(if holds {
        CheckStatus::Passed
    } else {
        CheckStatus::Failed
    })
}

/// Whether the destination's PATH holds every incoming entry, compared without regard
/// to case, and stays expandable when an incoming expandable entry uses a reference.
fn path_holds(current: &ComponentValue, incoming: &ComponentValue) -> bool {
    let (Some(text), Some(new)) = (current.text(), incoming.text()) else {
        return false;
    };
    let present: Vec<String> = text.split(';').map(str::to_lowercase).collect();
    let mut needs_expansion = false;
    for entry in new.split(';').filter(|e| !e.is_empty()) {
        if !present.contains(&entry.to_lowercase()) {
            return false;
        }
        needs_expansion |= matches!(incoming, ComponentValue::Expandable(_)) && entry.contains('%');
    }
    !needs_expansion || matches!(current, ComponentValue::Expandable(_))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::conflict::{Conflict, ConflictKind, ConflictResolution};
    use crate::domain::entities::migration_plan::MigrationPlan;
    use crate::domain::value_objects::check_results::VerificationVerdict;
    use crate::migration::engine::restore::tests::{
        FakeStore, approval, id, package, payloads, plan, running,
    };
    use crate::migration::engine::restore::{ManualStep, record_manual_step, restore};
    use ComponentValue::{Expandable, Text};

    fn status(result: &VerificationResult, s: &str) -> ItemVerification {
        result
            .items
            .iter()
            .find(|(i, _)| *i == id(s))
            .map(|(_, v)| *v)
            .expect("verified")
    }

    fn restored(store: &mut FakeStore) -> MigrationJob {
        restored_with(plan(), store)
    }

    fn restored_with(plan: MigrationPlan, store: &mut FakeStore) -> MigrationJob {
        let mut job = running(plan);
        restore(&mut job, &package(), &approval(), &payloads(), None, store).expect("ran");
        job
    }

    #[test]
    fn restored_variables_are_read_back() {
        let mut store = FakeStore::default();
        let job = restored(&mut store);
        let result = verify(&job, &payloads(), None, &store);
        for s in ["var:path", "var:editor", "var:lang"] {
            assert_eq!(status(&result, s), ItemVerification::Passed, "{s}");
        }
        assert_eq!(status(&result, "app:notes"), ItemVerification::Unverified);
        assert_eq!(result.verdict(), VerificationVerdict::PassedWithWarnings);
    }

    #[test]
    fn a_merged_path_and_a_kept_value_pass_their_checks() {
        let mut plan = plan();
        let mut keep = Conflict::new(
            "c1",
            id("var:editor"),
            ConflictKind::ExistingConfiguration,
            vec![ConflictResolution::KeepDestination],
        )
        .expect("conflict");
        keep.resolve(ConflictResolution::KeepDestination)
            .expect("offered");
        plan.conflicts.push(keep);
        let mut store = FakeStore::default();
        store
            .values
            .push(("PATH".to_owned(), Text(r"C:\Windows".to_owned())));
        store
            .values
            .push(("EDITOR".to_owned(), Text("vim".to_owned())));
        let job = restored_with(plan, &mut store);
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "var:path"), ItemVerification::Passed);
        assert_eq!(status(&result, "var:editor"), ItemVerification::Skipped);
    }

    #[test]
    fn a_path_whose_reference_was_already_there_passes() {
        let mut store = FakeStore::default();
        store
            .values
            .push(("PATH".to_owned(), Text(r"%USERPROFILE%\bin".to_owned())));
        let job = restored(&mut store);
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "var:path"), ItemVerification::Passed);
    }

    #[test]
    fn a_manual_step_not_done_fails() {
        let mut store = FakeStore::default();
        let mut job = restored(&mut store);
        record_manual_step(&mut job, &id("app:notes"), ManualStep::NotDone).expect("manual");
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "app:notes"), ItemVerification::Failed);
    }

    #[test]
    fn a_value_changed_since_restore_fails() {
        let mut store = FakeStore::default();
        let job = restored(&mut store);
        store.values.retain(|(n, _)| n != "EDITOR");
        store
            .values
            .push(("EDITOR".to_owned(), Text("vim".to_owned())));
        store.values.retain(|(n, _)| n != "LANG");
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "var:editor"), ItemVerification::Failed);
        assert_eq!(status(&result, "var:lang"), ItemVerification::Failed);
        assert_eq!(result.verdict(), VerificationVerdict::Failed);
    }

    #[test]
    fn path_needs_every_entry_and_its_references() {
        let incoming = Expandable(r"C:\tools;%USERPROFILE%\bin".to_owned());
        let merged = Expandable(r"C:\Windows;c:\TOOLS;%userprofile%\bin".to_owned());
        assert!(path_holds(&merged, &incoming));
        assert!(!path_holds(&Expandable(r"C:\tools".to_owned()), &incoming));
        assert!(!path_holds(
            &Text(r"C:\tools;%USERPROFILE%\bin".to_owned()),
            &incoming
        ));
        assert!(path_holds(
            &Text(r"C:\tools;C:\bin".to_owned()),
            &Expandable(r"C:\tools;;C:\bin".to_owned())
        ));
        let raw = ComponentValue::Raw {
            native_type: 3,
            bytes: vec![],
        };
        assert!(!path_holds(&raw, &incoming));
        assert!(!path_holds(&merged, &raw));
    }

    #[test]
    fn an_unreadable_destination_leaves_items_unverified() {
        let mut store = FakeStore::default();
        let job = restored(&mut store);
        store.fail_read = true;
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "var:editor"), ItemVerification::Unverified);
    }

    #[test]
    fn failed_and_kept_items_are_not_checked() {
        let mut store = FakeStore {
            fail_write: true,
            ..FakeStore::default()
        };
        let mut job = restored(&mut store);
        record_manual_step(&mut job, &id("app:notes"), ManualStep::Done).expect("manual");
        store.fail_write = false;
        let result = verify(&job, &payloads(), None, &store);
        assert_eq!(status(&result, "var:editor"), ItemVerification::Failed);
        // A guided step the user confirmed is still only Unverified.
        assert_eq!(status(&result, "app:notes"), ItemVerification::Unverified);
        assert_eq!(result.items.len(), 4);
    }
}
