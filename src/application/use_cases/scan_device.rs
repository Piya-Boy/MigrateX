//! Scan a device through its platform adapter (`SPEC.md` §6).
//!
//! Each area is scanned on its own, so one failing area does not stop the others. An
//! area the adapter does not support is recorded as unsupported, not as a failed scan
//! (`ARCHITECTURE.md` §4), so it never reads as a problem that a rescan could fix.
//!
//! A rescan reads each area's fingerprint first and scans only the areas that may have
//! changed (`SPEC.md` §6: detect device changes, rescan changed components). An area
//! whose fingerprint shows a change is marked stale before it is rescanned, so if the
//! rescan fails its findings stay stale rather than reading as unverified.

use crate::domain::entities::configuration::Configuration;
use crate::domain::entities::device::DeviceId;
use crate::domain::entities::scan_snapshot::{
    AreaScan, Findings, Fingerprint, ScanArea, ScanResults, ScanSnapshot,
};
use crate::migration::strategies::git;
use crate::platform::abstraction::{
    PlatformAdapter, PlatformCapability, PlatformError, UserProfile,
};

const AREAS: [ScanArea; 4] = [
    ScanArea::Applications,
    ScanArea::Environment,
    ScanArea::SystemCapabilities,
    ScanArea::Configuration,
];

/// Scans every area once.
pub fn scan(adapter: &dyn PlatformAdapter) -> ScanResults {
    scan_where(adapter, |_, _| true)
}

/// The first snapshot of a device, or a refresh of its previous one that rescans only
/// the areas that may have changed. A previous snapshot of another device is ignored:
/// its findings must never be kept for this one.
pub fn scan_snapshot(
    adapter: &dyn PlatformAdapter,
    device: DeviceId,
    previous: Option<&ScanSnapshot>,
) -> ScanSnapshot {
    refreshed(adapter, device, previous, false)
}

/// [`scan_snapshot`] reading every area, changed or not, for a cleared scan cache. An
/// area that cannot be read still keeps what the previous snapshot held.
pub fn reread_snapshot(
    adapter: &dyn PlatformAdapter,
    device: DeviceId,
    previous: Option<&ScanSnapshot>,
) -> ScanSnapshot {
    refreshed(adapter, device, previous, true)
}

fn refreshed(
    adapter: &dyn PlatformAdapter,
    device: DeviceId,
    previous: Option<&ScanSnapshot>,
    all: bool,
) -> ScanSnapshot {
    let Some(snapshot) = previous.filter(|s| s.device() == &device) else {
        return ScanSnapshot::first(device, scan(adapter));
    };
    let mut marked = snapshot.clone();
    let results = scan_where(adapter, |area, current| {
        if snapshot.changed(area, current) {
            marked.mark_stale(area);
        }
        all || snapshot.needs_rescan(area, current)
    });
    marked.refresh(results)
}

/// Scans the areas `select` picks, given each area's current fingerprint; the rest are
/// skipped. The fingerprint is read before the area is scanned, so a change made
/// during the scan shows up as a change next time. A fingerprint that cannot be read
/// counts as missing.
fn scan_where(
    adapter: &dyn PlatformAdapter,
    mut select: impl FnMut(ScanArea, Option<&Fingerprint>) -> bool,
) -> ScanResults {
    let mut results = ScanResults {
        applications: AreaScan::Skipped,
        environment: AreaScan::Skipped,
        capabilities: AreaScan::Skipped,
        configuration: AreaScan::Skipped,
        fingerprints: Vec::new(),
    };
    for area in AREAS {
        let capability = capability(area);
        let current = if adapter.supports(capability) {
            adapter.area_fingerprint(area).ok().flatten()
        } else {
            None
        };
        if !select(area, current.as_ref()) {
            continue;
        }
        results.fingerprints.extend(current.map(|f| (area, f)));
        match area {
            ScanArea::Applications => {
                results.applications =
                    scan_area(adapter, capability, || adapter.discover_applications());
            }
            ScanArea::Environment => {
                results.environment =
                    scan_area(adapter, capability, || adapter.inspect_environment());
            }
            ScanArea::SystemCapabilities => {
                results.capabilities =
                    scan_area(adapter, capability, || adapter.collect_system_diagnostics());
            }
            ScanArea::Configuration => {
                results.configuration = scan_area(adapter, capability, || {
                    adapter
                        .user_profile()
                        .and_then(|profile| read_configuration(&profile))
                });
            }
        }
    }
    results
}

