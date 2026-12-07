//! Installed applications from the Windows uninstall registry keys.
//!
//! Sources: `HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Uninstall`
//! ("Uninstall Registry Key", Microsoft Learn) in both the 64-bit and 32-bit views
//! ("Accessing an Alternate Registry View"), and the same path under
//! `HKEY_CURRENT_USER`, which is shared between views ("Registry Keys Affected by
//! WOW64").

use crate::domain::entities::inventory::{ApplicationInfo, Freshness};
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint};
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use super::registry::{Hive, Key, RegistryError, View};
use super::{FingerprintBytes, entry_problem, platform_error};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// The uninstall roots the scan and its fingerprint read: machine-wide 64-bit and 32-bit
/// views, and the current user. The label starts each application's key.
const SOURCES: [(Hive, View, &str); 3] = [
    (Hive::LocalMachine, View::Bits64, "HKLM64"),
    (Hive::LocalMachine, View::Bits32, "HKLM32"),
    (Hive::CurrentUser, View::Bits64, "HKCU"),
];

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

/// The application an entry describes, identified by `key`: the root label and the
/// uninstall subkey name, which together are unique. `None` without a display name:
/// such entries are not applications a user can identify.
pub fn to_application(key: String, entry: UninstallEntry) -> Option<ApplicationInfo> {
    Some(ApplicationInfo {
        key,
        name: clean(entry.display_name)?,
        version: clean(entry.display_version),
        publisher: clean(entry.publisher),
        install_location: clean(entry.install_location),
        size_bytes: entry.estimated_size_kb.map(|kb| u64::from(kb) * 1024),
        freshness: Freshness::Current,
    })
}

/// Drops only entries identical in every field but the key, which is how one key
/// appears when both views lead to it; the first key is kept. Entries that differ in
/// any other field are all kept.
pub fn without_exact_duplicates(applications: Vec<ApplicationInfo>) -> Vec<ApplicationInfo> {
    let unkeyed = |a: &ApplicationInfo| ApplicationInfo {
        key: String::new(),
        ..a.clone()
    };
    let mut unique: Vec<ApplicationInfo> = Vec::with_capacity(applications.len());
    for application in applications {
        if !unique
            .iter()
            .any(|kept| unkeyed(kept) == unkeyed(&application))
        {
            unique.push(application);
        }
    }
    unique
}

/// Reads every uninstall entry. Failing to open or list an uninstall key fails the
/// whole scan. An entry that cannot be read is reported as unreadable, so the list is
/// never shown as complete when it is not.
pub fn installed_applications() -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
    let error = |e| platform_error(PlatformCapability::DiscoverApplications, e);
    let mut applications = Vec::new();
    let mut unreadable = Vec::new();
    for (hive, view, label) in SOURCES {
        let Some(root) = Key::open(hive, UNINSTALL, view).map_err(error)? else {
            continue;
        };
        for name in root.subkey_names().map_err(error)? {
            // A subkey name that is not valid UTF-16 cannot be a unique text key.
            let Ok(subkey) = String::from_utf16(&name) else {
                unreadable.push(entry_problem(
                    "an uninstall entry",
                    RegistryError::InvalidName,
                ));
                continue;
            };
            let entry = match root.open_subkey(&name) {
                Ok(Some(key)) => read_entry(&key),
                // A key removed since it was listed is no longer installed.
                Ok(None) => continue,
                Err(e) => Err(e),
            };
            match entry {
                Ok(entry) => {
                    applications.extend(to_application(format!("{label}\\{subkey}"), entry));
                }
                Err(e) => unreadable.push(entry_problem("an uninstall entry", e)),
            }
        }
    }
    Ok(Findings {
        found: without_exact_duplicates(applications),
        unreadable,
    })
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

