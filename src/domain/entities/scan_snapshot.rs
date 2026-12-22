//! What the last scan of a device found (`SPEC.md` §6, scan snapshots).
//!
//! Each area (applications, environment, system capabilities) is scanned on its own.
//! When an area fails on a rescan, its previous findings are kept but marked
//! `Unverified`, and the failure is recorded: prior results survive a partial failure,
//! and the user must approve before unverified findings are used. Findings in an area
//! where a device change was detected are marked `Stale` and must be rescanned.
//!
//! A scan that reads an area but cannot read some of its entries reports them, so
//! an incomplete area is never shown as complete. An area the platform cannot scan at
//! all is unsupported, which is not a failure and needs no rescan.

use std::collections::HashSet;
use std::fmt;
use std::hash::Hash;

use crate::domain::entities::configuration::Configuration;
use crate::domain::entities::device::DeviceId;
use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};
use crate::domain::entities::migration_item::ItemId;
use crate::domain::errors::ApprovalError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScanArea {
    Applications,
    Environment,
    SystemCapabilities,
    /// Configuration files a strategy knows.
    Configuration,
}

/// What a scan of one area read, and the entries it could not read. Messages are
/// shown to the user, so the scanner keeps secrets out of them (`SECURITY.md` §15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Findings<T> {
    pub found: T,
    pub unreadable: Vec<String>,
}

impl<T> Findings<T> {
    /// Findings with no unreadable entries.
    pub fn complete(found: T) -> Self {
        Self {
            found,
            unreadable: Vec::new(),
        }
    }
}

/// The outcome of scanning one area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AreaScan<T> {
    Scanned(Findings<T>),
    /// The area could not be read. The message is shown to the user.
    Failed(String),
    /// The platform cannot scan this area (`ARCHITECTURE.md` §4).
    Unsupported,
    /// Not scanned this time, because the area is unchanged since its last complete
    /// scan. Everything recorded for it is kept as it was.
    Skipped,
}

/// One scan of every area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanResults {
    pub applications: AreaScan<Vec<ApplicationInfo>>,
    pub environment: AreaScan<Vec<EnvironmentComponent>>,
    pub capabilities: AreaScan<DeviceCapabilities>,
    pub configuration: AreaScan<Configuration>,
    /// Fingerprints read just before each area was scanned.
    pub fingerprints: Vec<(ScanArea, Fingerprint)>,
}

/// The state of one area, read without scanning it, compared to tell whether the area
/// changed (`SPEC.md` §6: detect device changes). Opaque bytes from the platform,
/// compared exactly. `Debug` shows only the length: the bytes can list every
/// installed application.
#[derive(Clone, PartialEq, Eq)]
pub struct Fingerprint(Vec<u8>);

impl Fingerprint {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint(<{} bytes>)", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemScope {
    /// The whole area failed; its findings are from an earlier scan.
    Area,
    /// One entry could not be read; it is missing from the findings.
    Entry,
}

/// Something the last scan could not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanProblem {
    pub area: ScanArea,
    pub scope: ProblemScope,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanSnapshot {
    device: DeviceId,
    applications: Vec<ApplicationInfo>,
    environment: Vec<EnvironmentComponent>,
    capabilities: Option<(DeviceCapabilities, Freshness)>,
    configuration: Option<(Configuration, Freshness)>,
    problems: Vec<ScanProblem>,
    unsupported: Vec<ScanArea>,
    /// Fingerprints of areas whose last scan was complete.
    fingerprints: Vec<(ScanArea, Fingerprint)>,
    /// Unverified findings the user approved using. Approval covers this snapshot
    /// only: a refresh starts with none (`SPEC.md` §6).
    approved: HashSet<ItemId>,
}

impl ScanSnapshot {
    /// The first snapshot of a device. A failed area starts empty, with its problem.
    pub fn first(device: DeviceId, results: ScanResults) -> Self {
        let empty = Self {
            device,
            applications: Vec::new(),
            environment: Vec::new(),
            capabilities: None,
            configuration: None,
            problems: Vec::new(),
            unsupported: Vec::new(),
            fingerprints: Vec::new(),
            approved: HashSet::new(),
        };
        empty.refresh(results)
    }

