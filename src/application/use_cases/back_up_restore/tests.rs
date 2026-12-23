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
use crate::infrastructure::logging::audit::{AuditLog, ChainEnd};
use crate::infrastructure::security::state_crypto::StateKey;
use crate::migration::engine::restore::tests::git as fixtures;
use crate::migration::engine::restore::{GitRestore, ItemResult};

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
    RestoreBackup::new(registry, folder, &job, UNIX_EPOCH)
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
    let mut one = backup(&registry, state.path(), "MX-1").expect("backup");
    let mut two = backup(&registry, state.path(), "MX-2").expect("backup");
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
    let mut again =
        RestoreBackup::new(&registry, state.path(), &job("MX-1", policy), later).expect("backup");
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
    fs::write(&file, b"not the registry").expect("damaged");
    let mut backup = backup(&registry, state.path(), "j1").expect("backup");
    assert_eq!(backup.keep(original(".gitconfig", "a")), Err(()));
    assert!(!state.path().join("backups").exists());
    assert_eq!(fs::read(&file).expect("file"), b"not the registry");

    // Sealed by this key, and still not a registry: not to be saved over either.
    let (key, _) = StateKey::load_or_create(&state.path().join("backups.state.key")).expect("key");
    let (_, sealed) = key.seal(5, b"backups.state", b"{}").expect("sealed");
    fs::write(&file, &sealed).expect("file");
    assert_eq!(backup.keep(original(".gitconfig", "a")), Err(()));
    assert!(!state.path().join("backups").exists());
    assert_eq!(fs::read(&file).expect("file"), sealed);
}

#[test]
fn two_ids_that_would_share_a_folder_do_not() {
    let state = tempfile::tempdir().expect("state");
    let registry = registry(state.path());
    let mut lower = backup(&registry, state.path(), "j1").expect("backup");
    lower.keep(original(".gitconfig", "a")).expect("kept");
    let mut upper = backup(&registry, state.path(), "J1").expect("backup");
    assert_eq!(upper.keep(original(".gitconfig", "b")), Err(()));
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
    let refused = RestoreBackup::new(&registry, state.path(), &job("j1", elsewhere), UNIX_EPOCH);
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
    let mut backup =
        RestoreBackup::new(&registry, state.path(), &job("j1", off), UNIX_EPOCH).expect("backup");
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
    let mut before = backup(&registry, state.path(), "g1").expect("backup");
    before.keep(original(".gitconfig", "mine")).expect("kept");
    before.keep(original(ignore, "my ignores")).expect("kept");
    fs::write(home.path().join(".gitconfig"), "new").expect("written");

    let mut job = fixtures::job(Some(ConflictResolution::Overwrite));
    let files = fixtures::files(&[(".gitconfig", "new"), (ignore, "new")]);
    let mut resumed = backup(&registry, state.path(), "g1").expect("backup");
    let mut keep = |o: Original<'_>| resumed.keep(o);
    let git = GitRestore {
        profile: home.path(),
        files: &files,
        environment: &[],
        keep: &mut keep,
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
