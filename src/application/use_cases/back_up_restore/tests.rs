//! Every file here is made in a temporary folder: nothing of this computer is written.

use std::fs;
use std::num::NonZeroU32;
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::application::use_cases::resume_restore::{ResumeInputs, resume_restore};
use crate::domain::entities::backup::BackupPolicy;
use crate::domain::entities::backup::Retention;
use crate::domain::entities::conflict::ConflictResolution;
use crate::domain::entities::device::DeviceId;
use crate::domain::entities::inventory::ComponentValue;
use crate::infrastructure::logging::audit::{AuditLog, ChainEnd};
use crate::infrastructure::security::state_crypto::StateKey;
use crate::migration::engine::git_originals::NotKept;
use crate::migration::engine::restore::GitRestore;
use crate::migration::engine::restore::ItemResult;
use crate::migration::engine::restore::tests::git as fixtures;
use crate::platform::abstraction::VariableStore;

fn registry(folder: &Path) -> Mutex<BackupStore> {
    Mutex::new(BackupStore::new(folder).expect("store"))
}

/// A running job under `id`, with `policy` approved.
fn job(id: &str, policy: BackupPolicy) -> MigrationJob {
    let mut plan = crate::migration::engine::restore::tests::plan();
    plan.backup = policy;
    crate::migration::engine::restore::tests::running_as(id, plan)
}

fn backup<'a>(
    registry: &'a Mutex<BackupStore>,
    folder: &Path,
    id: &str,
) -> Result<RestoreBackup<'a>, BackupRefused> {
    let job = job(id, BackupPolicy::default());
    RestoreBackup::new(registry, folder, &job, UNIX_EPOCH, Run::First)
}

fn job_again(id: &str) -> MigrationJob {
    job(id, BackupPolicy::default())
}

fn entries(registry: &Mutex<BackupStore>) -> Vec<StoredBackup> {
    let mut store = registry.lock().expect("lock");
    store.load().expect("readable").unwrap_or_default()
}

fn original<'a>(path: &'a str, bytes: &'a str) -> Original<'a> {
    Original {
        path,
        bytes: Some(bytes.as_bytes()),
        sensitive: false,
    }
}

fn first(folder: &Path, id: &str, path: &str) -> Option<Vec<u8>> {
    let job = folder.join("backups").join(format!("job-{id}"));
    let originals = Originals::new(job.join("records"), job.join("keys"));
    let records = originals.records(path).expect("records");
    let first = records.first()?.as_ref().expect("readable");
    first.bytes().map(<[u8]>::to_vec)
}

#[test]
fn each_job_is_registered_once_with_its_first_time_and_retention() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let one = backup(&registry, state.path(), "MX-1").expect("backup");
    let two = backup(&registry, state.path(), "MX-2").expect("backup");
    assert!(
        entries(&registry).is_empty(),
        "nothing kept, nothing listed"
    );
    one.keep(original(".gitconfig", "a")).expect("kept");
    two.keep(original(".gitconfig", "b")).expect("kept");
    one.keep(original(".config/git/ignore", "c")).expect("kept");

    // The same job again, later and with another retention.
    let policy = BackupPolicy {
        retention: Retention::Days(NonZeroU32::new(1).expect("one")),
        ..BackupPolicy::default()
    };
    let later = UNIX_EPOCH + Duration::from_secs(9);
    let again = RestoreBackup::new(
        &registry,
        state.path(),
        &job("MX-1", policy),
        later,
        Run::Again,
    )
    .expect("backup");
    again.keep(original(".gitconfig", "z")).expect("kept");

    let listed = entries(&registry);
    let ids: Vec<&str> = listed.iter().map(|b| b.backup.id.as_str()).collect();
    assert_eq!(ids, ["job-MX-1", "job-MX-2"]);
    assert_eq!(listed[0].created, UNIX_EPOCH);
    assert_eq!(
        listed[0].backup.retention,
        BackupPolicy::default().retention
    );
    assert_eq!(
        first(state.path(), "MX-1", ".gitconfig"),
        Some(b"a".to_vec())
    );
    assert_eq!(
        first(state.path(), "MX-2", ".gitconfig"),
        Some(b"b".to_vec())
    );
}