    /// A new snapshot from a rescan. Areas that scanned replace their findings and
    /// report unreadable entries; areas that failed keep the previous findings,
    /// downgraded so none reads as current; unsupported areas are empty; skipped areas
    /// keep everything. Only a complete scan records the area's fingerprint, so a
    /// failed or partial area is always rescanned. Approvals are not kept: they were
    /// given for the findings as they stood.
    pub fn refresh(&self, results: ScanResults) -> Self {
        let mut outcome = Outcome::new(self, &results.fingerprints);
        let applications = outcome.merge(
            ScanArea::Applications,
            results.applications,
            |found| {
                carry_missing(
                    found,
                    &self.applications,
                    |a| a.key.clone(),
                    |a| &mut a.freshness,
                )
            },
            || downgraded_all(self.applications.clone(), |a| &mut a.freshness),
            || self.applications.clone(),
        );
        let environment = outcome.merge(
            ScanArea::Environment,
            results.environment,
            |found| {
                carry_missing(
                    found,
                    &self.environment,
                    EnvironmentComponent::identity,
                    |c| &mut c.freshness,
                )
            },
            || downgraded_all(self.environment.clone(), |c| &mut c.freshness),
            || self.environment.clone(),
        );
        // Disks are not carried over yet: an unreadable drive drops its previous entry.
        let capabilities = outcome.merge(
            ScanArea::SystemCapabilities,
            results
                .capabilities
                .map_found(|caps| Some((caps, Freshness::Current))),
            |found| found,
            || {
                self.capabilities
                    .clone()
                    .map(|(caps, freshness)| (caps, downgraded(freshness)))
            },
            || self.capabilities.clone(),
        );
        let configuration = outcome.merge(
            ScanArea::Configuration,
            results
                .configuration
                .map_found(|found| Some((found, Freshness::Current))),
            |found| found,
            || {
                self.configuration
                    .clone()
                    .map(|(found, freshness)| (found, downgraded(freshness)))
            },
            || self.configuration.clone(),
        );
        Self {
            device: self.device.clone(),
            applications,
            environment,
            capabilities,
            configuration,
            problems: outcome.problems,
            unsupported: outcome.unsupported,
            fingerprints: outcome.fingerprints,
            approved: HashSet::new(),
        }
    }

    /// Records the user's approval to use an unverified finding (`SPEC.md` §6).
    /// Current findings need none, and stale ones must be rescanned instead.
    pub fn approve(&mut self, id: &ItemId) -> Result<(), ApprovalError> {
        let applications = self.applications.iter().map(|a| (a.item_id(), a.freshness));
        let components = self.environment.iter().map(|c| (c.item_id(), c.freshness));
        let found = applications.chain(components).find(|(item, _)| item == id);
        match found.map(|(_, freshness)| freshness) {
            None => Err(ApprovalError::UnknownItem),
            Some(Freshness::Unverified) => {
                self.approved.insert(id.clone());
                Ok(())
            }
            Some(Freshness::Current | Freshness::Stale) => Err(ApprovalError::NotUnverified),
        }
    }

    /// Whether the user approved using this finding in this snapshot.
    pub fn is_approved(&self, id: &ItemId) -> bool {
        self.approved.contains(id)
    }

    /// The fingerprint recorded at the area's last complete scan.
    pub fn fingerprint(&self, area: ScanArea) -> Option<&Fingerprint> {
        self.fingerprints
            .iter()
            .find(|(a, _)| *a == area)
            .map(|(_, fingerprint)| fingerprint)
    }

    /// Whether `current` shows that the area changed since its last complete scan.
    /// False when either fingerprint is missing: no change is detected then, though
    /// the area is still rescanned (see [`ScanSnapshot::needs_rescan`]).
    pub fn changed(&self, area: ScanArea, current: Option<&Fingerprint>) -> bool {
        matches!((self.fingerprint(area), current), (Some(old), Some(new)) if old != new)
    }

