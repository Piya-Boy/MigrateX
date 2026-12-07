//! What the last scan of a device found (`SPEC.md` §6, scan snapshots).
//!
//! Each area (applications, environment, system capabilities) is scanned on its own.
//! When an area fails on a rescan, its previous findings are kept but marked
//! `Unverified`, and the failure is recorded: prior results survive a partial failure,
//! and the user must approve before unverified findings are used. Findings in an area
//! where a device change was detected are marked `Stale` and must be rescanned.

use crate::domain::entities::device::DeviceId;
use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScanArea {
    Applications,
    Environment,
    SystemCapabilities,
}

/// The outcome of scanning one area. The failure message is shown to the user, so the
/// scanner must keep secrets out of it (`SECURITY.md` §15).
pub type AreaResult<T> = Result<T, String>;

/// One scan of every area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanResults {
    pub applications: AreaResult<Vec<ApplicationInfo>>,
    pub environment: AreaResult<Vec<EnvironmentComponent>>,
    pub capabilities: AreaResult<DeviceCapabilities>,
}

/// An area whose last scan failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanProblem {
    pub area: ScanArea,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanSnapshot {
    device: DeviceId,
    applications: Vec<ApplicationInfo>,
    environment: Vec<EnvironmentComponent>,
    capabilities: Option<(DeviceCapabilities, Freshness)>,
    problems: Vec<ScanProblem>,
}

impl ScanSnapshot {
    /// The first snapshot of a device. A failed area starts empty, with its problem.
    pub fn first(device: DeviceId, results: ScanResults) -> Self {
        let empty = Self {
            device,
            applications: Vec::new(),
            environment: Vec::new(),
            capabilities: None,
            problems: Vec::new(),
        };
        empty.refresh(results)
    }

    /// A new snapshot from a rescan. Areas that scanned replace their findings; areas
    /// that failed keep the previous findings, downgraded so none reads as current.
    pub fn refresh(&self, results: ScanResults) -> Self {
        let mut problems = Vec::new();
        let mut fail = |area, message| problems.push(ScanProblem { area, message });

        let applications = match results.applications {
            Ok(found) => found,
            Err(message) => {
                fail(ScanArea::Applications, message);
                let mut kept = self.applications.clone();
                kept.iter_mut()
                    .for_each(|a| a.freshness = downgraded(a.freshness));
                kept
            }
        };
        let environment = match results.environment {
            Ok(found) => found,
            Err(message) => {
                fail(ScanArea::Environment, message);
                let mut kept = self.environment.clone();
                kept.iter_mut()
                    .for_each(|c| c.freshness = downgraded(c.freshness));
                kept
            }
        };
        let capabilities = match results.capabilities {
            Ok(found) => Some((found, Freshness::Current)),
            Err(message) => {
                fail(ScanArea::SystemCapabilities, message);
                self.capabilities
                    .clone()
                    .map(|(caps, freshness)| (caps, downgraded(freshness)))
            }
        };
        Self {
            device: self.device.clone(),
            applications,
            environment,
            capabilities,
            problems,
        }
    }

    /// Marks every finding in `area` as stale after a device change was detected there.
    pub fn mark_stale(&mut self, area: ScanArea) {
        match area {
            ScanArea::Applications => self
                .applications
                .iter_mut()
                .for_each(|a| a.freshness = Freshness::Stale),
            ScanArea::Environment => self
                .environment
                .iter_mut()
                .for_each(|c| c.freshness = Freshness::Stale),
            ScanArea::SystemCapabilities => {
                if let Some((_, freshness)) = &mut self.capabilities {
                    *freshness = Freshness::Stale;
                }
            }
        }
    }

    /// Areas that cannot be trusted as they stand: their last scan failed, or a
    /// finding is not current. These need a rescan or the user's approval. A failed
    /// area with no findings is included, so an empty list never reads as "nothing
    /// installed".
    pub fn areas_needing_attention(&self) -> Vec<ScanArea> {
        let not_current = |freshness: Freshness| freshness != Freshness::Current;
        [
            (
                ScanArea::Applications,
                self.applications.iter().any(|a| not_current(a.freshness)),
            ),
            (
                ScanArea::Environment,
                self.environment.iter().any(|c| not_current(c.freshness)),
            ),
            (
                ScanArea::SystemCapabilities,
                self.capabilities
                    .as_ref()
                    .is_some_and(|(_, freshness)| not_current(*freshness)),
            ),
        ]
        .into_iter()
        .filter(|&(area, untrusted)| untrusted || self.problems.iter().any(|p| p.area == area))
        .map(|(area, _)| area)
        .collect()
    }

    pub fn device(&self) -> &DeviceId {
        &self.device
    }

    pub fn applications(&self) -> &[ApplicationInfo] {
        &self.applications
    }

    pub fn environment(&self) -> &[EnvironmentComponent] {
        &self.environment
    }

    pub fn capabilities(&self) -> Option<(&DeviceCapabilities, Freshness)> {
        self.capabilities
            .as_ref()
            .map(|(caps, freshness)| (caps, *freshness))
    }

    /// Areas whose last scan failed.
    pub fn problems(&self) -> &[ScanProblem] {
        &self.problems
    }
}

