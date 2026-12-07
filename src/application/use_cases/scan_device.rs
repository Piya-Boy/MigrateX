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

use crate::domain::entities::device::DeviceId;
use crate::domain::entities::scan_snapshot::{
    AreaScan, Findings, Fingerprint, ScanArea, ScanResults, ScanSnapshot,
};
use crate::platform::abstraction::{PlatformAdapter, PlatformCapability, PlatformError};

const AREAS: [ScanArea; 3] = [
    ScanArea::Applications,
    ScanArea::Environment,
    ScanArea::SystemCapabilities,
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
    let Some(snapshot) = previous.filter(|s| s.device() == &device) else {
        return ScanSnapshot::first(device, scan(adapter));
    };
    let mut marked = snapshot.clone();
    let results = scan_where(adapter, |area, current| {
        if snapshot.changed(area, current) {
            marked.mark_stale(area);
        }
        snapshot.needs_rescan(area, current)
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
        }
    }
    results
}

const fn capability(area: ScanArea) -> PlatformCapability {
    match area {
        ScanArea::Applications => PlatformCapability::DiscoverApplications,
        ScanArea::Environment => PlatformCapability::InspectEnvironment,
        ScanArea::SystemCapabilities => PlatformCapability::CollectDiagnostics,
    }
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
    use std::sync::Mutex;

    use super::*;
    use crate::domain::entities::device_capabilities::DeviceCapabilities;
    use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};
    use crate::domain::entities::scan_snapshot::ScanArea;
    use crate::platform::abstraction::fixture::FixtureAdapter;

    fn app(name: &str) -> ApplicationInfo {
        ApplicationInfo {
            key: name.to_owned(),
            name: name.to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }
    }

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
            [ScanArea::Environment, ScanArea::SystemCapabilities]
        );
        assert!(snapshot.problems().is_empty());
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

    /// A device whose state the test changes between scans. It counts scan calls,
    /// which is the only proof that unchanged areas are not rescanned. Diagnostics are
    /// unsupported, so only applications and the environment are scanned.
    #[derive(Default)]
    struct Device {
        /// `None`: no fingerprint. `Some(Err(()))`: reading it fails.
        apps_fingerprint: Option<Result<Vec<u8>, ()>>,
        env_fingerprint: Option<Result<Vec<u8>, ()>>,
        apps: Vec<ApplicationInfo>,
        apps_unreadable: Vec<String>,
        apps_fail: bool,
        /// The applications fingerprint once they have been scanned: a change made
        /// while scanning.
        apps_fingerprint_after_scan: Option<Vec<u8>>,
        app_scans: usize,
        env_scans: usize,
    }

    struct Tracked(Mutex<Device>);

    impl Tracked {
        fn new(device: Device) -> Self {
            Self(Mutex::new(device))
        }

        fn with(&self, f: impl FnOnce(&mut Device)) {
            f(&mut self.0.lock().expect("lock"));
        }

        fn scans(&self) -> (usize, usize) {
            let device = self.0.lock().expect("lock");
            (device.app_scans, device.env_scans)
        }
    }

    impl PlatformAdapter for Tracked {
        fn supports(&self, capability: PlatformCapability) -> bool {
            capability != PlatformCapability::CollectDiagnostics
        }

        fn area_fingerprint(&self, area: ScanArea) -> Result<Option<Fingerprint>, PlatformError> {
            let device = self.0.lock().expect("lock");
            let stored = match area {
                ScanArea::Applications => &device.apps_fingerprint,
                ScanArea::Environment => &device.env_fingerprint,
                ScanArea::SystemCapabilities => &None,
            };
            match stored {
                None => Ok(None),
                Some(Ok(bytes)) => Ok(Some(Fingerprint::new(bytes.clone()))),
                Some(Err(())) => Err(PlatformError::Failed {
                    capability: capability(area),
                    message: "fingerprint".to_owned(),
                }),
            }
        }

        fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
            let mut device = self.0.lock().expect("lock");
            device.app_scans += 1;
            if let Some(after) = device.apps_fingerprint_after_scan.take() {
                device.apps_fingerprint = Some(Ok(after));
            }
            if device.apps_fail {
                return Err(PlatformError::Failed {
                    capability: PlatformCapability::DiscoverApplications,
                    message: "x".to_owned(),
                });
            }
            Ok(Findings {
                found: device.apps.clone(),
                unreadable: device.apps_unreadable.clone(),
            })
        }

        fn inspect_environment(
            &self,
        ) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
            self.0.lock().expect("lock").env_scans += 1;
            Ok(Findings::complete(Vec::new()))
        }

        fn collect_system_diagnostics(
            &self,
        ) -> Result<Findings<DeviceCapabilities>, PlatformError> {
            Err(PlatformError::Unsupported(
                PlatformCapability::CollectDiagnostics,
            ))
        }
    }

    fn device() -> Device {
        Device {
            apps_fingerprint: Some(Ok(b"apps-1".to_vec())),
            env_fingerprint: Some(Ok(b"env-1".to_vec())),
            apps: vec![app("Editor")],
            ..Device::default()
        }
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