pub(crate) const fn capability(area: ScanArea) -> PlatformCapability {
    match area {
        ScanArea::Applications => PlatformCapability::DiscoverApplications,
        ScanArea::Environment => PlatformCapability::InspectEnvironment,
        ScanArea::SystemCapabilities => PlatformCapability::CollectDiagnostics,
        ScanArea::Configuration => PlatformCapability::LocateProfileFolder,
    }
}

/// Git's user configuration, the only configuration read so far. A file that is there
/// and could not be read makes the area incomplete.
fn read_configuration(profile: &UserProfile) -> Result<Findings<Configuration>, PlatformError> {
    // Not there is not the same as nothing to read.
    if !profile.folder.is_dir() {
        return Err(PlatformError::Failed {
            capability: PlatformCapability::LocateProfileFolder,
            message: "the profile folder is not there".to_owned(),
        });
    }
    let mut found = git::collect(&profile.folder);
    let variable = |name: &str| {
        profile
            .variables
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.clone())
    };
    found.redirected = git::redirections(variable, &profile.folder)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let unreadable = found
        .unread()
        // Only counted: the path is the source's own text, shown cleaned elsewhere.
        .map(|_| "a Git settings file could not be read".to_owned())
        .collect();
    Ok(Findings { found, unreadable })
}

