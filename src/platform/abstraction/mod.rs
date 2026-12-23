//! OS-independent platform traits (`ARCHITECTURE.md` §4).
//!
//! Adapters only read: scanning and diagnostics never modify the source device
//! (`SPEC.md` §6). [`PlatformAdapter`] therefore has no method that changes the system.
//! Restore writes go through separate traits, such as [`VariableStore`], used only on
//! the destination (ADR 0005), and plugin processes are started through
//! [`ProcessContainer`].

use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, ComponentValue, EnvironmentComponent};
use crate::domain::entities::plugin::ResourceLimits;
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint, ScanArea};

/// A date and time on the user's own clock, to the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
    /// 0 to 23.
    pub hour: u8,
    pub minute: u8,
}

/// Something an adapter may or may not be able to do on its OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlatformCapability {
    DiscoverApplications,
    InspectEnvironment,
    CollectDiagnostics,
    /// Free space in a folder, for a transfer target (`SPEC.md` §10).
    MeasureFreeSpace,
    /// The folder this installation keeps its own operational state in
    /// (`ARCHITECTURE.md` §14).
    LocateDataFolder,
    /// The user's documents folder, where reports are written.
    LocateDocumentsFolder,
    /// A stored time as the user's clock shows it.
    LocalTime,
    /// The user's profile folder, under which configuration files are read.
    LocateProfileFolder,
    /// Asking the user to pick a folder, with the system's dialog.
    ChooseFolder,
}

/// Why a platform operation did not produce a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// The adapter cannot do this on its OS. Unsupported capabilities are explicit,
    /// never an empty result (`ARCHITECTURE.md` §4).
    Unsupported(PlatformCapability),
    /// The operation needs elevation the user has not granted (Diagnostics mockup).
    ElevationRequired(PlatformCapability),
    /// The operation failed. The message is shown to the user and logged, so it must not
    /// contain secrets (`SECURITY.md` §15).
    Failed {
        capability: PlatformCapability,
        message: String,
    },
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(c) => write!(f, "{c:?} is not supported on this platform"),
            Self::ElevationRequired(c) => write!(f, "{c:?} needs administrator approval"),
            Self::Failed {
                capability,
                message,
            } => write!(f, "{capability:?} failed: {message}"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// This user's profile folder, and the variables of the source that can make an
/// application look elsewhere, by name. Only the ones a strategy asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserProfile {
    pub folder: PathBuf,
    pub variables: Vec<(String, String)>,
}

/// Read-only access to the OS of one device.
///
/// Synchronous: callers run it off the UI thread (`ARCHITECTURE.md` §20: long-running
/// tasks never block rendering).
pub trait PlatformAdapter: Send + Sync {
    /// Whether the adapter can perform `capability` on this OS.
    fn supports(&self, capability: PlatformCapability) -> bool;

    // Each operation returns what it read plus the entries it could not read. `Err` means
    // the whole operation failed or is unsupported.

    fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError>;

    fn inspect_environment(&self) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError>;

    fn collect_system_diagnostics(&self) -> Result<Findings<DeviceCapabilities>, PlatformError>;

    /// Where this user's configuration files are. No default: an adapter that wraps
    /// another must pass it on.
    fn user_profile(&self) -> Result<UserProfile, PlatformError>;

    /// A fingerprint of `area`'s current state, read without scanning it, so a rescan
    /// can skip an unchanged area (`SPEC.md` §6). It must change whenever the area's
    /// findings could change. Return `Ok(None)` when the platform cannot guarantee
    /// that: the area is then always rescanned.
    fn area_fingerprint(&self, area: ScanArea) -> Result<Option<Fingerprint>, PlatformError> {
        let _ = area;
        Ok(None)
    }

    /// Bytes the current user can still write in the existing folder `dir`, after
    /// quotas. Read-only.
    fn free_space(&self, dir: &Path) -> Result<u64, PlatformError> {
        let _ = dir;
        Err(PlatformError::Unsupported(
            PlatformCapability::MeasureFreeSpace,
        ))
    }

    /// The name this computer goes by on the network, as the OS holds it: unverified
    /// text, to be cleaned before it is shown. `None` when the platform cannot say.
    fn computer_name(&self) -> Option<String> {
        None
    }

    /// Asks the user to pick a folder, with the system's own dialog, and waits for the
    /// answer: never call it on the UI thread. `None` when the user cancels.
    fn choose_folder(&self, _title: &str) -> Result<Option<PathBuf>, PlatformError> {
        Err(PlatformError::Unsupported(PlatformCapability::ChooseFolder))
    }

