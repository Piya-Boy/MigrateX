//! The backup registry's file (`ROADMAP.md` item 10, Backups; Q-003 (c) answered
//! 2026-12-13: a JSON file through serde_json, written atomically): the backups
//! the app took and their retention survive a restart (`SPEC.md` §9).
//!
//! The registry records what a backup is — which job took it, where it lives, how
//! long it is kept, and when it was taken — never its contents. A job's originals
//! are in a folder named after its id (`use_cases::back_up_restore`), so no more is
//! needed to find them.
//! No backup is deleted here ([`BackupStore::reset`] replaces only a damaged list
//! and its key): an expired backup is only offered for removal,
//! and the user confirms every removal (`SECURITY.md` §7.3).
//!
//! The file is sealed and written atomically like the queue state
//! (`jobs::persistence`): AES-256-GCM under a locally generated key file beside the
//! state file, a fresh nonce per save, so the bytes on disk carry integrity, not
//! just a hash anyone can recompute. What that defends: corruption, a casual hand
//! edit, and state copied between machines. It cannot stop software running as this
//! user that rewrites the state and its key together; no local scheme can, and the
//! store says so instead of pretending otherwise.
//!
//! Read-back is strict, like `DeviceStore` and the queue state: the version must be
//! 1, every label must name a known kind, and one unusable part refuses the whole
//! file — nothing is defaulted or skipped, so a half-loaded backup list never looks
//! complete. The refused file stays in place; replacing it is an explicit step
//! after the error is shown. The first run has no file and loads nothing
//! ([`BackupStore::load`] returns `Ok(None)`).

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::domain::entities::backup::Backup;
use crate::domain::entities::migration_job::JobId;
use crate::infrastructure::persistence::write_atomic;
use crate::infrastructure::security::state_crypto::{StateCryptoError, StateKey};
use crate::jobs::persistence::{
    decode_location, decode_retention, encode_location, encode_retention,
};

const VERSION: u64 = 1;
const FILE_NAME: &str = "backups.state";
const KEY_FILE_NAME: &str = "backups.state.key";

/// Why the backup registry file cannot be used. Never carries registry contents or
/// key material.
#[derive(Debug)]
pub enum BackupStoreError {
    /// The file or the key file could not be read or written.
    Io(String),
    /// The state file is not valid JSON.
    NotJson,
    /// The file names a version this build does not read.
    UnknownVersion(Option<Value>),
    /// The key file does not match this format.
    Key(StateCryptoError),
    /// The state file is not authentic under its key, or not this format's shape.
    NotAuthentic(StateCryptoError),
    /// The file is well formed but breaks a rule this store enforces.
    Corrupt(String),
    /// A reset was asked for and there is nothing damaged to replace.
    NotDamaged,
}

impl fmt::Display for BackupStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the backup registry file cannot be used: {e}"),
            Self::NotJson => f.write_str("the backup registry file is not valid JSON"),
            Self::UnknownVersion(version) => write!(
                f,
                "the backup registry file names version {version:?}; this build reads version {VERSION}"
            ),
            Self::Key(e) => write!(f, "the backup registry key cannot be used: {e}"),
            Self::NotAuthentic(e) => {
                write!(
                    f,
                    "the backup registry file is not authentic under its key: {e}"
                )
            }
            Self::Corrupt(why) => write!(f, "the backup registry file is not usable: {why}"),
            Self::NotDamaged => f.write_str("the backup registry is not damaged"),
        }
    }
}

impl std::error::Error for BackupStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Key(e) | Self::NotAuthentic(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for BackupStoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// One stored backup: the [`Backup`] record, plus when it was taken — a
/// `Retention::Days` period counts from this moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredBackup {
    pub backup: Backup,
    pub created: SystemTime,
}

impl StoredBackup {
    /// Whether the retention period is over at `now`. A clock set before the backup
    /// was taken counts as zero days, so nothing expires early.
    pub fn is_expired(&self, now: SystemTime) -> bool {
        self.backup.is_expired(days_between(self.created, now))
    }
}

