//! Scan a device through its platform adapter (`SPEC.md` §6).
//!
//! Each area is scanned on its own, so one failing area does not stop the others. An
//! area the adapter does not support is recorded as unsupported, not as a failed scan
//! (`ARCHITECTURE.md` §4), so it never reads as a problem that a rescan could fix.

use crate::domain::entities::device::DeviceId;
use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanResults, ScanSnapshot};
use crate::platform::abstraction::{PlatformAdapter, PlatformCapability, PlatformError};

/// Scans every area once.
pub fn scan(adapter: &dyn PlatformAdapter) -> ScanResults {
    ScanResults {
        applications: area(adapter, PlatformCapability::DiscoverApplications, || {
            adapter.discover_applications()
        }),
        environment: area(adapter, PlatformCapability::InspectEnvironment, || {
            adapter.inspect_environment()
        }),
        capabilities: area(adapter, PlatformCapability::CollectDiagnostics, || {
            adapter.collect_system_diagnostics()
        }),
    }
}

/// The first snapshot of a device, or a refresh of its previous one.
pub fn scan_snapshot(
    adapter: &dyn PlatformAdapter,
    device: DeviceId,
    previous: Option<&ScanSnapshot>,
) -> ScanSnapshot {
    let results = scan(adapter);
    match previous {
        Some(snapshot) => snapshot.refresh(results),
        None => ScanSnapshot::first(device, results),
    }
}

fn area<T>(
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
    use crate::domain::entities::device_capabilities::DeviceCapabilities;
    use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};
    use crate::domain::entities::scan_snapshot::ScanArea;
    use crate::platform::abstraction::fixture::FixtureAdapter;

    fn app(name: &str) -> ApplicationInfo {
        ApplicationInfo {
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
}
