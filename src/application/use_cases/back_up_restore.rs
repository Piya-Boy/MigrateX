//! Keeping what a restore replaces, and registering it (`SPEC.md` §9, `SECURITY.md`
//! §6.1, §7.3). The registry entry is saved before the first original is kept, so no
//! original is left that the registry does not know of; an error at any point keeps
//! nothing more, and the engine then writes nothing. A first restore and a resumed
//! one use the same job folder and entry.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use crate::application::services::backup_registry::{BackupStore, StoredBackup};
use crate::domain::entities::backup::{Backup, BackupLocation};
use crate::domain::entities::migration_job::MigrationJob;
use crate::migration::engine::git_files::Original;
use crate::migration::engine::git_originals::Originals;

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
    /// None when the user turned off backing up before overwriting.
    originals: Option<Originals>,
    registered: bool,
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
            originals: policy
                .before_overwrite
                .then(|| Originals::new(folder.join("records"), folder.join("keys"))),
            registered: false,
        })
    }

    /// Keeps one original, for the engine's `GitRestore::keep`.
    pub fn keep(&mut self, original: Original<'_>) -> Result<(), ()> {
        if self.originals.is_none() {
            return Ok(());
        }
        if !self.registered {
            self.register()?;
            self.registered = true;
        }
        match &self.originals {
            Some(originals) => originals.keep(original),
            None => Ok(()),
        }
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

#[cfg(test)]
mod tests;
