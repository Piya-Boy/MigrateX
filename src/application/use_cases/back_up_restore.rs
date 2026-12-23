//! Keeping what a restore replaces, and registering it (`SPEC.md` §9, `SECURITY.md`
//! §6.1, §7.3). The registry entry is saved before the first original is kept, so no
//! original is left that the registry does not know of; an error at any point keeps
//! nothing more, and the engine then writes nothing. A first restore and a resumed
//! one use the same job folder and entry.
//!
//! Git's files are kept through the engine's own hook; a variable's earlier value is
//! kept by [`BackedUpStore`], which the restore writes through.

use std::cell::Cell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::application::services::backup_registry::{BackupStore, StoredBackup};
use crate::domain::entities::backup::{Backup, BackupLocation};
use crate::domain::entities::configuration::ConfigFile;
use crate::domain::entities::inventory::ComponentValue;
use crate::domain::entities::migration_job::MigrationJob;
use crate::migration::engine::git_files::Original;
use crate::migration::engine::git_originals::{NotKept, Originals, Unreadable};
use crate::platform::abstraction::{StoreError, VariableStore};

/// The folder of the state folder that holds each job's originals.
const FOLDER: &str = "backups";

/// Whether the job is restoring for the first time, or again: a resume or a rollback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    First,
    Again,
}

/// Why originals cannot be kept for this job. Nothing was written.
#[derive(Debug, PartialEq, Eq)]
pub enum BackupRefused {
    /// Writing backups to a storage device is not built.
    Storage,
    /// The job's id cannot name a folder.
    JobId,
    /// A first run found a backup already held under its job's id.
    Taken,
    /// Whether one is held cannot be told: the registry cannot be read.
    Registry,
}

impl fmt::Display for BackupRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Storage => "backups cannot be written to a storage device yet",
            Self::JobId => "the job's id cannot name a backup folder",
            Self::Taken => "a backup is already held under this job's id",
            Self::Registry => "the backup registry cannot be read",
        })
    }
}

impl std::error::Error for BackupRefused {}

/// Where one job's originals go. `registry` is the one store of its folder, shared by
/// every job: each change to it is loaded and saved under the lock.
pub struct RestoreBackup<'a> {
    registry: &'a Mutex<BackupStore>,
    entry: StoredBackup,
    /// The originals of files and of variables; none when the user turned off
    /// backing up before overwriting.
    originals: Option<(Originals, Originals)>,
    registered: Cell<bool>,
    run: Run,
}

impl<'a> RestoreBackup<'a> {
    pub fn new(
        registry: &'a Mutex<BackupStore>,
        state_folder: &Path,
        job: &MigrationJob,
        at: SystemTime,
        run: Run,
    ) -> Result<Self, BackupRefused> {
        let policy = &job.plan().backup;
        let job = job.id();
        if policy.before_overwrite && policy.location != BackupLocation::Destination {
            return Err(BackupRefused::Storage);
        }
        let id = job.as_str();
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(BackupRefused::JobId);
        }
        let name = format!("job-{id}");
        let folder: PathBuf = state_folder.join(FOLDER).join(&name);
        // Only the same job going again may add to what is held: another job's
        // originals under this id would be taken for its own.
        if run == Run::First && policy.before_overwrite {
            let mut store = registry.lock().map_err(|_| BackupRefused::Registry)?;
            let listed = store.load().map_err(|_| BackupRefused::Registry)?;
            let listed = listed.unwrap_or_default();
            // The folder too: records outlive a registry that was reset. Either that
            // cannot be looked at counts as there.
            if listed
                .iter()
                .any(|b| b.backup.id.eq_ignore_ascii_case(&name))
                || !matches!(folder.try_exists(), Ok(false))
            {
                return Err(BackupRefused::Taken);
            }
        }
        Ok(Self {
            registry,
            entry: StoredBackup {
                backup: Backup {
                    id: name,
                    job: job.clone(),
                    location: BackupLocation::Destination,
                    retention: policy.retention,
                },
                created: at,
            },
            originals: policy.before_overwrite.then(|| {
                let variables = folder.join("variables");
                (
                    Originals::new(folder.join("records"), folder.join("keys")),
                    Originals::named(variables.join("records"), variables.join("keys"), is_digest),
                )
            }),
            registered: Cell::new(false),
            run,
        })
    }

    /// Keeps one original, for the engine's `GitRestore::keep`.
    pub fn keep(&self, original: Original<'_>) -> Result<(), NotKept> {
        match &self.originals {
            Some((files, _)) => {
                self.register_once()?;
                files.keep(original).map_err(|()| NotKept::Write)
            }
            None => Ok(()),
        }
    }

    /// Keeps one change to variable `name`: what it holds, or that it is not set,
    /// and what is about to be written. Always sealed, since a value may hold a
    /// secret whatever its name.
    fn keep_variable(
        &self,
        name: &str,
        before: Option<&ComponentValue>,
        after: &ComponentValue,
    ) -> Result<(), NotKept> {
        match &self.originals {
            Some((_, variables)) => {
                self.register_once()?;
                let entry = Original {
                    path: &digest(name),
                    bytes: Some(&encode(before, after)),
                    sensitive: true,
                };
                variables.keep_latest(entry).map_err(|()| NotKept::Write)
            }
            None => Ok(()),
        }
    }

    /// Whether this job keeps what it replaces.
    pub fn is_on(&self) -> bool {
        self.originals.is_some()
    }

    /// The last change this job made to `name`, `None` when it made none.
    pub fn last_change(&self, name: &str) -> Result<Option<Change>, Unreadable> {
        let Some((_, variables)) = &self.originals else {
            return Ok(None);
        };
        let Some(last) = variables.records(&digest(name))?.pop() else {
            return Ok(None);
        };
        decode(last?.bytes().ok_or(Unreadable)?).map(Some)
    }

    fn register_once(&self) -> Result<(), NotKept> {
        if !self.registered.get() {
            self.register()?;
            self.registered.set(true);
        }
        Ok(())
    }

    /// Adds this job's entry. A resume or rollback that finds it leaves it, with its
    /// time and retention; a first run that finds it fails.
    fn register(&self) -> Result<(), NotKept> {
        let mut registry = self.registry.lock().map_err(|_| NotKept::Registry)?;
        let mut backups = registry
            .load()
            .map_err(|_| NotKept::Registry)?
            .unwrap_or_default();
        // Windows folder names ignore case, so two such jobs would share one.
        let held = backups
            .iter()
            .find(|b| b.backup.id.eq_ignore_ascii_case(&self.entry.backup.id));
        match held {
            // A first run that finds one now lost a race to another of its id.
            Some(held) if self.run == Run::Again && held.backup.job == self.entry.backup.job => {
                Ok(())
            }
            Some(_) => Err(NotKept::Held),
            None => {
                backups.push(self.entry.clone());
                registry.save(&backups).map_err(|_| NotKept::Registry)
            }
        }
    }
}