#[test]
fn nothing_is_kept_without_its_registry_entry() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let file = registry.lock().expect("lock").path().to_owned();
    // Made before the damage: a first run on a damaged registry is refused.
    let made = backup(&registry, state.path(), "j1").expect("backup");
    fs::write(&file, b"not the registry").expect("damaged");
    let refused = backup(&registry, state.path(), "j1").err();
    assert_eq!(refused, Some(BackupRefused::Registry));
    assert_eq!(
        made.keep(original(".gitconfig", "a")),
        Err(NotKept::Registry)
    );
    assert!(!state.path().join("backups").exists());
    assert_eq!(fs::read(&file).expect("file"), b"not the registry");

    // Sealed by this key, and still not a registry: not to be saved over either.
    let (key, _) = StateKey::load_or_create(&state.path().join("backups.state.key")).expect("key");
    let (_, sealed) = key.seal(5, b"backups.state", b"{}").expect("sealed");
    fs::write(&file, &sealed).expect("file");
    assert_eq!(
        made.keep(original(".gitconfig", "a")),
        Err(NotKept::Registry)
    );
    assert!(!state.path().join("backups").exists());
    assert_eq!(fs::read(&file).expect("file"), sealed);
}

#[test]
fn two_ids_that_would_share_a_folder_do_not() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let lower = backup(&registry, state.path(), "j1").expect("backup");
    lower.keep(original(".gitconfig", "a")).expect("kept");
    let upper = RestoreBackup::new(
        &registry,
        state.path(),
        &job_again("J1"),
        UNIX_EPOCH,
        Run::Again,
    )
    .expect("backup");
    assert_eq!(upper.keep(original(".gitconfig", "b")), Err(NotKept::Held));
    assert_eq!(entries(&registry).len(), 1);
}

#[test]
fn what_cannot_be_kept_safely_is_refused() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    for id in ["..", "a/b", r"a\b", "c:", "งาน"] {
        let refused = backup(&registry, state.path(), id).err();
        assert_eq!(refused, Some(BackupRefused::JobId), "{id}");
    }
    let elsewhere = BackupPolicy {
        location: BackupLocation::Storage(DeviceId::new("ssd").expect("id")),
        ..BackupPolicy::default()
    };
    let refused = RestoreBackup::new(
        &registry,
        state.path(),
        &job("j1", elsewhere),
        UNIX_EPOCH,
        Run::First,
    );
    assert_eq!(refused.err(), Some(BackupRefused::Storage));
}

#[test]
fn backups_turned_off_keep_and_list_nothing() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let off = BackupPolicy {
        before_overwrite: false,
        ..BackupPolicy::default()
    };
    let backup = RestoreBackup::new(
        &registry,
        state.path(),
        &job("j1", off),
        UNIX_EPOCH,
        Run::First,
    )
    .expect("backup");
    backup
        .keep(original(".gitconfig", "a"))
        .expect("nothing to do");
    assert!(entries(&registry).is_empty());
    assert!(!state.path().join("backups").exists());
}