    /// The folder this installation keeps its own state in. This names the folder
    /// only; the application creates it, because adapters never write.
    fn data_folder(&self) -> Result<PathBuf, PlatformError> {
        Err(PlatformError::Unsupported(
            PlatformCapability::LocateDataFolder,
        ))
    }

    /// The user's documents folder, wherever the user has moved it. This names the
    /// folder only.
    fn documents_folder(&self) -> Result<PathBuf, PlatformError> {
        Err(PlatformError::Unsupported(
            PlatformCapability::LocateDocumentsFolder,
        ))
    }

    /// `at` in this computer's time zone, with the daylight saving in force then.
    fn local_time(&self, at: SystemTime) -> Result<LocalTime, PlatformError> {
        let _ = at;
        Err(PlatformError::Unsupported(PlatformCapability::LocalTime))
    }
}

/// A read or write of a destination variable that failed. The message is shown to the
/// user and logged, so it never contains the value (`SECURITY.md` §15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

/// The destination's persisted user environment variables, read and written by the
/// restore engine (`ARCHITECTURE.md` §5, ADR 0005). Names are matched as the platform
/// matches them; on Windows, without regard to case.
pub trait VariableStore {
    /// The stored value, or `None` when the variable is not set.
    fn read_variable(&self, name: &str) -> Result<Option<ComponentValue>, StoreError>;

    /// Store `value` as given: an expandable value stays expandable.
    fn write_variable(&mut self, name: &str, value: &ComponentValue) -> Result<(), StoreError>;

    /// Remove the variable, to roll a restore back. Removing one that is not set is
    /// not an error.
    fn remove_variable(&mut self, name: &str) -> Result<(), StoreError>;

    /// Tell running programs that variables changed, once after a batch of writes.
    /// May wait for other programs: never call it on the UI thread.
    fn announce_changes(&mut self) -> Result<(), StoreError>;
}

/// What to start for a plugin, and what it may use.
pub struct Launch<'a> {
    /// Identifies the plugin's container; one process per plugin runs at a time.
    pub plugin_id: &'a str,
    /// The plugin's executable, in a folder MigrateX owns for it: the process may read
    /// that folder.
    pub program: &'a Path,
    /// The plugin's storage folder, its working directory and the one it may write.
    pub storage: &'a Path,
    pub limits: ResourceLimits,
}

/// A running, contained process and its standard input and output.
pub struct Contained {
    pub stdin: Box<dyn Write + Send>,
    pub stdout: Box<dyn Read + Send>,
    /// Dropping it ends the process and every process it started. One it asks a system
    /// service to start is not among them.
    pub guard: Box<dyn Send>,
}

/// Starts a plugin's process cut off from the user's files, registry and network,
/// unable to start other processes, within its CPU and memory limits (`SECURITY.md` §9.1, §9.3, ADR 0006).
pub trait ProcessContainer {
    /// Starts the program with no arguments and none of the host's environment beyond
    /// what the OS needs. It never runs uncontained: if containment cannot be set up,
    /// this is an error and nothing is left running.
    fn launch(&self, launch: &Launch<'_>) -> io::Result<Contained>;
}

/// An in-memory adapter for tests. Tests never read the host's registry or environment.
#[cfg(test)]
pub mod fixture {
    use super::*;

    #[derive(Clone, Debug, Default)]
    pub struct FixtureAdapter {
        pub applications: Option<Findings<Vec<ApplicationInfo>>>,
        pub environment: Option<Findings<Vec<EnvironmentComponent>>>,
        pub diagnostics: Option<Findings<DeviceCapabilities>>,
        pub profile: Option<UserProfile>,
        /// The computer's name, `THIS-PC` when a test names none.
        pub name: Option<String>,
        /// What the user picks in the folder dialog; `None` cancels.
        pub folder: Option<PathBuf>,
    }

    impl FixtureAdapter {
        fn result<T: Clone>(
            value: &Option<T>,
            capability: PlatformCapability,
        ) -> Result<T, PlatformError> {
            value.clone().ok_or(PlatformError::Unsupported(capability))
        }
    }

    impl PlatformAdapter for FixtureAdapter {
        fn choose_folder(&self, _: &str) -> Result<Option<PathBuf>, PlatformError> {
            Ok(self.folder.clone())
        }

        fn computer_name(&self) -> Option<String> {
            Some(self.name.clone().unwrap_or_else(|| "THIS-PC".to_owned()))
        }

