//! Windows adapter. The only place for Windows APIs.

mod applications;
mod diagnostics;
mod environment;
mod job;
mod registry;
mod sandbox;
mod system;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent};
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint, ScanArea};
use crate::platform::abstraction::{
    LocalTime, PlatformAdapter, PlatformCapability, PlatformError, UserProfile,
};

use registry::RegistryError;

/// The platform adapter for the local Windows device (`ARCHITECTURE.md` §4). Every
/// [`PlatformAdapter`] operation only reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsAdapter;

impl PlatformAdapter for WindowsAdapter {
    fn computer_name(&self) -> Option<String> {
        system::computer_name()
    }

    fn choose_folder(&self, title: &str) -> Result<Option<PathBuf>, PlatformError> {
        system::choose_folder(title).map_err(|message| PlatformError::Failed {
            capability: PlatformCapability::ChooseFolder,
            message,
        })
    }

    /// All three are supported. Diagnostics that cannot detect a field leave it `None`
    /// (`DeviceCapabilities`), which is not the same as unsupported.
    fn supports(&self, capability: PlatformCapability) -> bool {
        match capability {
            PlatformCapability::DiscoverApplications
            | PlatformCapability::InspectEnvironment
            | PlatformCapability::CollectDiagnostics
            | PlatformCapability::MeasureFreeSpace
            | PlatformCapability::ChooseFolder
            | PlatformCapability::LocateDataFolder
            | PlatformCapability::LocateDocumentsFolder
            | PlatformCapability::LocalTime
            | PlatformCapability::LocateProfileFolder => true,
        }
    }

    fn user_profile(&self) -> Result<UserProfile, PlatformError> {
        user_profile_from(|name| std::env::var_os(name))
    }

    fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
        applications::installed_applications()
    }

    fn inspect_environment(&self) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
        environment::user_environment()
    }

    fn collect_system_diagnostics(&self) -> Result<Findings<DeviceCapabilities>, PlatformError> {
        diagnostics::system_diagnostics()
    }

    /// Applications and the environment from registry write times and names.
    /// Diagnostics have none: free space changes all the time, and they are cheap to
    /// read.
    fn area_fingerprint(&self, area: ScanArea) -> Result<Option<Fingerprint>, PlatformError> {
        match area {
            ScanArea::Applications => applications::fingerprint().map(Some),
            ScanArea::Environment => environment::fingerprint().map(Some),
            ScanArea::SystemCapabilities | ScanArea::Configuration => Ok(None),
        }
    }

    fn free_space(&self, dir: &Path) -> Result<u64, PlatformError> {
        let failed = |message: &str| PlatformError::Failed {
            capability: PlatformCapability::MeasureFreeSpace,
            message: message.to_owned(),
        };
        let wide = system::dir_path(dir)
            .ok_or_else(|| failed("the folder path contains a NUL character"))?;
        system::space_at(&wide)
            .map(|(_, free)| free)
            .ok_or_else(|| failed("Windows could not report the folder's free space"))
    }

    /// `%LOCALAPPDATA%\MigrateX`. Local, not roaming: the paired-device list and job
    /// state belong to this computer, and a roaming profile would copy them to others.
    fn data_folder(&self) -> Result<PathBuf, PlatformError> {
        data_folder_in(std::env::var_os("LOCALAPPDATA"))
    }

    fn local_time(&self, at: SystemTime) -> Result<LocalTime, PlatformError> {
        system::local_time(at, None).ok_or_else(|| PlatformError::Failed {
            capability: PlatformCapability::LocalTime,
            message: "Windows could not convert the time".to_owned(),
        })
    }

    fn documents_folder(&self) -> Result<PathBuf, PlatformError> {
        system::documents_folder().ok_or_else(|| PlatformError::Failed {
            capability: PlatformCapability::LocateDocumentsFolder,
            message: "Windows did not name a documents folder".to_owned(),
        })
    }
}

/// `%USERPROFILE%`, and the variables that move Git's files, from `env`.
fn user_profile_from(env: impl Fn(&str) -> Option<OsString>) -> Result<UserProfile, PlatformError> {
    let folder = env("USERPROFILE")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .ok_or_else(|| PlatformError::Failed {
            capability: PlatformCapability::LocateProfileFolder,
            message: "USERPROFILE does not name a folder".to_owned(),
        })?;
    let variables = [
        "HOME",
        "HOMEDRIVE",
        "HOMEPATH",
        "XDG_CONFIG_HOME",
        "GIT_CONFIG_GLOBAL",
    ]
    .into_iter()
    .filter_map(|name| Some((name.to_owned(), env(name)?.to_string_lossy().into_owned())))
    .collect();
    Ok(UserProfile { folder, variables })
}