#[test]
fn a_restore_interrupted_between_two_files_resumes_with_both_originals() {
    let state = tempfile::tempdir().expect("state");
    let home = tempfile::tempdir().expect("profile");
    let registry = registry(state.path());
    let ignore = ".config/git/ignore";
    fs::create_dir_all(home.path().join(".config/git")).expect("folder");
    fs::write(home.path().join(".gitconfig"), "mine").expect("file");
    fs::write(home.path().join(ignore), "my ignores").expect("file");

    // The first run kept both originals and wrote one file before it stopped.
    let before = backup(&registry, state.path(), "g1").expect("backup");
    before.keep(original(".gitconfig", "mine")).expect("kept");
    before.keep(original(ignore, "my ignores")).expect("kept");
    fs::write(home.path().join(".gitconfig"), "new").expect("written");

    let mut job = fixtures::job(Some(ConflictResolution::Overwrite));
    let files = fixtures::files(&[(".gitconfig", "new"), (ignore, "new")]);
    let resumed = RestoreBackup::new(
        &registry,
        state.path(),
        &job_again("g1"),
        UNIX_EPOCH,
        Run::Again,
    )
    .expect("backup");
    let git = GitFiles {
        profile: home.path(),
        files: &files,
        environment: &[],
    };
    let checkpoint = job.checkpoint(UNIX_EPOCH).expect("running");
    let report = resume_restore(
        &mut job,
        ResumeInputs {
            checkpoint,
            destination: &fixtures::destination(),
            package: &fixtures::package(),
            approval: &fixtures::approval(),
            variables: &[],
            git: Some(git),
            backup: &resumed,
        },
        &mut fixtures::store(),
        &mut AuditLog::new(Vec::new(), ChainEnd::EMPTY),
        UNIX_EPOCH,
    )
    .expect("resumed")
    .report;

    assert!(matches!(report.items[0].result, ItemResult::Files(_)));
    assert_eq!(
        fs::read_to_string(home.path().join(ignore)).expect("file"),
        "new"
    );
    assert_eq!(entries(&registry).len(), 1);
    assert_eq!(
        first(state.path(), "g1", ".gitconfig"),
        Some(b"mine".to_vec())
    );
    assert_eq!(
        first(state.path(), "g1", ignore),
        Some(b"my ignores".to_vec())
    );
}

fn values(folder: &Path, id: &str) -> Vec<String> {
    let folder = folder
        .join("backups")
        .join(format!("job-{id}"))
        .join("variables");
    fs::read_dir(folder.join("records"))
        .into_iter()
        .flatten()
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("name")
        })
        .collect()
}

#[test]
fn a_variable_is_kept_sealed_with_its_type_before_it_is_written_over() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let backup = backup(&registry, state.path(), "j1").expect("backup");
    let expandable = ComponentValue::Expandable(r"%USERPROFILE%\secret-tool".to_owned());
    let raw = ComponentValue::Raw {
        native_type: 7,
        bytes: vec![0, 255, 7],
    };
    let text = ComponentValue::Text("secret".to_owned());
    let mut inner = fixtures::store();
    for (name, value) in [("Path", &expandable), ("multi", &raw), ("plain", &text)] {
        inner.write_variable(name, value).expect("set");
    }
    let mut store = BackedUpStore {
        inner: &mut inner,
        backup: &backup,
    };
    let new = ComponentValue::Text("new".to_owned());
    // Twice: the same change is kept once.
    for round in 0..2 {
        if round == 1 {
            for (name, value) in [("Path", &expandable), ("multi", &raw), ("plain", &text)] {
                store.inner.write_variable(name, value).expect("set back");
            }
            store.inner.remove_variable("..\\unset").expect("unset");
        }
        for name in ["PATH", "multi", "plain", "..\\unset"] {
            store.write_variable(name, &new).expect("written");
        }
    }
    assert_eq!(before_of(&backup, "path"), Some(expandable));
    assert_eq!(before_of(&backup, "multi"), Some(raw));
    assert_eq!(before_of(&backup, "plain"), Some(text));
    assert_eq!(before_of(&backup, "..\\unset"), None);
    assert_eq!(backup.last_change("never"), Ok(None));
    assert_eq!(inner.read_variable("PATH"), Ok(Some(new)));

    let records = values(state.path(), "j1");
    assert_eq!(records.len(), 4);
    for record in records {
        assert!(record.ends_with(".sealed"), "{record}");
    }
    assert_eq!(entries(&registry).len(), 1);
}