    /// Whether the area must be rescanned: always, unless its last complete scan's
    /// fingerprint equals `current` and nothing in the area needs attention. A missing
    /// fingerprint, on either side, counts as a possible change.
    pub fn needs_rescan(&self, area: ScanArea, current: Option<&Fingerprint>) -> bool {
        let unchanged =
            matches!((self.fingerprint(area), current), (Some(old), Some(new)) if old == new);
        !unchanged || self.areas_needing_attention().contains(&area)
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
            ScanArea::Configuration => {
                if let Some((_, freshness)) = &mut self.configuration {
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
            (
                ScanArea::Configuration,
                self.configuration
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

    /// The configuration files read, `None` when they never were.
    pub fn configuration(&self) -> Option<(&Configuration, Freshness)> {
        self.configuration
            .as_ref()
            .map(|(found, freshness)| (found, *freshness))
    }

    /// What the last scan could not read: failed areas and unreadable entries.
    pub fn problems(&self) -> &[ScanProblem] {
        &self.problems
    }

    /// Areas the platform cannot scan.
    pub fn unsupported(&self) -> &[ScanArea] {
        &self.unsupported
    }
}

impl<T> AreaScan<T> {
    fn map_found<U>(self, f: impl FnOnce(T) -> U) -> AreaScan<U> {
        match self {
            Self::Scanned(findings) => AreaScan::Scanned(Findings {
                found: f(findings.found),
                unreadable: findings.unreadable,
            }),
            Self::Failed(message) => AreaScan::Failed(message),
            Self::Unsupported => AreaScan::Unsupported,
            Self::Skipped => AreaScan::Skipped,
        }
    }
}

/// Problems, unsupported areas, and fingerprints collected while merging one rescan.
struct Outcome<'a> {
    previous: &'a ScanSnapshot,
    new_fingerprints: &'a [(ScanArea, Fingerprint)],
    problems: Vec<ScanProblem>,
    unsupported: Vec<ScanArea>,
    fingerprints: Vec<(ScanArea, Fingerprint)>,
}

impl<'a> Outcome<'a> {
    fn new(previous: &'a ScanSnapshot, new_fingerprints: &'a [(ScanArea, Fingerprint)]) -> Self {
        Self {
            previous,
            new_fingerprints,
            problems: Vec::new(),
            unsupported: Vec::new(),
            fingerprints: Vec::new(),
        }
    }

    /// The area's findings after a rescan: the new ones (passed through `partial` when
    /// some entries were unreadable), the previous ones from `kept` when the area
    /// failed, empty when it is unsupported, or `unchanged` when it was skipped.
    fn merge<T: Default>(
        &mut self,
        area: ScanArea,
        result: AreaScan<T>,
        partial: impl FnOnce(T) -> T,
        kept: impl FnOnce() -> T,
        unchanged: impl FnOnce() -> T,
    ) -> T {
        match result {
            AreaScan::Scanned(findings) => {
                let found = if findings.unreadable.is_empty() {
                    let new = self.new_fingerprints.iter().find(|(a, _)| *a == area);
                    self.fingerprints.extend(new.cloned());
                    findings.found
                } else {
                    partial(findings.found)
                };
                self.problems
                    .extend(findings.unreadable.into_iter().map(|message| ScanProblem {
                        area,
                        scope: ProblemScope::Entry,
                        message,
                    }));
                found
            }
            AreaScan::Failed(message) => {
                self.problems.push(ScanProblem {
                    area,
                    scope: ProblemScope::Area,
                    message,
                });
                kept()
            }
            AreaScan::Unsupported => {
                self.unsupported.push(area);
                T::default()
            }
            AreaScan::Skipped => {
                let previous = self.previous;
                self.problems
                    .extend(previous.problems.iter().filter(|p| p.area == area).cloned());
                if previous.unsupported.contains(&area) {
                    self.unsupported.push(area);
                }
                self.fingerprints.extend(
                    previous
                        .fingerprints
                        .iter()
                        .filter(|(a, _)| *a == area)
                        .cloned(),
                );
                unchanged()
            }
        }
    }
}

/// After a scan with unreadable entries, a previous finding missing from `found` may be
/// one of them, so it is kept, downgraded, rather than read as uninstalled
/// (`SPEC.md` §6: preserve prior results after partial failures). Findings are matched
/// by `key`.
fn carry_missing<T: Clone, K: Eq + Hash>(
    mut found: Vec<T>,
    previous: &[T],
    key: impl Fn(&T) -> K,
    freshness: impl Fn(&mut T) -> &mut Freshness,
) -> Vec<T> {
    let present: HashSet<K> = found.iter().map(&key).collect();
    for old in previous {
        if !present.contains(&key(old)) {
            let mut item = old.clone();
            let f = freshness(&mut item);
            *f = downgraded(*f);
            found.push(item);
        }
    }
    found
}

fn downgraded_all<T>(mut items: Vec<T>, freshness: impl Fn(&mut T) -> &mut Freshness) -> Vec<T> {
    for item in &mut items {
        let f = freshness(item);
        *f = downgraded(*f);
    }
    items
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
            key: name.to_owned(),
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
            key: name.to_owned(),
            name: name.to_owned(),
            version: None,
            value: Some(ComponentValue::Text("v".to_owned())),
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
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings::complete(vec![app("Editor")])),
            environment: AreaScan::Scanned(Findings::complete(vec![var("Path")])),
            capabilities: AreaScan::Scanned(Findings::complete(caps())),
            fingerprints: vec![
                (ScanArea::Applications, fp("apps-1")),
                (ScanArea::Environment, fp("env-1")),
            ],
        }
    }

