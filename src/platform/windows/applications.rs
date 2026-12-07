//! Installed applications from the Windows uninstall registry keys.
//!
//! Sources: `HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Uninstall`
//! ("Uninstall Registry Key", Microsoft Learn) in both the 64-bit and 32-bit views
//! ("Accessing an Alternate Registry View"), and the same path under
//! `HKEY_CURRENT_USER`, which is shared between views ("Registry Keys Affected by
//! WOW64").

use crate::domain::entities::inventory::{ApplicationInfo, Freshness};
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use super::registry::{Hive, Key, RegistryError, View};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Values read from one uninstall subkey.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    pub display_name: Option<String>,
    pub display_version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    /// `EstimatedSize`: kilobytes ("ARPSIZE Property", Microsoft Learn).
    pub estimated_size_kb: Option<u32>,
}

/// The application an entry describes. `None` without a display name: such entries are
/// not applications a user can identify.
pub fn to_application(entry: UninstallEntry) -> Option<ApplicationInfo> {
    Some(ApplicationInfo {
        name: clean(entry.display_name)?,
        version: clean(entry.display_version),
        publisher: clean(entry.publisher),
        install_location: clean(entry.install_location),
        size_bytes: entry.estimated_size_kb.map(|kb| u64::from(kb) * 1024),
        freshness: Freshness::Current,
    })
}

/// Drops only entries identical in every field, which is how one key appears when both
/// views lead to it. Entries that differ in any field are all kept.
pub fn without_exact_duplicates(applications: Vec<ApplicationInfo>) -> Vec<ApplicationInfo> {
    let mut unique: Vec<ApplicationInfo> = Vec::with_capacity(applications.len());
    for application in applications {
        if !unique.contains(&application) {
            unique.push(application);
        }
    }
    unique
}

/// Reads every uninstall entry. Any read failure fails the whole scan, so a partial
/// list is never reported as complete.
pub fn installed_applications() -> Result<Vec<ApplicationInfo>, PlatformError> {
    let sources = [
        (Hive::LocalMachine, View::Bits64),
        (Hive::LocalMachine, View::Bits32),
        (Hive::CurrentUser, View::Bits64),
    ];
    let mut applications = Vec::new();
    for (hive, view) in sources {
        let Some(root) = Key::open(hive, UNINSTALL, view).map_err(platform_error)? else {
            continue;
        };
        for name in root.subkey_names().map_err(platform_error)? {
            // A key removed since it was listed is no longer installed.
            let Some(key) = root.open_subkey(&name).map_err(platform_error)? else {
                continue;
            };
            let entry = read_entry(&key).map_err(platform_error)?;
            applications.extend(to_application(entry));
        }
    }
    Ok(without_exact_duplicates(applications))
}

fn read_entry(key: &Key) -> Result<UninstallEntry, RegistryError> {
    Ok(UninstallEntry {
        display_name: key.string("DisplayName")?,
        display_version: key.string("DisplayVersion")?,
        publisher: key.string("Publisher")?,
        install_location: key.string("InstallLocation")?,
        estimated_size_kb: key.dword("EstimatedSize")?,
    })
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The message carries only the error code: no key names or values (`SECURITY.md` §15).
fn platform_error(error: RegistryError) -> PlatformError {
    /// `ERROR_ACCESS_DENIED` (winerror.h).
    const ACCESS_DENIED: u32 = 5;
    let capability = PlatformCapability::DiscoverApplications;
    let message = match error {
        RegistryError::Win32(ACCESS_DENIED) => {
            return PlatformError::ElevationRequired(capability);
        }
        RegistryError::Win32(code) => format!("registry read failed with Windows error {code}"),
        RegistryError::TooLarge => "a registry name or value is too large".to_owned(),
        RegistryError::InvalidName => "a registry name contains a NUL character".to_owned(),
    };
    PlatformError::Failed {
        capability,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> UninstallEntry {
        UninstallEntry {
            display_name: Some(name.to_owned()),
            ..UninstallEntry::default()
        }
    }

    #[test]
    fn entry_maps_to_application() {
        let app = to_application(UninstallEntry {
            display_name: Some("  Fixture Editor ".to_owned()),
            display_version: Some("2.4.1".to_owned()),
            publisher: Some("Fixture Corp".to_owned()),
            install_location: Some(r"C:\Program Files\Fixture".to_owned()),
            estimated_size_kb: Some(2048),
        })
        .expect("named entry");
        assert_eq!(
            app,
            ApplicationInfo {
                name: "Fixture Editor".to_owned(),
                version: Some("2.4.1".to_owned()),
                publisher: Some("Fixture Corp".to_owned()),
                install_location: Some(r"C:\Program Files\Fixture".to_owned()),
                size_bytes: Some(2048 * 1024),
                freshness: Freshness::Current,
            }
        );
    }

    #[test]
    fn unnamed_entries_are_not_applications() {
        assert_eq!(to_application(UninstallEntry::default()), None);
        assert_eq!(to_application(entry("   ")), None);
    }

    #[test]
    fn blank_fields_become_none_and_size_cannot_overflow() {
        let app = to_application(UninstallEntry {
            display_version: Some(" ".to_owned()),
            estimated_size_kb: Some(u32::MAX),
            ..entry("Fixture")
        })
        .expect("named entry");
        assert_eq!(app.version, None);
        assert_eq!(app.size_bytes, Some(u64::from(u32::MAX) * 1024));
    }

    #[test]
    fn only_exact_duplicates_are_dropped() {
        let a = to_application(entry("Fixture")).expect("named");
        let mut other_version = a.clone();
        other_version.version = Some("2".to_owned());
        let list = without_exact_duplicates(vec![a.clone(), other_version.clone(), a.clone()]);
        assert_eq!(list, [a, other_version]);
    }

    #[test]
    fn errors_map_without_registry_contents() {
        assert_eq!(
            platform_error(RegistryError::Win32(5)),
            PlatformError::ElevationRequired(PlatformCapability::DiscoverApplications)
        );
        assert_eq!(
            platform_error(RegistryError::Win32(1015)).to_string(),
            "DiscoverApplications failed: registry read failed with Windows error 1015"
        );
    }

    /// Reads the real registry, so it never runs by default. Run by hand:
    /// `cargo test host_registry -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the host registry"]
    fn host_registry_lists_applications() {
        let apps = installed_applications().expect("read uninstall keys");
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|app| !app.name.trim().is_empty()));
        assert_eq!(without_exact_duplicates(apps.clone()).len(), apps.len());
        eprintln!(
            "{} applications, {} with a version, {} with a size",
            apps.len(),
            apps.iter().filter(|app| app.version.is_some()).count(),
            apps.iter().filter(|app| app.size_bytes.is_some()).count()
        );
    }
}