/// What the application scan depends on: for each uninstall root, whether it exists and
/// its entry names, and for each entry its value count and the time it or any of its
/// values was last modified (`RegQueryInfoKeyW`). An entry added or removed changes the
/// name list; a value deleted changes the count. Left uncaught: a value deleted and
/// another added in the same interval without the time changing, which the docs
/// neither promise nor rule out. Any read failure fails the fingerprint, and the area
/// is then rescanned.
pub fn fingerprint() -> Result<Fingerprint, PlatformError> {
    let error = |e| platform_error(PlatformCapability::DiscoverApplications, e);
    let mut bytes = FingerprintBytes::default();
    for (hive, view, _) in SOURCES {
        let Some(root) = Key::open(hive, UNINSTALL, view).map_err(error)? else {
            bytes.missing();
            continue;
        };
        let names = root.subkey_names().map_err(error)?;
        bytes.present(names.len());
        for name in names {
            bytes.name(&name);
            match root.open_subkey(&name).map_err(error)? {
                Some(key) => {
                    let stamp = key.stamp().map_err(error)?;
                    bytes.present(stamp.values as usize);
                    bytes.time(stamp.written);
                }
                None => bytes.missing(),
            }
        }
    }
    Ok(bytes.finish())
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
        let app = to_application(
            "HKLM64\\fixture".to_owned(),
            UninstallEntry {
                display_name: Some("  Fixture Editor ".to_owned()),
                display_version: Some("2.4.1".to_owned()),
                publisher: Some("Fixture Corp".to_owned()),
                install_location: Some(r"C:\Program Files\Fixture".to_owned()),
                estimated_size_kb: Some(2048),
            },
        )
        .expect("named entry");
        assert_eq!(
            app,
            ApplicationInfo {
                key: "HKLM64\\fixture".to_owned(),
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
        assert_eq!(
            to_application("k".to_owned(), UninstallEntry::default()),
            None
        );
        assert_eq!(to_application("k".to_owned(), entry("   ")), None);
    }

    #[test]
    fn blank_fields_become_none_and_size_cannot_overflow() {
        let app = to_application(
            "HKLM64\\fixture".to_owned(),
            UninstallEntry {
                display_version: Some(" ".to_owned()),
                estimated_size_kb: Some(u32::MAX),
                ..entry("Fixture")
            },
        )
        .expect("named entry");
        assert_eq!(app.version, None);
        assert_eq!(app.size_bytes, Some(u64::from(u32::MAX) * 1024));
    }

    #[test]
    fn only_exact_duplicates_are_dropped() {
        let a = to_application("k".to_owned(), entry("Fixture")).expect("named");
        let mut other_version = a.clone();
        other_version.version = Some("2".to_owned());
        // The same key read through both views: identical but for the key.
        let mut other_view = a.clone();
        other_view.key = "HKLM32\\fixture".to_owned();
        let list = without_exact_duplicates(vec![
            a.clone(),
            other_version.clone(),
            a.clone(),
            other_view,
        ]);
        assert_eq!(list, [a, other_version]);
    }

    /// Reads the real registry, so it never runs by default. Run by hand:
    /// `cargo test host_registry -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the host registry"]
    fn host_registry_lists_applications() {
        let findings = installed_applications().expect("read uninstall keys");
        let apps = findings.found;
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|app| !app.name.trim().is_empty()));
        assert_eq!(without_exact_duplicates(apps.clone()).len(), apps.len());
        // Keys are unique; names are not.
        let keys: std::collections::HashSet<_> = apps.iter().map(|a| &a.key).collect();
        let names: std::collections::HashSet<_> = apps.iter().map(|a| &a.name).collect();
        assert_eq!(keys.len(), apps.len());
        eprintln!(
            "{} distinct keys, {} distinct names",
            keys.len(),
            names.len()
        );
        eprintln!(
            "{} applications, {} unreadable, {} with a version, {} with a size",
            apps.len(),
            findings.unreadable.len(),
            apps.iter().filter(|app| app.version.is_some()).count(),
            apps.iter().filter(|app| app.size_bytes.is_some()).count()
        );
    }
}
