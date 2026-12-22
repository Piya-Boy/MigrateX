//! The folders MigrateX writes to on this computer: its state (`ARCHITECTURE.md` §14)
//! and the reports the user generates.
//!
//! The platform adapter only names the folder (`PlatformAdapter::data_folder`), because
//! adapters never write. This service creates it, so the stores (`DeviceStore`,
//! `JobStateStore`, `BackupStore`) keep taking a caller-supplied folder and stay
//! testable against a temporary one. Operational state lives here, apart from migration
//! payload storage, which is the folder the user chose for packages.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::platform::abstraction::{PlatformAdapter, PlatformError};

/// Why one of these folders could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateFolderError {
    /// The platform did not name a folder (unsupported, or the variable it reads is
    /// unset).
    Locate(PlatformError),
    /// The folder exists on no path the app can use: a parent is refused, or a file
    /// already sits where the folder goes.
    Create { path: PathBuf, message: String },
}

impl fmt::Display for StateFolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locate(e) => write!(f, "the folder could not be located: {e}"),
            Self::Create { path, message } => {
                write!(f, "{} could not be created: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for StateFolderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Locate(e) => Some(e),
            Self::Create { .. } => None,
        }
    }
}

/// The state folder, created if this is the first run.
///
/// An existing folder is reused; a file where the folder goes is refused rather than
/// replaced, so a mistyped base path never costs the user a file.
pub fn open(adapter: &dyn PlatformAdapter) -> Result<PathBuf, StateFolderError> {
    let folder = adapter.data_folder().map_err(StateFolderError::Locate)?;
    create(&folder)?;
    Ok(folder)
}

/// Where generated reports go, `MigrateX\\reports` in the user's documents, created on
/// first use (owner decision Q-018).
pub fn reports(adapter: &dyn PlatformAdapter) -> Result<PathBuf, StateFolderError> {
    let folder = adapter
        .documents_folder()
        .map_err(StateFolderError::Locate)?
        .join("MigrateX")
        .join("reports");
    create(&folder)?;
    Ok(folder)
}

/// Creates `folder` and any missing parents. `create_dir_all` treats an existing
/// directory as success and fails on anything else at the path.
fn create(folder: &Path) -> Result<(), StateFolderError> {
    fs::create_dir_all(folder).map_err(|e| StateFolderError::Create {
        path: folder.to_path_buf(),
        message: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device_capabilities::DeviceCapabilities;
    use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent};
    use crate::domain::entities::scan_snapshot::Findings;
    use crate::platform::abstraction::PlatformCapability;
    use crate::platform::abstraction::UserProfile;

    /// An adapter that names a folder the test chose, or none at all.
    #[derive(Clone, Debug)]
    struct Named(Option<PathBuf>);

    impl PlatformAdapter for Named {
        fn supports(&self, capability: PlatformCapability) -> bool {
            capability == PlatformCapability::LocateDataFolder && self.0.is_some()
        }

        fn user_profile(&self) -> Result<UserProfile, PlatformError> {
            Err(PlatformError::Unsupported(
                PlatformCapability::LocateProfileFolder,
            ))
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            Err(PlatformError::Unsupported(
                PlatformCapability::DiscoverApplications,
            ))
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            Err(PlatformError::Unsupported(
                PlatformCapability::InspectEnvironment,
            ))
        }

        fn collect_system_diagnostics(
            &self,
        ) -> Result<Findings<DeviceCapabilities>, PlatformError> {
            Err(PlatformError::Unsupported(
                PlatformCapability::CollectDiagnostics,
            ))
        }

        fn data_folder(&self) -> Result<PathBuf, PlatformError> {
            self.0.clone().ok_or(PlatformError::Unsupported(
                PlatformCapability::LocateDataFolder,
            ))
        }

        fn documents_folder(&self) -> Result<PathBuf, PlatformError> {
            self.0.clone().ok_or(PlatformError::Unsupported(
                PlatformCapability::LocateDocumentsFolder,
            ))
        }
    }

    #[test]
    fn names_and_creates_the_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("MigrateX");
        assert_eq!(open(&Named(Some(folder.clone()))).expect("folder"), folder);
        assert!(folder.is_dir());
    }

    #[test]
    fn keeps_an_existing_folder_and_its_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("MigrateX");
        fs::create_dir(&folder).expect("mkdir");
        fs::write(folder.join("devices.json"), b"{}").expect("write");
        assert_eq!(open(&Named(Some(folder.clone()))).expect("folder"), folder);
        assert_eq!(fs::read(folder.join("devices.json")).expect("read"), b"{}");
    }

    #[test]
    fn a_file_where_the_folder_goes_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("MigrateX");
        fs::write(&folder, b"not a folder").expect("write");
        let error = open(&Named(Some(folder.clone()))).expect_err("refused");
        assert_eq!(
            error,
            StateFolderError::Create {
                path: folder.clone(),
                message: error_message(&error),
            }
        );
        // The file is left as it was.
        assert_eq!(fs::read(&folder).expect("read"), b"not a folder");
    }

    #[test]
    fn an_unsupported_platform_is_reported_as_such() {
        let error = open(&Named(None)).expect_err("refused");
        assert_eq!(
            error,
            StateFolderError::Locate(PlatformError::Unsupported(
                PlatformCapability::LocateDataFolder
            ))
        );
        assert_eq!(
            error.to_string(),
            "the folder could not be located: LocateDataFolder is not supported \
             on this platform"
        );
    }

    /// The message comes from the OS, so the test compares everything else.
    fn error_message(error: &StateFolderError) -> String {
        match error {
            StateFolderError::Create { message, .. } => message.clone(),
            StateFolderError::Locate(_) => panic!("not a create error"),
        }
    }

    #[test]
    fn reports_go_to_their_own_folder_in_the_documents() {
        let documents = tempfile::tempdir().expect("tempdir");
        let adapter = Named(Some(documents.path().to_path_buf()));
        let folder = reports(&adapter).expect("created");
        assert_eq!(folder, documents.path().join("MigrateX").join("reports"));
        assert!(folder.is_dir());
        // A second report finds the folder there.
        assert_eq!(reports(&adapter).expect("reused"), folder);
    }

    #[test]
    fn a_file_in_the_way_of_the_reports_folder_is_kept() {
        let documents = tempfile::tempdir().expect("tempdir");
        let taken = documents.path().join("MigrateX");
        fs::write(&taken, "the user's").expect("file");
        let adapter = Named(Some(documents.path().to_path_buf()));
        assert!(matches!(
            reports(&adapter),
            Err(StateFolderError::Create { .. })
        ));
        assert_eq!(fs::read_to_string(&taken).expect("kept"), "the user's");
        assert!(matches!(
            reports(&Named(None)),
            Err(StateFolderError::Locate(PlatformError::Unsupported(
                PlatformCapability::LocateDocumentsFolder
            )))
        ));
    }
}