/// Whole days from `earlier` to `later`. A `later` before `earlier` is zero days.
fn days_between(earlier: SystemTime, later: SystemTime) -> u32 {
    let secs = later
        .duration_since(earlier)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    u32::try_from(secs / 86_400).unwrap_or(u32::MAX)
}

/// The backup registry file of one folder: a key file beside it and the sealed
/// registry.
pub struct BackupStore {
    path: PathBuf,
    key: StateKey,
    /// The nonce counter: one past the highest the loaded file used, or the last
    /// save's counter. Sealing never repeats a nonce under one key.
    counter: u64,
}

impl BackupStore {
    /// Opens the store of `folder`, reading or creating its key file.
    pub fn new(folder: impl Into<PathBuf>) -> Result<Self, BackupStoreError> {
        let folder = folder.into();
        let (key, _) =
            StateKey::load_or_create(&folder.join(KEY_FILE_NAME)).map_err(BackupStoreError::Key)?;
        Ok(Self {
            path: folder.join(FILE_NAME),
            key,
            counter: 0,
        })
    }

    /// Replaces a damaged registry of `folder` with an empty one under a new key.
    /// Only for damage: a file that cannot be read, or a list that names another
    /// version, is refused and left. A later format of the sealed file or of the
    /// key cannot be told from damage, and is replaced. Only on the user's confirmation, and nothing calls it
    /// by itself (`SECURITY.md` §7.3). The jobs' originals stay where they are,
    /// listed nowhere, so no retention period covers them any more. The caller
    /// holds the lock of its shared store for the whole call and puts the returned
    /// store in the old one's place.
    pub fn reset(folder: impl Into<PathBuf>) -> Result<Self, BackupStoreError> {
        let folder = folder.into();
        match Self::new(&folder).and_then(|mut store| store.load()) {
            Ok(_) => return Err(BackupStoreError::NotDamaged),
            Err(
                BackupStoreError::NotJson
                | BackupStoreError::NotAuthentic(_)
                | BackupStoreError::Corrupt(_)
                | BackupStoreError::Key(StateCryptoError::KeyFileUnreadable),
            ) => {}
            Err(e) => return Err(e),
        }
        // The key first: a state file without its key only fails to open, while a
        // key without its state file would count its nonces from the start again.
        for name in [KEY_FILE_NAME, FILE_NAME] {
            match std::fs::remove_file(folder.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        let mut fresh = Self::new(folder)?;
        // Written at once, so a store opened before this cannot seal over it.
        fresh.save(&[])?;
        Ok(fresh)
    }

    /// The registry file's path, for messages and the wiring.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Seals and writes the whole registry atomically. A save of an unchanged list
    /// still changes the file's bytes: every save seals under a fresh nonce.
    pub fn save(&mut self, backups: &[StoredBackup]) -> Result<(), BackupStoreError> {
        let file = serde_json::json!({
            "version": VERSION,
            "backups": backups.iter().map(encode_backup).collect::<Vec<_>>(),
        });
        let (counter, sealed) = self
            .key
            .seal_over(
                &self.path,
                self.counter,
                FILE_NAME.as_bytes(),
                file.to_string().as_bytes(),
            )
            .map_err(BackupStoreError::NotAuthentic)?;
        self.counter = counter;
        write_atomic(&self.path, &sealed)?;
        Ok(())
    }

    /// Reads the file: `Ok(None)` on the first run, when it does not exist. A file
    /// that does not open or parse stays in place and is reported.
    pub fn load(&mut self) -> Result<Option<Vec<StoredBackup>>, BackupStoreError> {
        let sealed = match std::fs::read(&self.path) {
            Ok(sealed) => sealed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let (counter, plain) = self
            .key
            .open(FILE_NAME.as_bytes(), &sealed)
            .map_err(BackupStoreError::NotAuthentic)?;
        self.counter = counter;
        decode(&plain).map(Some)
    }
}

// --- encoding ---

fn encode_backup(stored: &StoredBackup) -> Value {
    serde_json::json!({
        "id": stored.backup.id,
        "job": stored.backup.job.as_str(),
        "location": encode_location(&stored.backup.location),
        "retention": encode_retention(stored.backup.retention),
        "created": time(stored.created),
    })
}

fn time(at: SystemTime) -> Value {
    match at.duration_since(UNIX_EPOCH) {
        Ok(d) => serde_json::json!({"secs": d.as_secs(), "nanos": d.subsec_nanos()}),
        // A caller's clock before 1970 is kept as the epoch's zero; inventing
        // negative seconds would make the format version-specific, and no backup
        // has a creation time before the app exists.
        Err(_) => serde_json::json!({"secs": 0, "nanos": 0}),
    }
}

// --- decoding ---

fn decode(plain: &[u8]) -> Result<Vec<StoredBackup>, BackupStoreError> {
    let value: Value = serde_json::from_slice(plain).map_err(|_| BackupStoreError::NotJson)?;
    let file = value
        .as_object()
        .ok_or(BackupStoreError::UnknownVersion(None))?;
    if file.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(BackupStoreError::UnknownVersion(
            file.get("version").cloned(),
        ));
    }
    let corrupt = |why: String| BackupStoreError::Corrupt(why);
    let backups = file
        .get("backups")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt("the file has no backup list".to_owned()))?
        .iter()
        .map(decode_backup)
        .collect::<Result<Vec<StoredBackup>, BackupStoreError>>()?;
    for (index, stored) in backups.iter().enumerate() {
        if backups[..index]
            .iter()
            .any(|other| other.backup.id == stored.backup.id)
        {
            return Err(corrupt(format!(
                "backup {:?} appears more than once",
                stored.backup.id
            )));
        }
    }
    Ok(backups)
}

fn decode_backup(entry: &Value) -> Result<StoredBackup, BackupStoreError> {
    let corrupt = |why: String| BackupStoreError::Corrupt(why);
    let object = entry
        .as_object()
        .ok_or_else(|| corrupt("a backup entry is not an object".to_owned()))?;
    let id = text(object, "id")?;
    let named = |why: String| corrupt(format!("backup {id:?}: {why}"));
    if id.trim().is_empty() {
        return Err(corrupt("a backup has a blank id".to_owned()));
    }
    let job =
        JobId::new(text(object, "job")?).ok_or_else(|| named("the job id is empty".to_owned()))?;
    let location = decode_location(object.get("location")).map_err(&named)?;
    let retention = decode_retention(object.get("retention")).map_err(&named)?;
    let created = time_of(object, "created")?;
    Ok(StoredBackup {
        backup: Backup {
            id,
            job,
            location,
            retention,
        },
        created,
    })
}

fn text(object: &Map<String, Value>, field: &str) -> Result<String, BackupStoreError> {
    match object.get(field) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(BackupStoreError::Corrupt(format!(
            "the {field} field is not a string"
        ))),
        None => Err(BackupStoreError::Corrupt(format!(
            "the {field} field is missing"
        ))),
    }
}