    fn fp(bytes: &str) -> Fingerprint {
        Fingerprint::new(bytes.as_bytes().to_vec())
    }

    fn skipped() -> ScanResults {
        ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Skipped,
            environment: AreaScan::Skipped,
            capabilities: AreaScan::Skipped,
            fingerprints: Vec::new(),
        }
    }

    #[test]
    fn skipped_areas_keep_everything() {
        let s = snapshot();
        assert_eq!(s.refresh(skipped()), s);
        // Problems, unsupported status, and stale findings too.
        let mut odd = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings {
                    found: vec![app("Editor")],
                    unreadable: vec!["an uninstall entry could not be read".to_owned()],
                }),
                environment: AreaScan::Unsupported,
                capabilities: AreaScan::Failed("x".to_owned()),
                fingerprints: Vec::new(),
            },
        );
        odd.mark_stale(ScanArea::Applications);
        assert_eq!(odd.refresh(skipped()), odd);
        assert_eq!(odd.refresh(skipped()).problems().len(), 2);
        assert_eq!(
            odd.refresh(skipped()).unsupported(),
            [ScanArea::Environment]
        );
    }

    #[test]
    fn only_a_complete_scan_records_a_fingerprint() {
        let s = snapshot();
        assert_eq!(s.fingerprint(ScanArea::Applications), Some(&fp("apps-1")));
        // Diagnostics came with no fingerprint.
        assert_eq!(s.fingerprint(ScanArea::SystemCapabilities), None);
        let partial = s.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: vec![app("Editor")],
                unreadable: vec!["x".to_owned()],
            }),
            ..ok()
        });
        assert_eq!(partial.fingerprint(ScanArea::Applications), None);
        assert_eq!(
            partial.fingerprint(ScanArea::Environment),
            Some(&fp("env-1"))
        );
        let failed = s.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            environment: AreaScan::Failed("x".to_owned()),
            ..ok()
        });
        assert_eq!(failed.fingerprint(ScanArea::Environment), None);
    }

    #[test]
    fn change_needs_two_fingerprints_and_rescan_needs_a_match() {
        let s = snapshot();
        let area = ScanArea::Applications;
        assert!(!s.changed(area, Some(&fp("apps-1"))));
        assert!(s.changed(area, Some(&fp("apps-2"))));
        assert!(!s.changed(area, None));
        assert!(!s.changed(ScanArea::SystemCapabilities, Some(&fp("caps"))));
        assert!(!s.needs_rescan(area, Some(&fp("apps-1"))));
        assert!(s.needs_rescan(area, Some(&fp("apps-2"))));
        assert!(s.needs_rescan(area, None));
        assert!(s.needs_rescan(ScanArea::SystemCapabilities, Some(&fp("caps"))));
    }

    #[test]
    fn fingerprint_debug_shows_only_its_length() {
        assert_eq!(format!("{:?}", fp("Editor")), "Fingerprint(<6 bytes>)");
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
            configuration: AreaScan::Skipped,
            applications: AreaScan::Failed("registry read failed".to_owned()),
            environment: AreaScan::Scanned(Findings::complete(vec![var("Path"), var("TEMP")])),
            capabilities: AreaScan::Failed("diagnostics failed".to_owned()),
            fingerprints: Vec::new(),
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
                    scope: ProblemScope::Area,
                    message: "registry read failed".to_owned()
                },
                ScanProblem {
                    area: ScanArea::SystemCapabilities,
                    scope: ProblemScope::Area,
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
            configuration: AreaScan::Skipped,
            applications: AreaScan::Failed("x".to_owned()),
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
                configuration: AreaScan::Skipped,
                capabilities: AreaScan::Failed("x".to_owned()),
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
            configuration: AreaScan::Skipped,
            environment: AreaScan::Failed("x".to_owned()),
            capabilities: AreaScan::Failed("x".to_owned()),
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
            configuration: AreaScan::Skipped,
            environment: AreaScan::Failed("x".to_owned()),
            ..ok()
        });
        assert_eq!(s.environment()[0].freshness, Freshness::Unverified);
        assert_eq!(s.areas_needing_attention(), [ScanArea::Environment]);
    }

    #[test]
    fn unreadable_entries_are_reported_and_need_attention() {
        let s = snapshot().refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: vec![app("Editor"), app("Viewer")],
                unreadable: vec!["an uninstall entry could not be read".to_owned()],
            }),
            ..ok()
        });
        assert_eq!(s.applications().len(), 2);
        assert!(
            s.applications()
                .iter()
                .all(|a| a.freshness == Freshness::Current)
        );
        assert_eq!(
            s.problems(),
            [ScanProblem {
                area: ScanArea::Applications,
                scope: ProblemScope::Entry,
                message: "an uninstall entry could not be read".to_owned(),
            }]
        );
        assert_eq!(s.areas_needing_attention(), [ScanArea::Applications]);
    }

    #[test]
    fn entry_problems_keep_missing_previous_findings_as_unverified() {
        let before = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(vec![app("Foo"), app("Bar")])),
                environment: AreaScan::Scanned(Findings::complete(vec![var("Path"), var("TOKEN")])),
                ..ok()
            },
        );
        let after = before.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: vec![app("Bar"), app("New")],
                unreadable: vec!["an uninstall entry could not be read".to_owned()],
            }),
            environment: AreaScan::Scanned(Findings {
                // Renamed in case only; the adapter gives it the same key.
                found: vec![EnvironmentComponent {
                    key: "Path".to_owned(),
                    ..var("PATH")
                }],
                unreadable: vec!["a user variable could not be read".to_owned()],
            }),
            ..ok()
        });
        let freshness = |name: &str| {
            after
                .applications()
                .iter()
                .find(|a| a.name == name)
                .map(|a| a.freshness)
        };
        assert_eq!(freshness("Bar"), Some(Freshness::Current));
        assert_eq!(freshness("New"), Some(Freshness::Current));
        assert_eq!(freshness("Foo"), Some(Freshness::Unverified));
        assert_eq!(after.applications().len(), 3);
        // `Path` and `PATH` share a key, so they are one finding; only `TOKEN` is
        // carried.
        let names: Vec<_> = after
            .environment()
            .iter()
            .map(|c| (c.name.as_str(), c.freshness))
            .collect();
        assert_eq!(
            names,
            [
                ("PATH", Freshness::Current),
                ("TOKEN", Freshness::Unverified)
            ]
        );
    }

    #[test]
    fn unverified_components_can_be_approved() {
        let before = ScanSnapshot::first(DeviceId::new("local").expect("id"), ok());
        let mut after = before.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            environment: AreaScan::Failed("denied".to_owned()),
            ..ok()
        });
        let path = ItemId::new("var:Path").expect("id");
        assert_eq!(after.approve(&path), Ok(()));
        assert!(after.is_approved(&path));
    }

    #[test]
    fn components_of_another_kind_are_not_the_same_finding() {
        let runtime = EnvironmentComponent {
            kind: ComponentKind::Runtime,
            ..var("Path")
        };
        let before = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                environment: AreaScan::Scanned(Findings::complete(vec![
                    var("Path"),
                    runtime.clone(),
                ])),
                ..ok()
            },
        );
        let after = before.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            environment: AreaScan::Scanned(Findings {
                found: vec![var("Path")],
                unreadable: vec!["x".to_owned()],
            }),
            ..ok()
        });
        let kept: Vec<_> = after
            .environment()
            .iter()
            .map(|c| (c.kind, c.freshness))
            .collect();
        assert_eq!(
            kept,
            [
                (ComponentKind::EnvironmentVariable, Freshness::Current),
                (ComponentKind::Runtime, Freshness::Unverified)
            ]
        );
    }

    #[test]
    fn applications_are_carried_by_key_not_name() {
        // Two installs share a name; only one is found next to an unreadable entry.
        let install = |key: &str| ApplicationInfo {
            key: key.to_owned(),
            ..app("Shared Name")
        };
        let before = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(vec![
                    install("one"),
                    install("two"),
                ])),
                ..ok()
            },
        );
        let after = before.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: vec![install("one")],
                unreadable: vec!["x".to_owned()],
            }),
            ..ok()
        });
        let kept: Vec<_> = after
            .applications()
            .iter()
            .map(|a| (a.key.as_str(), a.freshness))
            .collect();
        assert_eq!(
            kept,
            [("one", Freshness::Current), ("two", Freshness::Unverified)]
        );
    }

    #[test]
    fn without_entry_problems_missing_findings_are_gone() {
        let before = ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(vec![app("Foo"), app("Bar")])),
                ..ok()
            },
        );
        let after = before.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings::complete(vec![app("Bar")])),
            ..ok()
        });
        assert_eq!(after.applications(), [app("Bar")]);
    }

    #[test]
    fn unsupported_area_is_empty_explicit_and_not_a_failure() {
        let s = snapshot().refresh(ScanResults {
            configuration: AreaScan::Skipped,
            environment: AreaScan::Unsupported,
            ..ok()
        });
        assert!(s.environment().is_empty());
        assert_eq!(s.unsupported(), [ScanArea::Environment]);
        assert!(s.problems().is_empty());
        assert!(s.areas_needing_attention().is_empty());
        // Supported again on a later scan.
        assert!(s.refresh(ok()).unsupported().is_empty());
    }

    #[test]
    fn unsupported_capabilities_clear_earlier_values() {
        let s = snapshot().refresh(ScanResults {
            configuration: AreaScan::Skipped,
            capabilities: AreaScan::Unsupported,
            ..ok()
        });
        assert_eq!(s.capabilities(), None);
        assert_eq!(s.unsupported(), [ScanArea::SystemCapabilities]);
    }

    #[test]
    fn stale_applications_are_marked() {
        let mut s = snapshot();
        s.mark_stale(ScanArea::Applications);
        assert_eq!(s.applications()[0].freshness, Freshness::Stale);
        assert_eq!(s.areas_needing_attention(), [ScanArea::Applications]);
    }
}