#[test]
fn a_variable_that_cannot_be_kept_is_not_written() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let file = registry.lock().expect("lock").path().to_owned();
    // Made before the damage: a first run on a damaged registry is refused.
    let made = backup(&registry, state.path(), "j1").expect("backup");
    fs::write(&file, b"not the registry").expect("damaged");
    let refused = backup(&registry, state.path(), "j1").err();
    assert_eq!(refused, Some(BackupRefused::Registry));
    let old = ComponentValue::Text("old".to_owned());
    let mut inner = fixtures::store();
    inner.write_variable("A", &old).expect("set");
    let mut store = BackedUpStore {
        inner: &mut inner,
        backup: &made,
    };
    let new = ComponentValue::Text("new".to_owned());
    assert!(store.write_variable("A", &new).is_err());
    assert_eq!(inner.read_variable("A"), Ok(Some(old)));
}

#[test]
fn backups_turned_off_write_variables_and_keep_nothing() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let off = BackupPolicy {
        before_overwrite: false,
        ..BackupPolicy::default()
    };
    let backup = RestoreBackup::new(
        &registry,
        state.path(),
        &job("j1", off),
        UNIX_EPOCH,
        Run::First,
    )
    .expect("backup");
    let mut inner = fixtures::store();
    let new = ComponentValue::Text("new".to_owned());
    let mut store = BackedUpStore {
        inner: &mut inner,
        backup: &backup,
    };
    store.write_variable("A", &new).expect("written");
    assert_eq!(backup.last_change("A"), Ok(None));
    assert!(!state.path().join("backups").exists());
}

#[test]
fn a_restore_through_the_store_keeps_each_value_it_changes() {
    use crate::migration::engine::restore::{restore, tests as engine};

    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let mut job = engine::running(engine::plan());
    let backup =
        RestoreBackup::new(&registry, state.path(), &job, UNIX_EPOCH, Run::First).expect("backup");
    // PATH is merged into what is there, the others are new.
    let old = ComponentValue::Expandable(r"C:\old".to_owned());
    let mut inner = fixtures::store();
    inner.write_variable("PATH", &old).expect("set");
    let mut store = BackedUpStore {
        inner: &mut inner,
        backup: &backup,
    };
    restore(
        &mut job,
        &engine::package(),
        &engine::approval(),
        &engine::payloads(),
        None,
        &mut store,
    )
    .expect("ran");
    assert_eq!(before_of(&backup, "PATH"), Some(old.clone()));
    assert_eq!(before_of(&backup, "EDITOR"), None);
    assert_ne!(inner.read_variable("PATH"), Ok(Some(old)));
}

/// What the kept change of `name` replaced.
fn before_of(backup: &RestoreBackup<'_>, name: &str) -> Option<ComponentValue> {
    backup
        .last_change(name)
        .expect("read")
        .expect("kept")
        .before
}

#[test]
fn a_first_run_is_refused_where_a_backup_is_already_held() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let one = backup(&registry, state.path(), "MX-1").expect("backup");
    one.keep(original(".gitconfig", "a")).expect("kept");

    for id in ["MX-1", "mx-1"] {
        let refused = backup(&registry, state.path(), id).err();
        assert_eq!(refused, Some(BackupRefused::Taken), "{id}");
    }
    // The records were removed, and the entry stayed.
    let folder = state.path().join("backups").join("job-MX-1");
    let aside = state.path().join("aside");
    fs::rename(&folder, &aside).expect("moved");
    let refused = backup(&registry, state.path(), "MX-1").err();
    assert_eq!(refused, Some(BackupRefused::Taken));
    fs::rename(&aside, &folder).expect("moved back");
    // The registry was reset, and the records stayed.
    registry.lock().expect("lock").save(&[]).expect("saved");
    let refused = backup(&registry, state.path(), "MX-1").err();
    assert_eq!(refused, Some(BackupRefused::Taken));
    assert_eq!(
        first(state.path(), "MX-1", ".gitconfig"),
        Some(b"a".to_vec())
    );
}

