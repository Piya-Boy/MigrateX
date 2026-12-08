//! Installing, updating, rolling back and removing a plugin, each recorded in the
//! security audit log once it has happened (`SECURITY.md` §9.4: record installation and
//! update events). The application layer calls both the plugins layer and the audit log
//! (`ARCHITECTURE.md` §2).
//!
//! An event is recorded only after its action succeeded. If recording fails, the
//! action has still happened and the error says so: the caller must tell the user
//! that the audit log missed it. Installing from a source (download, signature check)
//! does not exist yet: these take a plugin already built.

use std::fmt;
use std::io::{self, Write};
use std::time::SystemTime;

use crate::domain::entities::plugin::{Plugin, PluginRelease};
use crate::domain::errors::PluginError;
use crate::infrastructure::logging::audit::{AuditError, AuditLog, PluginAction, SecurityEvent};
use crate::plugins::storage::PluginStorage;

#[derive(Debug)]
pub enum PluginActionError {
    /// The action was refused; nothing changed.
    Plugin(PluginError),
    /// The storage folder could not be created or removed.
    Storage(io::Error),
    /// The action happened, but the audit log did not record it.
    NotRecorded(AuditError),
}

impl fmt::Display for PluginActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plugin(e) => e.fmt(f),
            Self::Storage(e) => write!(f, "the plugin's storage folder: {e}"),
            Self::NotRecorded(e) => {
                write!(f, "done, but the audit log did not record it: {e}")
            }
        }
    }
}

impl std::error::Error for PluginActionError {}

fn record<W: Write>(
    log: &mut AuditLog<W>,
    at: SystemTime,
    action: PluginAction,
    plugin: &Plugin,
) -> Result<(), PluginActionError> {
    log.record(at, &SecurityEvent::plugin(action, plugin))
        .map_err(PluginActionError::NotRecorded)
}

/// Creates the plugin's storage folder, then records the install.
pub fn install<W: Write>(
    plugin: &Plugin,
    storage: &PluginStorage,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> Result<(), PluginActionError> {
    storage.create(plugin).map_err(PluginActionError::Storage)?;
    record(log, at, PluginAction::Installed, plugin)
}

/// Updates the plugin, then records the update.
pub fn update<W: Write>(
    plugin: &mut Plugin,
    release: PluginRelease,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> Result<(), PluginActionError> {
    plugin.update(release).map_err(PluginActionError::Plugin)?;
    record(log, at, PluginAction::Updated, plugin)
}

/// Rolls the plugin back, then records the rollback: it changes the version and the
/// trust, as an update does.
pub fn roll_back<W: Write>(
    plugin: &mut Plugin,
    release: PluginRelease,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> Result<(), PluginActionError> {
    plugin
        .roll_back(release)
        .map_err(PluginActionError::Plugin)?;
    record(log, at, PluginAction::RolledBack, plugin)
}

/// Removes the plugin's storage folder, then records the removal.
pub fn uninstall<W: Write>(
    plugin: &Plugin,
    storage: &PluginStorage,
    log: &mut AuditLog<W>,
    at: SystemTime,
) -> Result<(), PluginActionError> {
    storage.remove(plugin).map_err(PluginActionError::Storage)?;
    record(log, at, PluginAction::Removed, plugin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::plugin::{
        PluginOrigin, PluginRuntime, PluginSettings, PluginSource, ReleaseChannel, ResourceLimits,
    };
    use crate::infrastructure::logging::audit::{ChainEnd, verify};
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    fn release(version: &str) -> PluginRelease {
        PluginRelease {
            version: version.to_owned(),
            permissions: vec![],
            dependencies: vec![],
            origin: PluginOrigin {
                source: PluginSource::OfficialMarketplace,
                signature_valid: true,
            },
        }
    }

    fn plugin() -> Plugin {
        Plugin::new(
            "db-dump",
            "Fixture",
            PluginRuntime::ExternalProcess,
            release("2.1.0"),
            PluginSettings {
                channel: ReleaseChannel::Stable,
                limits: ResourceLimits::new(10, 64).expect("in range"),
            },
        )
        .expect("valid plugin")
    }

    fn at(s: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(s)
    }

    /// Codes and subjects of the log's lines, after checking its chain.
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
    fn each_action_is_recorded_after_it_happens() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let mut p = plugin();
        install(&p, &storage, &mut log, at(1)).expect("installed");
        assert!(storage.folder(&p).is_dir());
        let mut unsigned = release("2.2.0");
        unsigned.origin.signature_valid = false;
        update(&mut p, unsigned, &mut log, at(2)).expect("updated");
        roll_back(&mut p, release("2.1.0"), &mut log, at(3)).expect("rolled back");
        uninstall(&p, &storage, &mut log, at(4)).expect("removed");
        assert!(!storage.folder(&p).exists());
        assert_eq!(
            entries(log),
            [
                "plugin-installed db-dump:2.1.0 verified",
                "plugin-updated db-dump:2.2.0 unverified",
                "plugin-rolled-back db-dump:2.1.0 verified",
                "plugin-removed db-dump:2.1.0 verified",
            ]
        );
    }

    #[test]
    fn a_failed_action_is_not_recorded() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let mut p = plugin();
        fs::create_dir(storage.folder(&p)).expect("left over");
        assert!(matches!(
            install(&p, &storage, &mut log, at(1)),
            Err(PluginActionError::Storage(_))
        ));
        assert!(matches!(
            update(&mut p, release("2.1.0"), &mut log, at(2)),
            Err(PluginActionError::Plugin(PluginError::SameVersion))
        ));
        assert!(matches!(
            roll_back(&mut p, release("1.0.0"), &mut log, at(3)),
            Err(PluginActionError::Plugin(PluginError::NotInHistory(_)))
        ));
        fs::remove_dir(storage.folder(&p)).expect("removed");
        fs::write(storage.folder(&p), b"not a folder").expect("written");
        assert!(matches!(
            uninstall(&p, &storage, &mut log, at(4)),
            Err(PluginActionError::Storage(_))
        ));
        assert!(entries(log).is_empty());
    }

    /// A writer that refuses every write.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn an_action_the_log_missed_says_so() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let mut log = AuditLog::new(Broken, ChainEnd::EMPTY);
        let p = plugin();
        assert!(matches!(
            install(&p, &storage, &mut log, at(1)),
            Err(PluginActionError::NotRecorded(_))
        ));
        assert!(storage.folder(&p).is_dir(), "the install happened");
    }
}