/// The destination's variables with each earlier value kept before it is written
/// over; if it cannot be kept, it is not written. A rollback writes through the
/// store itself, not through this.
pub struct BackedUpStore<'a, 'b> {
    pub inner: &'a mut dyn VariableStore,
    pub backup: &'a RestoreBackup<'b>,
}

impl VariableStore for BackedUpStore<'_, '_> {
    fn read_variable(&self, name: &str) -> Result<Option<ComponentValue>, StoreError> {
        self.inner.read_variable(name)
    }

    fn write_variable(&mut self, name: &str, value: &ComponentValue) -> Result<(), StoreError> {
        let current = self.inner.read_variable(name)?;
        self.backup
            .keep_variable(name, current.as_ref(), value)
            .map_err(|why| {
                StoreError(format!(
                    "the present value could not be kept; nothing was written: {why}"
                ))
            })?;
        self.inner.write_variable(name, value)
    }

    fn remove_variable(&mut self, name: &str) -> Result<(), StoreError> {
        self.inner.remove_variable(name)
    }

    fn announce_changes(&mut self) -> Result<(), StoreError> {
        self.inner.announce_changes()
    }
}

/// A variable's name as a file name: names are untrusted text, and Windows ignores
/// their case.
fn digest(name: &str) -> String {
    Sha256::digest(name.to_lowercase().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn is_digest(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A change to one variable: what it held, `None` when it was not set, and what
/// was written.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub before: Option<ComponentValue>,
    pub after: ComponentValue,
}

/// Git's files as a restore takes them; their keeper is the job's [`RestoreBackup`].
pub struct GitFiles<'a> {
    pub profile: &'a Path,
    pub files: &'a [ConfigFile],
    pub environment: &'a [(String, String)],
}

/// Both values with their types, so that each goes back as it was.
fn encode(before: Option<&ComponentValue>, after: &ComponentValue) -> Vec<u8> {
    serde_json::json!({
        "before": before.map(typed),
        "after": typed(after),
    })
    .to_string()
    .into_bytes()
}

fn typed(value: &ComponentValue) -> Value {
    match value {
        ComponentValue::Text(text) => serde_json::json!({ "text": text }),
        ComponentValue::Expandable(text) => serde_json::json!({ "expandable": text }),
        ComponentValue::Raw { native_type, bytes } => {
            serde_json::json!({ "raw": native_type, "bytes": bytes })
        }
    }
}

fn decode(stored: &[u8]) -> Result<Change, Unreadable> {
    let value: Value = serde_json::from_slice(stored).map_err(|_| Unreadable)?;
    let before = match value.get("before").ok_or(Unreadable)? {
        Value::Null => None,
        before => Some(untyped(before)?),
    };
    Ok(Change {
        before,
        after: untyped(value.get("after").ok_or(Unreadable)?)?,
    })
}

fn untyped(value: &Value) -> Result<ComponentValue, Unreadable> {
    if let Some(text) = value.get("text").and_then(Value::as_str) {
        return Ok(ComponentValue::Text(text.to_owned()));
    }
    if let Some(text) = value.get("expandable").and_then(Value::as_str) {
        return Ok(ComponentValue::Expandable(text.to_owned()));
    }
    let native_type = value
        .get("raw")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(Unreadable)?;
    let bytes = value
        .get("bytes")
        .and_then(Value::as_array)
        .ok_or(Unreadable)?
        .iter()
        .map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok()))
        .collect::<Option<Vec<u8>>>()
        .ok_or(Unreadable)?;
    Ok(ComponentValue::Raw { native_type, bytes })
}

#[cfg(test)]
mod tests;