#[test]
fn a_first_run_that_loses_the_race_keeps_nothing() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let one = backup(&registry, state.path(), "MX-1").expect("backup");
    let two = backup(&registry, state.path(), "MX-1").expect("neither has kept yet");
    one.keep(original(".gitconfig", "a")).expect("kept");
    assert_eq!(
        two.keep(original(".config/git/ignore", "b")),
        Err(NotKept::Held)
    );
}

#[test]
fn the_item_says_why_its_original_was_not_kept() {
    use crate::migration::engine::restore::{restore, tests as engine};

    for why in [NotKept::Held, NotKept::Registry, NotKept::Write] {
        let state = tempfile::tempdir().expect("state");
        let home = tempfile::tempdir().expect("profile");
        fs::write(home.path().join(".gitconfig"), "mine").expect("file");
        let registry = registry(state.path());
        let made = backup(&registry, state.path(), "j1").expect("backup");
        let keeping = backup(&registry, state.path(), "j1").expect("backup");
        match why {
            // Another run under this id keeps first.
            NotKept::Held => made.keep(original(".gitconfig", "a")).expect("kept"),
            NotKept::Registry => {
                let file = registry.lock().expect("lock").path().to_owned();
                fs::write(file, b"not the registry").expect("damaged");
            }
            // A file where the backups folder goes.
            NotKept::Write => fs::write(state.path().join("backups"), "").expect("file"),
        }

        let mut job = fixtures::job(Some(ConflictResolution::Overwrite));
        let files = fixtures::files(&[(".gitconfig", "new")]);
        let mut keep = |o: Original<'_>| keeping.keep(o);
        let git = GitRestore {
            profile: home.path(),
            files: &files,
            environment: &[],
            keep: &mut keep,
        };
        let mut inner = fixtures::store();
        let report = restore(
            &mut job,
            &fixtures::package(),
            &fixtures::approval(),
            &[],
            Some(git),
            &mut inner,
        )
        .expect("ran");
        assert_eq!(
            report.items[0].result,
            ItemResult::WriteFailed(StoreError(format!(
                ".gitconfig could not be kept first; nothing was written: {why}"
            )))
        );
        assert_eq!(
            fs::read_to_string(home.path().join(".gitconfig")).expect("file"),
            "mine"
        );

        let mut job = engine::running(engine::plan());
        let mut store = BackedUpStore {
            inner: &mut inner,
            backup: &keeping,
        };
        let report = restore(
            &mut job,
            &engine::package(),
            &engine::approval(),
            &engine::payloads(),
            None,
            &mut store,
        )
        .expect("ran");
        let said = ItemResult::WriteFailed(StoreError(format!(
            "the present value could not be kept; nothing was written: {why}"
        )));
        assert!(report.items.iter().any(|i| i.result == said), "{why:?}");
    }
}

#[test]
fn a_reset_registry_leaves_the_originals_and_their_ids_stay_taken() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let one = backup(&registry, state.path(), "MX-1").expect("backup");
    one.keep(original(".gitconfig", "a")).expect("kept");
    let file = registry.lock().expect("lock").path().to_owned();
    fs::write(file, b"not the registry").expect("damaged");

    // The lock is held for the whole reset, as a caller must.
    let mut held = registry.lock().expect("lock");
    *held = BackupStore::reset(state.path()).expect("reset");
    drop(held);

    assert!(entries(&registry).is_empty());
    assert_eq!(
        first(state.path(), "MX-1", ".gitconfig"),
        Some(b"a".to_vec())
    );
    let refused = backup(&registry, state.path(), "MX-1").err();
    assert_eq!(refused, Some(BackupRefused::Taken));
}