/// A stored time, kept as seconds and nanoseconds after 1970.
fn time_of(object: &Map<String, Value>, field: &str) -> Result<SystemTime, BackupStoreError> {
    let time = object
        .get(field)
        .and_then(Value::as_object)
        .ok_or_else(|| BackupStoreError::Corrupt(format!("the {field} field is not a time")))?;
    let secs = time
        .get("secs")
        .and_then(Value::as_u64)
        .ok_or_else(|| BackupStoreError::Corrupt(format!("the {field} field has no seconds")))?;
    let nanos = time
        .get("nanos")
        .and_then(Value::as_u64)
        .filter(|n| *n < 1_000_000_000)
        .map(|n| n as u32)
        .ok_or_else(|| {
            BackupStoreError::Corrupt(format!("the {field} field has a bad nanosecond count"))
        })?;
    UNIX_EPOCH
        .checked_add(Duration::new(secs, nanos))
        .ok_or_else(|| BackupStoreError::Corrupt(format!("the {field} field is too large")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::backup::{BackupLocation, Retention};
    use crate::domain::entities::device::DeviceId;
    use std::num::NonZeroU32;

    #[test]
    fn a_save_without_a_load_counts_on_from_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        for _ in 0..2 {
            BackupStore::new(dir.path())
                .expect("store")
                .save(&[])
                .expect("saved");
        }
        let mut store = BackupStore::new(dir.path()).expect("store");
        store.load().expect("loaded");
        assert_eq!(store.counter, 2);
    }

    fn refused(folder: &Path) -> BackupStoreError {
        BackupStore::reset(folder).err().expect("refused")
    }

    #[test]
    fn a_damaged_registry_is_replaced_by_an_empty_one_under_a_new_key() {
        type Damage = fn(&Path);
        let damages: [(&str, Damage); 4] = [
            ("state", |f| {
                std::fs::write(f.join(FILE_NAME), "junk").expect("damaged")
            }),
            ("key", |f| {
                std::fs::write(f.join(KEY_FILE_NAME), "junk").expect("damaged")
            }),
            // A reset that stopped between its two removals.
            ("half reset", |f| {
                std::fs::remove_file(f.join(KEY_FILE_NAME)).expect("removed")
            }),
            // Sealed by this key, and still no backup list.
            ("contents", |f| {
                let (key, _) = StateKey::load_or_create(&f.join(KEY_FILE_NAME)).expect("key");
                let plain = br#"{"version":1}"#;
                let (_, sealed) = key.seal(9, FILE_NAME.as_bytes(), plain).expect("sealed");
                std::fs::write(f.join(FILE_NAME), sealed).expect("damaged");
            }),
        ];
        for (name, damage) in damages {
            let dir = tempfile::tempdir().expect("dir");
            let mut old = BackupStore::new(dir.path()).expect("store");
            old.save(&[]).expect("saved");
            let key = std::fs::read(dir.path().join(KEY_FILE_NAME)).expect("key");
            damage(dir.path());

            let mut fresh = BackupStore::reset(dir.path()).expect(name);
            let now = std::fs::read(dir.path().join(KEY_FILE_NAME)).expect("key");
            assert_ne!(now, key, "{name}");
            // Even before anything more is saved, a store opened before the reset
            // cannot write its old key's file over the new one.
            assert!(old.save(&[]).is_err(), "{name}");
            let kept = [stored(
                "job-MX-1",
                BackupLocation::Destination,
                Retention::Days(NonZeroU32::MIN),
                UNIX_EPOCH,
            )];
            fresh.save(&kept).expect("saved");
            let mut again = BackupStore::new(dir.path()).expect("store");
            assert_eq!(again.load().expect(name), Some(kept.to_vec()), "{name}");
        }
    }

    #[test]
    fn what_is_not_damaged_is_not_reset() {
        let dir = tempfile::tempdir().expect("dir");
        let folder = dir.path();
        assert!(matches!(refused(folder), BackupStoreError::NotDamaged));
        BackupStore::new(folder)
            .expect("store")
            .save(&[])
            .expect("saved");
        assert!(matches!(refused(folder), BackupStoreError::NotDamaged));

        // Written by a later build: not this one's to throw away.
        let (key, _) = StateKey::load_or_create(&folder.join(KEY_FILE_NAME)).expect("key");
        let plain = br#"{"version":2,"backups":[]}"#;
        let (_, sealed) = key.seal(9, FILE_NAME.as_bytes(), plain).expect("sealed");
        std::fs::write(folder.join(FILE_NAME), &sealed).expect("file");
        assert!(matches!(
            refused(folder),
            BackupStoreError::UnknownVersion(_)
        ));
        assert_eq!(std::fs::read(folder.join(FILE_NAME)).expect("file"), sealed);

        // Neither file read: a locked file is not a damaged one.
        let key = std::fs::read(folder.join(KEY_FILE_NAME)).expect("key");
        std::fs::remove_file(folder.join(FILE_NAME)).expect("removed");
        std::fs::create_dir(folder.join(FILE_NAME)).expect("folder");
        assert!(matches!(refused(folder), BackupStoreError::Io(_)));
        assert_eq!(std::fs::read(folder.join(KEY_FILE_NAME)).expect("key"), key);
        std::fs::remove_file(folder.join(KEY_FILE_NAME)).expect("removed");
        std::fs::create_dir(folder.join(KEY_FILE_NAME)).expect("folder");
        assert!(matches!(refused(folder), BackupStoreError::Key(_)));
        assert!(folder.join(FILE_NAME).is_dir());
    }

    fn device(id: &str) -> DeviceId {
        DeviceId::new(id).expect("valid id")
    }

    fn stored(
        id: &str,
        location: BackupLocation,
        retention: Retention,
        created: SystemTime,
    ) -> StoredBackup {
        StoredBackup {
            backup: Backup {
                id: id.to_owned(),
                job: JobId::new("MX-1").expect("valid id"),
                location,
                retention,
            },
            created,
        }
    }

    fn days(count: u32) -> Retention {
        Retention::Days(NonZeroU32::new(count).expect("non-zero"))
    }

    #[test]
    fn saved_backups_load_back_the_same() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = BackupStore::new(dir.path()).expect("store");
        assert_eq!(store.load().expect("first run"), None, "no file yet");

        let taken = UNIX_EPOCH + Duration::from_secs(86_400 * 5 + 7);
        let backups = vec![
            stored("b1", BackupLocation::Destination, days(30), taken),
            stored(
                "b2",
                BackupLocation::Storage(device("ext-ssd")),
                Retention::UntilRemoved,
                UNIX_EPOCH,
            ),
            // A device id spelled like the destination label must stay a device.
            stored(
                "b3",
                BackupLocation::Storage(device("destination")),
                days(1),
                taken,
            ),
        ];
        store.save(&backups).expect("saved");

        // A fresh store over the same folder opens the file.
        let mut again = BackupStore::new(dir.path()).expect("store");
        let loaded = again.load().expect("loaded").expect("a file");
        assert_eq!(loaded, backups);
        assert_eq!(loaded[0].created, taken);
    }

    #[test]
    fn expiry_counts_whole_days_from_creation() {
        let taken = UNIX_EPOCH + Duration::from_secs(86_400 * 10);
        let week = stored("b1", BackupLocation::Destination, days(7), taken);
        assert!(!week.is_expired(taken + Duration::from_secs(86_400 * 6 + 86_399)));
        assert!(week.is_expired(taken + Duration::from_secs(86_400 * 7)));
        // A clock set before the backup was taken never expires it.
        assert!(!week.is_expired(taken - Duration::from_secs(86_400 * 365)));
        // Until-removed expires at no age.
        let kept = stored(
            "b2",
            BackupLocation::Destination,
            Retention::UntilRemoved,
            taken,
        );
        assert!(!kept.is_expired(taken + Duration::from_secs(86_400 * 100_000)));
    }

    #[test]
    fn a_tampered_or_foreign_file_does_not_load() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = BackupStore::new(dir.path()).expect("store");
        store
            .save(&[stored(
                "b1",
                BackupLocation::Destination,
                days(30),
                UNIX_EPOCH,
            )])
            .expect("saved");
        let path = store.path().to_path_buf();
        let bytes = std::fs::read(&path).expect("read");

        let mut flipped = bytes.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 1;
        std::fs::write(&path, &flipped).expect("write");
        assert!(matches!(
            store.load(),
            Err(BackupStoreError::NotAuthentic(StateCryptoError::Decrypt))
        ));
        // The refused file stays in place.
        assert_eq!(std::fs::read(&path).expect("read"), flipped);

        std::fs::write(&path, b"not a sealed file").expect("write");
        assert!(matches!(
            store.load(),
            Err(BackupStoreError::NotAuthentic(_))
        ));
    }

    #[test]
    fn a_file_sealed_under_another_key_does_not_load() {
        let one = tempfile::tempdir().expect("dir");
        let mut store = BackupStore::new(one.path()).expect("store");
        store
            .save(&[stored(
                "b1",
                BackupLocation::Destination,
                days(30),
                UNIX_EPOCH,
            )])
            .expect("saved");

        let other = tempfile::tempdir().expect("dir");
        let mut other_store = BackupStore::new(other.path()).expect("store");
        std::fs::copy(store.path(), other_store.path()).expect("copy");
        assert!(matches!(
            other_store.load(),
            Err(BackupStoreError::NotAuthentic(StateCryptoError::Decrypt))
        ));
    }

    #[test]
    fn each_save_uses_a_fresh_nonce() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = BackupStore::new(dir.path()).expect("store");
        let backups = [stored(
            "b1",
            BackupLocation::Destination,
            days(30),
            UNIX_EPOCH,
        )];
        store.save(&backups).expect("saved");
        let first = std::fs::read(store.path()).expect("read");
        store.save(&backups).expect("saved again");
        let second = std::fs::read(store.path()).expect("read");
        // An unchanged list still seals under a new nonce.
        assert_ne!(first, second);
        assert_eq!(store.load().expect("loaded"), Some(backups.to_vec()));
    }

    #[test]
    fn decode_is_strict() {
        let valid = serde_json::json!({
            "version": 1,
            "backups": [{
                "id": "b1",
                "job": "MX-1",
                "location": "destination",
                "retention": {"days": 30},
                "created": {"secs": 0, "nanos": 0},
            }],
        });
        let decode_of = |value: &Value| decode(value.to_string().as_bytes());
        assert!(decode_of(&valid).is_ok());

        let cases = [
            // Another version is named, not guessed at.
            serde_json::json!({"version": 2, "backups": []}),
            serde_json::json!({"backups": []}),
            serde_json::json!([]),
        ];
        for value in cases {
            assert!(
                matches!(decode_of(&value), Err(BackupStoreError::UnknownVersion(_))),
                "{value}"
            );
        }

        let corrupt = [
            // No backup list, or a backup entry that is not an object.
            serde_json::json!({"version": 1}),
            serde_json::json!({"version": 1, "backups": ["b1"]}),
            // A blank id or a missing field.
            serde_json::json!({"version": 1, "backups": [{
                "id": " ", "job": "MX-1", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }]}),
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }]}),
            // A location in neither stored form, or an unusable device.
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "moon",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }]}),
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": {"device": ""},
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }]}),
            // A zero, missing or huge retention.
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": {"days": 0}, "created": {"secs": 0, "nanos": 0},
            }]}),
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": {"days": u64::from(u32::MAX) + 1}, "created": {"secs": 0, "nanos": 0},
            }]}),
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": "forever", "created": {"secs": 0, "nanos": 0},
            }]}),
            // A bad time.
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 1_000_000_000},
            }]}),
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": u64::MAX, "nanos": 999_999_999},
            }]}),
            // One backup id twice.
            serde_json::json!({"version": 1, "backups": [{
                "id": "b1", "job": "MX-1", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }, {
                "id": "b1", "job": "MX-2", "location": "destination",
                "retention": {"days": 30}, "created": {"secs": 0, "nanos": 0},
            }]}),
        ];
        for value in corrupt {
            assert!(
                matches!(decode_of(&value), Err(BackupStoreError::Corrupt(_))),
                "{value}"
            );
        }

        assert!(matches!(
            decode(b"not json"),
            Err(BackupStoreError::NotJson)
        ));
    }

    #[test]
    fn errors_name_their_condition() {
        let dir = tempfile::tempdir().expect("dir");
        let store = BackupStore::new(dir.path()).expect("store");
        // A message names the state file's role, never its contents.
        let message = BackupStoreError::NotAuthentic(StateCryptoError::Decrypt).to_string();
        assert!(message.contains("backup registry"));
        assert_eq!(store.path(), dir.path().join(FILE_NAME));
    }
}