        fn supports(&self, capability: PlatformCapability) -> bool {
            match capability {
                PlatformCapability::DiscoverApplications => self.applications.is_some(),
                PlatformCapability::InspectEnvironment => self.environment.is_some(),
                PlatformCapability::CollectDiagnostics => self.diagnostics.is_some(),
                // Uses the trait's default, which reports it unsupported.
                PlatformCapability::MeasureFreeSpace
                | PlatformCapability::LocateDocumentsFolder
                | PlatformCapability::LocalTime => false,
                // Uses the trait's default: tests name their own folders.
                PlatformCapability::LocateDataFolder => false,
                PlatformCapability::LocateProfileFolder => self.profile.is_some(),
                PlatformCapability::ChooseFolder => true,
            }
        }

        fn user_profile(&self) -> Result<UserProfile, PlatformError> {
            Self::result(&self.profile, PlatformCapability::LocateProfileFolder)
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            Self::result(&self.applications, PlatformCapability::DiscoverApplications)
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            Self::result(&self.environment, PlatformCapability::InspectEnvironment)
        }

        fn collect_system_diagnostics(
            &self,
        ) -> Result<Findings<DeviceCapabilities>, PlatformError> {
            Self::result(&self.diagnostics, PlatformCapability::CollectDiagnostics)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::FixtureAdapter;
    use super::*;
    use crate::domain::entities::inventory::Freshness;

    fn app() -> ApplicationInfo {
        ApplicationInfo {
            key: "Fixture Editor".to_owned(),
            name: "Fixture Editor".to_owned(),
            version: Some("1.0".to_owned()),
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }
    }

    /// Adapters are used as `Box<dyn PlatformAdapter>` across threads.
    #[test]
    fn adapter_is_object_safe_and_thread_safe() {
        fn assert_send_sync<T: Send + Sync + ?Sized>() {}
        assert_send_sync::<dyn PlatformAdapter>();
        let adapter: Box<dyn PlatformAdapter> = Box::new(FixtureAdapter {
            applications: Some(Findings::complete(vec![app()])),
            ..FixtureAdapter::default()
        });
        assert_eq!(
            adapter.discover_applications(),
            Ok(Findings::complete(vec![app()]))
        );
    }

    #[test]
    fn error_messages_name_the_operation() {
        let c = PlatformCapability::CollectDiagnostics;
        let cases = [
            (PlatformError::Unsupported(c), "not supported"),
            (
                PlatformError::ElevationRequired(c),
                "administrator approval",
            ),
            (
                PlatformError::Failed {
                    capability: c,
                    message: "fixture fault".to_owned(),
                },
                "failed: fixture fault",
            ),
        ];
        for (error, expected) in cases {
            let text = error.to_string();
            assert!(
                text.starts_with("CollectDiagnostics") && text.contains(expected),
                "{text}"
            );
        }
    }

    #[test]
    fn local_time_is_unsupported_unless_an_adapter_gives_it() {
        let adapter = FixtureAdapter::default();
        assert_eq!(
            adapter.local_time(SystemTime::UNIX_EPOCH),
            Err(PlatformError::Unsupported(PlatformCapability::LocalTime))
        );
    }

    #[test]
    fn free_space_is_unsupported_unless_an_adapter_measures_it() {
        let adapter = FixtureAdapter::default();
        assert!(!adapter.supports(PlatformCapability::MeasureFreeSpace));
        assert_eq!(
            adapter.free_space(std::path::Path::new("anywhere")),
            Err(PlatformError::Unsupported(
                PlatformCapability::MeasureFreeSpace
            ))
        );
    }

    #[test]
    fn unsupported_is_explicit_not_empty() {
        let adapter = FixtureAdapter {
            applications: Some(Findings::complete(vec![])),
            ..FixtureAdapter::default()
        };
        assert!(adapter.supports(PlatformCapability::DiscoverApplications));
        assert_eq!(
            adapter.discover_applications(),
            Ok(Findings::complete(vec![]))
        );
        assert!(!adapter.supports(PlatformCapability::InspectEnvironment));
        assert_eq!(
            adapter.inspect_environment(),
            Err(PlatformError::Unsupported(
                PlatformCapability::InspectEnvironment
            ))
        );
        assert_eq!(
            adapter.collect_system_diagnostics(),
            Err(PlatformError::Unsupported(
                PlatformCapability::CollectDiagnostics
            ))
        );
    }
}