/// Freshness after a failed rescan. Current findings become unverified; stale findings
/// stay stale, since a failed scan does not confirm them.
const fn downgraded(freshness: Freshness) -> Freshness {
    match freshness {
        Freshness::Current | Freshness::Unverified => Freshness::Unverified,
        Freshness::Stale => Freshness::Stale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::inventory::{ComponentKind, ComponentValue};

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

    fn var(name: &str) -> EnvironmentComponent {
        EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            name: name.to_owned(),
            version: None,
            value: Some(ComponentValue::new("v")),
            sensitive: false,
            freshness: Freshness::Current,
        }
    }

    fn caps() -> DeviceCapabilities {
        DeviceCapabilities {
            os: "Windows".to_owned(),
            os_build: None,
            cpu: None,
            memory_bytes: Some(1),
            gpu: None,
            disks: vec![],
            agent_version: None,
        }
    }

    fn ok() -> ScanResults {
        ScanResults {
            applications: Ok(vec![app("Editor")]),
            environment: Ok(vec![var("Path")]),
            capabilities: Ok(caps()),
        }
    }

    fn snapshot() -> ScanSnapshot {
        ScanSnapshot::first(DeviceId::new("local").expect("id"), ok())
    }

    #[test]
    fn full_scan_is_current_with_no_problems() {
        let s = snapshot();
        assert_eq!(s.applications(), [app("Editor")]);
        assert_eq!(s.environment(), [var("Path")]);
        assert_eq!(s.capabilities(), Some((&caps(), Freshness::Current)));
        assert!(s.problems().is_empty());
        assert!(s.areas_needing_attention().is_empty());
    }

    #[test]
    fn failed_area_keeps_prior_findings_as_unverified() {
        let s = snapshot().refresh(ScanResults {
            applications: Err("registry read failed".to_owned()),
            environment: Ok(vec![var("Path"), var("TEMP")]),
            capabilities: Err("diagnostics failed".to_owned()),
        });
        assert_eq!(s.applications().len(), 1);
        assert_eq!(s.applications()[0].freshness, Freshness::Unverified);
        assert_eq!(s.environment().len(), 2);
        assert!(
            s.environment()
                .iter()
                .all(|c| c.freshness == Freshness::Current)
        );
        assert_eq!(s.capabilities(), Some((&caps(), Freshness::Unverified)));
        assert_eq!(
            s.problems(),
            [
                ScanProblem {
                    area: ScanArea::Applications,
                    message: "registry read failed".to_owned()
                },
                ScanProblem {
                    area: ScanArea::SystemCapabilities,
                    message: "diagnostics failed".to_owned()
                },
            ]
        );
        assert_eq!(
            s.areas_needing_attention(),
            [ScanArea::Applications, ScanArea::SystemCapabilities]
        );
        // Unverified findings need the user's approval before use.
        assert!(s.applications()[0].freshness.check_use(false).is_err());
    }

    #[test]
    fn successful_rescan_restores_current_and_clears_problems() {
        let failed = snapshot().refresh(ScanResults {
            applications: Err("x".to_owned()),
            ..ok()
        });
        let again = failed.refresh(ok());
        assert_eq!(again.applications()[0].freshness, Freshness::Current);
        assert!(again.problems().is_empty());
    }

    #[test]
    fn first_scan_failure_starts_empty_with_the_problem() {
        let s = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                capabilities: Err("x".to_owned()),
                ..ok()
            },
        );
        assert_eq!(s.capabilities(), None);
        assert_eq!(s.problems().len(), 1);
        // Failed with nothing found is not "nothing to look at".
        assert_eq!(s.areas_needing_attention(), [ScanArea::SystemCapabilities]);
    }

    #[test]
    fn stale_findings_stay_stale_until_rescanned() {
        let mut s = snapshot();
        s.mark_stale(ScanArea::Environment);
        s.mark_stale(ScanArea::SystemCapabilities);
        assert_eq!(s.environment()[0].freshness, Freshness::Stale);
        assert_eq!(s.capabilities().map(|(_, f)| f), Some(Freshness::Stale));
        assert_eq!(s.applications()[0].freshness, Freshness::Current);
        assert_eq!(
            s.areas_needing_attention(),
            [ScanArea::Environment, ScanArea::SystemCapabilities]
        );
        // A failed rescan does not turn stale into merely unverified.
        let failed = s.refresh(ScanResults {
            environment: Err("x".to_owned()),
            capabilities: Err("x".to_owned()),
            ..ok()
        });
        assert_eq!(failed.environment()[0].freshness, Freshness::Stale);
        assert_eq!(
            failed.capabilities().map(|(_, f)| f),
            Some(Freshness::Stale)
        );
        // A successful rescan does.
        assert_eq!(
            failed.refresh(ok()).environment()[0].freshness,
            Freshness::Current
        );
    }

    #[test]
    fn failed_environment_rescan_downgrades_current_findings() {
        let s = snapshot().refresh(ScanResults {
            environment: Err("x".to_owned()),
            ..ok()
        });
        assert_eq!(s.environment()[0].freshness, Freshness::Unverified);
        assert_eq!(s.areas_needing_attention(), [ScanArea::Environment]);
    }

    #[test]
    fn stale_applications_are_marked() {
        let mut s = snapshot();
        s.mark_stale(ScanArea::Applications);
        assert_eq!(s.applications()[0].freshness, Freshness::Stale);
        assert_eq!(s.areas_needing_attention(), [ScanArea::Applications]);
    }
}