/// The data folder under `base`, the value of `LOCALAPPDATA`. Split out so a test can
/// supply the value instead of reading the host's.
fn data_folder_in(base: Option<OsString>) -> Result<PathBuf, PlatformError> {
    let base = base
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PlatformError::Failed {
            capability: PlatformCapability::LocateDataFolder,
            message: "LOCALAPPDATA is not set".to_owned(),
        })?;
    Ok(PathBuf::from(base).join("MigrateX"))
}

/// Registry state encoded for a fingerprint. Each part starts with a tag and is either
/// fixed-size or length-prefixed, so two different states never encode to the same
/// bytes.
#[derive(Default)]
struct FingerprintBytes(Vec<u8>);

impl FingerprintBytes {
    /// A key that does not exist.
    fn missing(&mut self) {
        self.0.push(0);
    }

    /// A key that exists, with `entries` subkeys or values listed after it.
    fn present(&mut self, entries: usize) {
        self.0.push(1);
        self.0.extend((entries as u64).to_le_bytes());
    }

    /// A subkey or value name.
    fn name(&mut self, units: &[u16]) {
        self.0.push(2);
        self.0.extend((units.len() as u64).to_le_bytes());
        self.0
            .extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    }

    /// A key's last write time, from [`registry::Key::stamp`].
    fn time(&mut self, (low, high): (u32, u32)) {
        self.0.push(3);
        self.0.extend(low.to_le_bytes());
        self.0.extend(high.to_le_bytes());
    }

    fn finish(self) -> Fingerprint {
        Fingerprint::new(self.0)
    }
}

/// `ERROR_ACCESS_DENIED` (winerror.h).
const ACCESS_DENIED: u32 = 5;

/// An operation-level failure. The message carries only the error code: no key names
/// or values (`SECURITY.md` §15).
fn platform_error(capability: PlatformCapability, error: RegistryError) -> PlatformError {
    if error == RegistryError::Win32(ACCESS_DENIED) {
        return PlatformError::ElevationRequired(capability);
    }
    PlatformError::Failed {
        capability,
        message: describe(error),
    }
}

/// An entry-level problem: `what` could not be read, and why, without names or values.
fn entry_problem(what: &str, error: RegistryError) -> String {
    format!("{what} could not be read: {}", describe(error))
}