fn scan_area<T>(
    adapter: &dyn PlatformAdapter,
    capability: PlatformCapability,
    read: impl FnOnce() -> Result<Findings<T>, PlatformError>,
) -> AreaScan<T> {
    if !adapter.supports(capability) {
        return AreaScan::Unsupported;
    }
    match read() {
        Ok(findings) => AreaScan::Scanned(findings),
        Err(PlatformError::Unsupported(_)) => AreaScan::Unsupported,
        Err(error) => AreaScan::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::application::use_cases::tracked::{Device, Tracked, app, device};
    use crate::domain::entities::device_capabilities::DeviceCapabilities;
    use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};
    use crate::domain::entities::scan_snapshot::ScanArea;
    use crate::platform::abstraction::fixture::FixtureAdapter;

    /// Answers `supports()` with `supported` for every capability, whatever the
    /// fixture holds. Delegates to the fixture, except that diagnostics returns
    /// `diagnostics_error` when one is set.
    struct TestAdapter {
        inner: FixtureAdapter,
        supported: bool,
        diagnostics_error: Option<PlatformError>,
    }

    impl PlatformAdapter for TestAdapter {
        fn supports(&self, _: PlatformCapability) -> bool {
            self.supported
        }

        fn user_profile(&self) -> Result<UserProfile, PlatformError> {
            self.inner.user_profile()
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            self.inner.discover_applications()
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            self.inner.inspect_environment()
        }

        fn collect_system_diagnostics(
            &self,
        ) -> Result<Findings<DeviceCapabilities>, PlatformError> {
            match &self.diagnostics_error {
                Some(error) => Err(error.clone()),
                None => self.inner.collect_system_diagnostics(),
            }
        }
    }

    fn failing_diagnostics() -> TestAdapter {
        TestAdapter {
            supported: true,
            inner: FixtureAdapter {
                applications: Some(Findings::complete(vec![app("Editor")])),
                environment: Some(Findings::complete(vec![])),
                ..FixtureAdapter::default()
            },
            diagnostics_error: Some(PlatformError::ElevationRequired(
                PlatformCapability::CollectDiagnostics,
            )),
        }
    }

    #[test]
    fn unsupported_areas_are_explicit_not_failures() {
        let adapter = FixtureAdapter {
            applications: Some(Findings::complete(vec![app("Editor")])),
            ..FixtureAdapter::default()
        };
        let snapshot = scan_snapshot(&adapter, DeviceId::new("local").expect("id"), None);
        assert_eq!(snapshot.applications(), [app("Editor")]);
        assert_eq!(
            snapshot.unsupported(),
            [
                ScanArea::Environment,
                ScanArea::SystemCapabilities,
                ScanArea::Configuration
            ]
        );
        assert!(snapshot.problems().is_empty());
    }

    #[test]
    fn git_settings_are_read_from_the_profile_the_adapter_names() {
        let home = tempfile::tempdir().expect("profile");
        std::fs::write(home.path().join(".gitconfig"), "[user]\n name = Ada\n").expect("file");
        let adapter = FixtureAdapter {
            profile: Some(UserProfile {
                folder: home.path().to_owned(),
                variables: vec![("GIT_CONFIG_GLOBAL".to_owned(), "x".to_owned())],
            }),
            ..FixtureAdapter::default()
        };
        let id = DeviceId::new("local").expect("id");
        let first = scan_snapshot(&adapter, id.clone(), None);
        let (found, _) = first.configuration().expect("read");
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.redirected, ["GIT_CONFIG_GLOBAL"]);
        assert!(first.problems().is_empty());

        // A folder where a file belongs cannot be read: the area is incomplete.
        std::fs::create_dir_all(home.path().join(".config/git/ignore")).expect("folder");
        let second = scan_snapshot(&adapter, id.clone(), Some(&first));
        assert_eq!(second.areas_needing_attention(), [ScanArea::Configuration]);
        assert_eq!(second.configuration().expect("read").0.files.len(), 1);

        // A skipped scan keeps what was read, and so does a failed one, which says so.
        let results = ScanResults {
            configuration: AreaScan::Skipped,
            ..scan(&FixtureAdapter::default())
        };
        assert_eq!(
            first.refresh(results).configuration(),
            first.configuration()
        );
        let gone = FixtureAdapter::default();
        let results = ScanResults {
            configuration: AreaScan::Failed("x".to_owned()),
            ..scan(&gone)
        };
        let failed = first.refresh(results);
        assert_eq!(
            failed.configuration().expect("kept"),
            (
                first.configuration().expect("read").0,
                Freshness::Unverified
            )
        );
        let mut changed = first.clone();
        changed.mark_stale(ScanArea::Configuration);
        assert_eq!(changed.configuration().expect("read").1, Freshness::Stale);
        assert_eq!(changed.areas_needing_attention(), [ScanArea::Configuration]);
        assert!(
            failed
                .areas_needing_attention()
                .contains(&ScanArea::Configuration)
        );
    }

    #[test]
    fn a_profile_folder_that_is_not_there_is_a_failed_read() {
        let home = tempfile::tempdir().expect("profile");
        let adapter = FixtureAdapter {
            profile: Some(UserProfile {
                folder: home.path().join("gone"),
                variables: Vec::new(),
            }),
            ..FixtureAdapter::default()
        };
        assert!(matches!(scan(&adapter).configuration, AreaScan::Failed(_)));
    }

    #[test]
    fn a_failing_area_does_not_stop_the_others() {
        let adapter = failing_diagnostics();
        let results = scan(&adapter);
        assert_eq!(
            results.applications,
            AreaScan::Scanned(Findings::complete(vec![app("Editor")]))
        );
        assert_eq!(
            results.capabilities,
            AreaScan::Failed("CollectDiagnostics needs administrator approval".to_owned())
        );
    }

    #[test]
    fn unsupported_error_from_a_supported_area_is_still_unsupported() {
        // The adapter claims support, but the empty fixture answers Unsupported.
        let results = scan(&TestAdapter {
            inner: FixtureAdapter::default(),
            supported: true,
            diagnostics_error: None,
        });
        assert_eq!(results.applications, AreaScan::Unsupported);
    }

    #[test]
    fn unsupported_capability_is_not_called() {
        // The fixture holds data, but the adapter says it cannot scan.
        let results = scan(&TestAdapter {
            inner: FixtureAdapter {
                applications: Some(Findings::complete(vec![app("Editor")])),
                ..FixtureAdapter::default()
            },
            supported: false,
            diagnostics_error: None,
        });
        assert_eq!(results.applications, AreaScan::Unsupported);
    }

    #[test]
    fn rescan_refreshes_the_previous_snapshot() {
        let adapter = failing_diagnostics();
        let id = DeviceId::new("local").expect("id");
        let first = scan_snapshot(&adapter, id.clone(), None);
        let second = scan_snapshot(&adapter, id, Some(&first));
        assert_eq!(
            second.areas_needing_attention(),
            [ScanArea::SystemCapabilities]
        );
        assert_eq!(second.applications(), [app("Editor")]);
    }

    fn first(adapter: &Tracked) -> ScanSnapshot {
        scan_snapshot(adapter, DeviceId::new("local").expect("id"), None)
    }

    fn again(adapter: &Tracked, previous: &ScanSnapshot) -> ScanSnapshot {
        scan_snapshot(adapter, DeviceId::new("local").expect("id"), Some(previous))
    }

    #[test]
    fn unchanged_areas_are_not_rescanned() {
        let adapter = Tracked::new(device());
        let before = first(&adapter);
        assert_eq!(adapter.scans(), (1, 1));
        let after = again(&adapter, &before);
        assert_eq!(adapter.scans(), (1, 1));
        assert_eq!(after, before);
    }

    #[test]
    fn snapshot_of_another_device_is_not_reused() {
        let adapter = Tracked::new(device());
        let other = scan_snapshot(&adapter, DeviceId::new("other").expect("id"), None);
        let local = again(&adapter, &other);
        assert_eq!(adapter.scans(), (2, 2));
        assert_eq!(local.device(), &DeviceId::new("local").expect("id"));
    }

    #[test]
    fn changed_area_is_rescanned_and_current() {
        let adapter = Tracked::new(device());
        let before = first(&adapter);
        adapter.with(|d| {
            d.apps_fingerprint = Some(Ok(b"apps-2".to_vec()));
            d.apps = vec![app("Viewer")];
        });
        let after = again(&adapter, &before);
        assert_eq!(adapter.scans(), (2, 1));
        assert_eq!(after.applications(), [app("Viewer")]);
    }

    #[test]
    fn changed_area_whose_rescan_fails_stays_stale() {
        let adapter = Tracked::new(device());
        let before = first(&adapter);
        adapter.with(|d| {
            d.apps_fingerprint = Some(Ok(b"apps-2".to_vec()));
            d.apps_fail = true;
        });
        let after = again(&adapter, &before);
        assert_eq!(after.applications()[0].freshness, Freshness::Stale);
    }

    #[test]
    fn without_a_fingerprint_the_area_is_always_rescanned() {
        let adapter = Tracked::new(Device {
            apps_fingerprint: None,
            ..device()
        });
        let before = first(&adapter);
        again(&adapter, &before);
        assert_eq!(adapter.scans(), (2, 1));
        // No change detected: a failed rescan leaves the findings unverified.
        adapter.with(|d| d.apps_fail = true);
        let after = again(&adapter, &before);
        assert_eq!(after.applications()[0].freshness, Freshness::Unverified);
    }

    #[test]
    fn unreadable_fingerprint_means_rescan() {
        let adapter = Tracked::new(device());
        let before = first(&adapter);
        adapter.with(|d| d.env_fingerprint = Some(Err(())));
        again(&adapter, &before);
        assert_eq!(adapter.scans(), (1, 2));
    }

    #[test]
    fn partial_scan_is_rescanned_even_if_unchanged() {
        let adapter = Tracked::new(Device {
            apps_unreadable: vec!["an uninstall entry could not be read".to_owned()],
            ..device()
        });
        let before = first(&adapter);
        assert_eq!(before.fingerprint(ScanArea::Applications), None);
        again(&adapter, &before);
        assert_eq!(adapter.scans(), (2, 1));
    }

    #[test]
    fn area_needing_attention_is_rescanned_even_if_unchanged() {
        let adapter = Tracked::new(device());
        let mut before = first(&adapter);
        before.mark_stale(ScanArea::Applications);
        let after = again(&adapter, &before);
        assert_eq!(adapter.scans(), (2, 1));
        assert!(after.areas_needing_attention().is_empty());
    }

    #[test]
    fn change_during_a_scan_is_caught_next_time() {
        let adapter = Tracked::new(Device {
            apps_fingerprint_after_scan: Some(b"apps-2".to_vec()),
            ..device()
        });
        let before = first(&adapter);
        assert_eq!(
            before.fingerprint(ScanArea::Applications),
            Some(&Fingerprint::new(b"apps-1".to_vec()))
        );
        again(&adapter, &before);
        assert_eq!(adapter.scans(), (2, 1));
    }
}
