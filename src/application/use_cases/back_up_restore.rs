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
use crate::domain::entities::inventory::ComponentValue;
use crate::domain::entities::migration_job::MigrationJob;
use crate::migration::engine::git_files::Original;
use crate::migration::engine::git_originals::{Originals, Unreadable};
use crate::platform::abstraction::{StoreError, VariableStore};

/// The folder of the state folder that holds each job's originals.
const FOLDER: &str = "backups";

/// Why originals cannot be kept for this job. Nothing was written.
#[derive(Debug, PartialEq, Eq)]
pub enum BackupRefused {
    /// Writing backups to a storage device is not built.
    Storage,
    /// The job's id cannot name a folder.
    JobId,
}

impl fmt::Display for BackupRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Storage => "backups cannot be written to a storage device yet",
            Self::JobId => "the job's id cannot name a backup folder",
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
}

impl<'a> RestoreBackup<'a> {
    pub fn new(
        registry: &'a Mutex<BackupStore>,
        state_folder: &Path,
        job: &MigrationJob,
        at: SystemTime,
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
        })
    }

    /// Keeps one original, for the engine's `GitRestore::keep`.
    pub fn keep(&self, original: Original<'_>) -> Result<(), ()> {
        match &self.originals {
            Some((files, _)) => {
                self.register_once()?;
                files.keep(original)
            }
            None => Ok(()),
        }
    }

    /// Keeps what variable `name` holds, or that it is not set, always sealed: a
    /// value may hold a secret whatever its name.
    fn keep_variable(&self, name: &str, current: Option<&ComponentValue>) -> Result<(), ()> {
        match &self.originals {
            Some((_, variables)) => {
                self.register_once()?;
                variables.keep(Original {
                    path: &digest(name),
                    bytes: Some(&encode(current)),
                    sensitive: true,
                })
            }
            None => Ok(()),
        }
    }

    /// What `name` held when this job first came to it: `None` when nothing of it
    /// was kept, `Some(None)` when it was not set.
    pub fn first_value(&self, name: &str) -> Result<Option<Option<ComponentValue>>, Unreadable> {
        let Some((_, variables)) = &self.originals else {
            return Ok(None);
        };
        let Some(first) = variables.records(&digest(name))?.into_iter().next() else {
            return Ok(None);
        };
        let first = first?;
        decode(first.bytes().ok_or(Unreadable)?).map(Some)
    }

    fn register_once(&self) -> Result<(), ()> {
        if !self.registered.get() {
            self.register()?;
            self.registered.set(true);
        }
        Ok(())
    }

    /// Adds this job's entry, unless it is there; the one there keeps its time and
    /// retention.
    fn register(&self) -> Result<(), ()> {
        let mut registry = self.registry.lock().map_err(|_| ())?;
        let mut backups = registry.load().map_err(|_| ())?.unwrap_or_default();
        // Windows folder names ignore case, so two such jobs would share one.
        let held = backups
            .iter()
            .find(|b| b.backup.id.eq_ignore_ascii_case(&self.entry.backup.id));
        match held {
            Some(held) if held.backup.job == self.entry.backup.job => Ok(()),
            Some(_) => Err(()),
            None => {
                backups.push(self.entry.clone());
                registry.save(&backups).map_err(|_| ())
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
            .keep_variable(name, current.as_ref())
            .map_err(|()| {
                StoreError("the present value could not be kept; nothing was written".to_owned())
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

/// A value with its type, so that it goes back as it was.
fn encode(value: Option<&ComponentValue>) -> Vec<u8> {
    match value {
        None => Value::Null,
        Some(ComponentValue::Text(text)) => serde_json::json!({ "text": text }),
        Some(ComponentValue::Expandable(text)) => serde_json::json!({ "expandable": text }),
        Some(ComponentValue::Raw { native_type, bytes }) => {
            serde_json::json!({ "raw": native_type, "bytes": bytes })
        }
    }
    .to_string()
    .into_bytes()
}

fn decode(stored: &[u8]) -> Result<Option<ComponentValue>, Unreadable> {
    let value: Value = serde_json::from_slice(stored).map_err(|_| Unreadable)?;
    if value.is_null() {
        return Ok(None);
    }
    if let Some(text) = value.get("text").and_then(Value::as_str) {
        return Ok(Some(ComponentValue::Text(text.to_owned())));
    }
    if let Some(text) = value.get("expandable").and_then(Value::as_str) {
        return Ok(Some(ComponentValue::Expandable(text.to_owned())));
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
    Ok(Some(ComponentValue::Raw { native_type, bytes }))
}

#[cfg(test)]
mod tests;