fn describe(error: RegistryError) -> String {
    match error {
        RegistryError::Win32(ACCESS_DENIED) => "access denied".to_owned(),
        RegistryError::Win32(code) => format!("registry read failed with Windows error {code}"),
        RegistryError::TooLarge => "a registry name or value is too large".to_owned(),
        RegistryError::InvalidName => "a registry name cannot be read as written".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only this computer's time zone.
    #[test]
    fn the_profile_is_userprofile_with_only_the_variables_git_asks_about() {
        let env = |name: &str| match name {
            "USERPROFILE" => Some(OsString::from("C:\\Users\\ada")),
            "HOME" => Some(OsString::from("D:\\ada")),
            "PATH" => Some(OsString::from("x")),
            _ => None,
        };
        let profile = user_profile_from(env).expect("profile");
        assert_eq!(profile.folder, PathBuf::from("C:\\Users\\ada"));
        assert_eq!(
            profile.variables,
            [("HOME".to_owned(), "D:\\ada".to_owned())]
        );
        for value in [None, Some(""), Some("relative")] {
            assert!(user_profile_from(|_| value.map(OsString::from)).is_err());
        }
    }

    #[test]
    fn the_adapter_gives_local_time() {
        let adapter: &dyn PlatformAdapter = &WindowsAdapter;
        assert!(adapter.supports(PlatformCapability::LocalTime));
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_767_211_200);
        let local = adapter.local_time(at).expect("converted");
        // Every zone is within a day of UTC.
        assert!(matches!(
            (local.year, local.month, local.day),
            (2025, 12, 31) | (2026, 1, 1)
        ));
    }

    /// Reads the host's known folders, so it runs only when asked for.
    #[test]
    #[ignore = "reads the host's documents folder"]
    fn host_names_a_documents_folder() {
        let folder = WindowsAdapter.documents_folder().expect("documents");
        assert!(folder.is_absolute() && folder.is_dir(), "not a folder");
    }

    fn encode(build: impl FnOnce(&mut FingerprintBytes)) -> Fingerprint {
        let mut bytes = FingerprintBytes::default();
        build(&mut bytes);
        bytes.finish()
    }

    #[test]
    fn diagnostics_have_no_fingerprint() {
        // Free space changes all the time, so diagnostics are always rescanned.
        assert_eq!(
            WindowsAdapter.area_fingerprint(ScanArea::SystemCapabilities),
            Ok(None)
        );
    }

    #[test]
    fn fingerprint_encoding_is_unambiguous() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        // Names split differently.
        let ab_c = encode(|b| {
            b.name(&units("ab"));
            b.name(&units("c"));
        });
        let a_bc = encode(|b| {
            b.name(&units("a"));
            b.name(&units("bc"));
        });
        assert_ne!(ab_c, a_bc);
        // Without the length, a name holding U+0002 then U+0000 would read as a name
        // ending early, then an empty name, then a missing key.
        assert_ne!(
            encode(|b| b.name(&[0x61, 0x02])),
            encode(|b| {
                b.name(&[0x61]);
                b.name(&[]);
                b.missing();
            })
        );
        // A missing key differs from an empty one.
        assert_ne!(encode(|b| b.missing()), encode(|b| b.present(0)));
        // The time's low and high parts are both kept.
        assert_ne!(encode(|b| b.time((1, 0))), encode(|b| b.time((0, 1))));
        assert_ne!(encode(|b| b.time((1, 2))), encode(|b| b.time((1, 3))));
        assert_ne!(encode(|b| b.time((2, 1))), encode(|b| b.time((3, 1))));
        // The same state encodes the same way.
        assert_eq!(
            encode(|b| {
                b.present(1);
                b.name(&units("Editor"));
                b.time((7, 8));
            }),
            encode(|b| {
                b.present(1);
                b.name(&units("Editor"));
                b.time((7, 8));
            })
        );
    }

    #[test]
    fn adapter_supports_every_operation_and_crosses_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<WindowsAdapter>();
        let adapter: Box<dyn PlatformAdapter> = Box::new(WindowsAdapter);
        for capability in [
            PlatformCapability::DiscoverApplications,
            PlatformCapability::InspectEnvironment,
            PlatformCapability::CollectDiagnostics,
            PlatformCapability::MeasureFreeSpace,
            PlatformCapability::LocateDataFolder,
        ] {
            assert!(adapter.supports(capability), "{capability:?}");
        }
    }

    #[test]
    fn data_folder_sits_under_local_app_data() {
        let base = OsString::from(r"C:\Users\someone\AppData\Local");
        assert_eq!(
            data_folder_in(Some(base)).expect("a folder"),
            PathBuf::from(r"C:\Users\someone\AppData\Local\MigrateX")
        );
    }

    #[test]
    fn data_folder_refuses_an_unset_or_empty_variable() {
        // `var_os` yields `Some("")` for an empty variable; neither names a folder.
        for base in [None, Some(OsString::new())] {
            assert_eq!(
                data_folder_in(base).map_err(|e| e.to_string()),
                Err("LocateDataFolder failed: LOCALAPPDATA is not set".to_owned())
            );
        }
    }

    #[test]
    fn free_space_refuses_a_path_with_a_nul() {
        let result = WindowsAdapter.free_space(Path::new("C:\\Windows\u{0}\\Temp"));
        assert_eq!(
            result.map_err(|e| e.to_string()),
            Err("MeasureFreeSpace failed: the folder path contains a NUL character".to_owned())
        );
    }

    #[test]
    fn folder_paths_end_in_one_backslash() {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        assert_eq!(
            system::dir_path(Path::new(r"\\nas\share")),
            Some(wide(r"\\nas\share\"))
        );
        assert_eq!(system::dir_path(Path::new(r"C:\")), Some(wide(r"C:\")));
        // A buffer without its final NUL is never passed to Windows.
        assert_eq!(system::space_at(&wide(r"C:\")[..3]), None);
    }

    /// The temp folder's free space reads the same in plain and canonical (`\\?\`) form,
    /// the form a transfer measures. Reads only.
    #[test]
    #[ignore = "reads the host's free space"]
    fn host_free_space_accepts_canonical_paths() {
        let dir = std::env::temp_dir();
        let plain = WindowsAdapter.free_space(&dir).expect("plain");
        let canonical = dir.canonicalize().expect("canonical");
        let verbatim = WindowsAdapter.free_space(&canonical).expect("canonical");
        assert!(
            plain.abs_diff(verbatim) < 64 * 1024 * 1024,
            "{plain} vs {verbatim}"
        );
        eprintln!(
            "{} and {} both measured",
            dir.display(),
            canonical.display()
        );
    }

    #[test]
    fn errors_map_without_registry_contents() {
        let c = PlatformCapability::InspectEnvironment;
        assert_eq!(
            platform_error(c, RegistryError::Win32(5)),
            PlatformError::ElevationRequired(c)
        );
        assert_eq!(
            platform_error(c, RegistryError::Win32(1015)).to_string(),
            "InspectEnvironment failed: registry read failed with Windows error 1015"
        );
        assert_eq!(
            entry_problem("an uninstall entry", RegistryError::Win32(5)),
            "an uninstall entry could not be read: access denied"
        );
        assert_eq!(
            entry_problem("a user variable", RegistryError::TooLarge),
            "a user variable could not be read: a registry name or value is too large"
        );
    }

    /// Reads the real registry, so it never runs by default. Run by hand:
    /// `cargo test host_fingerprints -- --ignored --nocapture`. It can only show that
    /// an unchanged registry gives the same fingerprint: tests never change the
    /// registry.
    /// Every finding on the host becomes a candidate with its own id.
    #[test]
    #[ignore = "reads the host registry"]
    fn host_candidates_have_unique_ids() {
        use crate::domain::entities::device::DeviceId;
        use crate::domain::entities::migration_candidate::candidates;
        use crate::domain::entities::scan_snapshot::ScanSnapshot;
        let results = crate::application::use_cases::scan_device::scan(&WindowsAdapter);
        let snapshot = ScanSnapshot::first(DeviceId::new("host").expect("id"), results);
        let found = candidates(&snapshot);
        let ids: std::collections::HashSet<_> = found.items.iter().map(|c| &c.id).collect();
        assert_eq!(ids.len(), found.items.len());
        let settings = snapshot.configuration();
        assert_eq!(
            found.items.len(),
            snapshot.applications().len()
                + snapshot.environment().len()
                + usize::from(settings.is_some_and(|(found, _)| found.has_settings()))
        );
        eprintln!(
            "{} candidates ({} applications, {} components, {} sensitive), gaps {:?}",
            found.items.len(),
            snapshot.applications().len(),
            snapshot.environment().len(),
            found.items.iter().filter(|c| c.sensitive).count(),
            found.gaps
        );
    }

    /// The registry offers one item per host finding, and never file copying for an
    /// application.
    #[test]
    #[ignore = "reads the host registry"]
    fn host_offered_items_match_candidates() {
        use crate::domain::entities::device::DeviceId;
        use crate::domain::entities::migration_candidate::candidates;
        use crate::domain::entities::migration_item::MigrationMethod;
        use crate::domain::entities::scan_snapshot::ScanSnapshot;
        use crate::migration::strategies::offered_items;
        let results = crate::application::use_cases::scan_device::scan(&WindowsAdapter);
        let snapshot = ScanSnapshot::first(DeviceId::new("host").expect("id"), results);
        let offered = offered_items(&snapshot).expect("valid items");
        let ids: Vec<_> = offered.iter().map(|item| item.id().clone()).collect();
        let candidate_ids: Vec<_> = candidates(&snapshot)
            .items
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, candidate_ids);
        let apps_offered_copy = offered
            .iter()
            .filter(|item| item.id().as_str().starts_with("app:"))
            .filter(|item| item.methods().contains(&MigrationMethod::FileBased))
            .count();
        assert_eq!(apps_offered_copy, 0);
        // Every sensitive finding is offered without a recommendation.
        let sensitive: Vec<_> = candidates(&snapshot)
            .items
            .into_iter()
            .filter(|c| c.sensitive)
            .map(|c| c.id)
            .collect();
        let recommended_secrets = offered
            .iter()
            .filter(|item| sensitive.contains(item.id()) && item.recommended().is_some())
            .count();
        assert_eq!(recommended_secrets, 0);
        eprintln!(
            "{} offered items, {} applications offered file copying, {} sensitive, {} of them recommended",
            offered.len(),
            apps_offered_copy,
            sensitive.len(),
            recommended_secrets
        );
    }

    /// The local workspace reads this computer. Run by hand:
    /// `cargo test -- --ignored host_local_workspace --nocapture`. Prints counts only.
    #[test]
    #[ignore = "reads this computer"]
    fn host_local_workspace_reads_this_computer() {
        use crate::application::services::device_store::DeviceStore;
        use crate::application::services::local_workspace::LocalWorkspace;
        use crate::application::services::workspace::{RunStatus, Workspace};

        let dir = tempfile::tempdir().expect("tempdir");
        let mut ws = LocalWorkspace::new(
            DeviceStore::new(dir.path()),
            std::sync::Arc::new(WindowsAdapter),
        );
        ws.start_diagnostics("local");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while ws.state().diagnostics.status == RunStatus::Running || ws.state().details.is_empty() {
            assert!(std::time::Instant::now() < deadline, "the read never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
            assert!(ws.advance(1).is_empty(), "nothing failed");
        }
        let details = &ws.state().details[0];
        println!(
            "checks: {}, warnings: {}, volumes: {}",
            ws.state().diagnostics.checks.len(),
            ws.state().diagnostics.summary().warnings,
            details.volumes.len()
        );
        assert!(!details.volumes.is_empty());
        assert!(ws.state().devices[0].free_gb.is_some());

        ws.start_scan("local");
        while ws.state().scan.status == RunStatus::Running {
            assert!(std::time::Instant::now() < deadline, "the scan never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
            assert!(ws.advance(1).is_empty(), "nothing failed");
        }
        let counts: Vec<_> = ws.state().scan.categories.iter().map(|c| c.count).collect();
        // The date's shape only: the clock is the computer's own.
        println!(
            "scan counts: {counts:?}, taken: {} characters",
            ws.state().scan.taken.len()
        );
        assert!(matches!(counts[..], [Some(_), Some(_), Some(_), None]));
        assert_eq!(ws.state().scan.taken.len(), "0000-00-00 00:00".len());

        // One item per finding, and no id twice: a choice goes by id.
        let items = &ws.state().items;
        let found: u32 = counts.iter().flatten().sum();
        println!("items: {}", items.len());
        assert_eq!(items.len(), found as usize);
        let ids: std::collections::HashSet<_> = items.iter().map(|i| &i.id).collect();
        assert_eq!(ids.len(), items.len());
    }

    /// Every host variable can be packaged in memory except a sensitive one. Nothing
    /// is written to disk and no value is printed.
    #[test]
    #[ignore = "reads the host registry"]
    fn host_variables_package_in_memory() {
        use crate::domain::entities::device::{
            ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
        };
        use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};
        use crate::domain::entities::migration_plan::MigrationPlan;
        use crate::domain::entities::scan_snapshot::ScanSnapshot;
        use crate::migration::packages::build_package;
        use crate::migration::strategies::offered_items;
        let device = |id: &str, role| Device {
            id: DeviceId::new(id).expect("id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        };
        let results = crate::application::use_cases::scan_device::scan(&WindowsAdapter);
        let snapshot = ScanSnapshot::first(DeviceId::new("host").expect("id"), results);
        let export = MethodChoice::Migrate(MigrationMethod::ConfigurationExportImport);
        let mut variables: Vec<_> = offered_items(&snapshot)
            .expect("valid")
            .into_iter()
            .filter(|item| item.id().as_str().starts_with("var:"))
            .collect();
        for item in &mut variables {
            item.choose(export).expect("offered");
        }
        let plan = |items| MigrationPlan {
            source: device("host", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items,
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            // Authorized, so sensitive variables are packaged and marked encrypted.
            include_secrets: true,
            backup: Default::default(),
        };
        let contents = build_package(&plan(variables.clone()), &snapshot).expect("built");
        assert_eq!(contents.files.len(), variables.len());
        let sensitive: Vec<_> = snapshot
            .environment()
            .iter()
            .filter(|c| c.sensitive)
            .map(|c| c.item_id())
            .collect();
        let marked = contents
            .manifest
            .entries
            .iter()
            .filter(|entry| entry.encrypted)
            .count();
        assert_eq!(marked, sensitive.len());
        eprintln!(
            "{} variables packaged in memory, {marked} marked for encryption",
            contents.files.len()
        );
    }

    #[test]
    #[ignore = "reads the host registry"]
    fn host_fingerprints_are_stable() {
        use std::time::Instant;
        let adapter = WindowsAdapter;
        for area in [ScanArea::Applications, ScanArea::Environment] {
            let start = Instant::now();
            let first = adapter.area_fingerprint(area).expect("read").expect("some");
            let fingerprint_time = start.elapsed();
            let second = adapter.area_fingerprint(area).expect("read").expect("some");
            assert_eq!(first, second);
            let start = Instant::now();
            match area {
                ScanArea::Applications => drop(adapter.discover_applications()),
                _ => drop(adapter.inspect_environment()),
            }
            eprintln!(
                "{area:?}: {first:?}, fingerprint {fingerprint_time:?}, scan {:?}",
                start.elapsed()
            );
        }
        assert_eq!(
            adapter.area_fingerprint(ScanArea::SystemCapabilities),
            Ok(None)
        );
    }
}
