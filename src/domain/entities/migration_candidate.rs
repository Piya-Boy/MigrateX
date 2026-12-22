//! What a scan snapshot offers for migration (`SPEC.md` §11 steps 5 and 6): one
//! candidate per finding, with a stable id, and the areas whose findings may be
//! incomplete, so a short or empty list never reads as "nothing installed".
//!
//! Candidates carry no support level or methods: those come from the migration
//! strategy registry (`ARCHITECTURE.md` §21 item 7), and no method is ever chosen here.

use super::configuration::{Configuration, GIT_ITEM_NAME};
use super::inventory::{ComponentKind, Freshness};
use super::migration_item::ItemId;
use super::scan_snapshot::{ProblemScope, ScanArea, ScanSnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateKind {
    Application,
    Component(ComponentKind),
    Configuration,
}

/// One finding the user can select for migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Derived from the finding's key, so it is the same in every snapshot of the
    /// device while the finding exists.
    pub id: ItemId,
    pub name: String,
    pub kind: CandidateKind,
    pub freshness: Freshness,
    /// The value holds or may hold a secret (`SECURITY.md` §15). Always false for
    /// applications.
    pub sensitive: bool,
}

/// Why an area's candidates may not be everything on the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaGap {
    /// The platform cannot scan the area.
    Unsupported,
    /// The area's last scan failed; any candidates are from an earlier scan.
    Failed,
    /// Some entries could not be read.
    Incomplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidates {
    /// Applications, then environment components, in snapshot order, then
    /// configuration.
    pub items: Vec<Candidate>,
    /// Item areas whose candidates may be incomplete, in area order.
    pub gaps: Vec<(ScanArea, AreaGap)>,
}

/// The areas that yield migration items. System capabilities describe the device and
/// are not migrated.
const ITEM_AREAS: [ScanArea; 3] = [
    ScanArea::Applications,
    ScanArea::Environment,
    ScanArea::Configuration,
];

/// Every finding in `snapshot` as a candidate, and the gaps in its item areas.
pub fn candidates(snapshot: &ScanSnapshot) -> Candidates {
    let applications = snapshot.applications().iter().map(|app| Candidate {
        id: app.item_id(),
        name: app.name.clone(),
        kind: CandidateKind::Application,
        freshness: app.freshness,
        sensitive: false,
    });
    let components = snapshot.environment().iter().map(|component| Candidate {
        id: component.item_id(),
        name: component.name.clone(),
        kind: CandidateKind::Component(component.kind),
        freshness: component.freshness,
        sensitive: component.sensitive,
    });
    let configuration = snapshot
        .configuration()
        .filter(|(found, _)| found.has_settings())
        .map(|(found, freshness)| Candidate {
            id: Configuration::item_id(),
            name: GIT_ITEM_NAME.to_owned(),
            kind: CandidateKind::Configuration,
            freshness,
            sensitive: found.may_hold_secret(),
        });
    Candidates {
        items: applications
            .chain(components)
            .chain(configuration)
            .collect(),
        gaps: ITEM_AREAS
            .into_iter()
            .filter_map(|area| area_gap(snapshot, area).map(|gap| (area, gap)))
            .collect(),
    }
}

/// Why what was read of `area` may not be everything, if it may not.
pub fn area_gap(snapshot: &ScanSnapshot, area: ScanArea) -> Option<AreaGap> {
    if snapshot.unsupported().contains(&area) {
        return Some(AreaGap::Unsupported);
    }
    let scopes = || {
        snapshot
            .problems()
            .iter()
            .filter(move |p| p.area == area)
            .map(|p| p.scope)
    };
    if scopes().any(|scope| scope == ProblemScope::Area) {
        Some(AreaGap::Failed)
    } else if scopes().any(|scope| scope == ProblemScope::Entry) {
        Some(AreaGap::Incomplete)
    } else {
        None
    }
}

/// A snapshot of `device` in which each key is a current application, so its
/// candidate id is `app:<key>`. For tests of plans and jobs.
#[cfg(test)]
pub(crate) fn snapshot_of_apps(device: &str, keys: &[&str]) -> ScanSnapshot {
    use super::device::DeviceId;
    use super::inventory::ApplicationInfo;
    use super::scan_snapshot::{AreaScan, Findings, ScanResults};
    let apps = keys
        .iter()
        .map(|key| ApplicationInfo {
            key: (*key).to_owned(),
            name: (*key).to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        })
        .collect();
    ScanSnapshot::first(
        DeviceId::new(device).expect("valid id"),
        ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings::complete(apps)),
            environment: AreaScan::Scanned(Findings::complete(Vec::new())),
            capabilities: AreaScan::Unsupported,
            fingerprints: Vec::new(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::DeviceId;
    use crate::domain::entities::inventory::{
        ApplicationInfo, ComponentValue, EnvironmentComponent,
    };
    use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanResults};

    fn app(key: &str, name: &str) -> ApplicationInfo {
        ApplicationInfo {
            key: key.to_owned(),
            name: name.to_owned(),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }
    }

    fn component(kind: ComponentKind, name: &str, sensitive: bool) -> EnvironmentComponent {
        EnvironmentComponent {
            kind,
            key: name.to_lowercase(),
            name: name.to_owned(),
            version: None,
            value: Some(ComponentValue::Text("v".to_owned())),
            sensitive,
            freshness: Freshness::Current,
        }
    }

    fn snapshot(results: ScanResults) -> ScanSnapshot {
        ScanSnapshot::first(DeviceId::new("local").expect("id"), results)
    }

    fn results(
        applications: AreaScan<Vec<ApplicationInfo>>,
        environment: AreaScan<Vec<EnvironmentComponent>>,
    ) -> ScanResults {
        ScanResults {
            configuration: AreaScan::Skipped,
            applications,
            environment,
            capabilities: AreaScan::Unsupported,
            fingerprints: Vec::new(),
        }
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("valid id")
    }

    #[test]
    fn every_finding_is_a_candidate_with_an_id_from_its_key() {
        let snap = snapshot(results(
            AreaScan::Scanned(Findings::complete(vec![
                app("HKLM64\\one", "Shared"),
                app("HKCU\\two", "Shared"),
            ])),
            AreaScan::Scanned(Findings::complete(vec![
                component(ComponentKind::EnvironmentVariable, "Path", false),
                component(ComponentKind::EnvironmentVariable, "API_TOKEN", true),
                component(ComponentKind::Runtime, "Path", false),
            ])),
        ));
        let found = candidates(&snap);
        let rows: Vec<_> = found
            .items
            .iter()
            .map(|c| (c.id.clone(), c.name.as_str(), c.kind, c.sensitive))
            .collect();
        let var = CandidateKind::Component(ComponentKind::EnvironmentVariable);
        assert_eq!(
            rows,
            [
                (
                    id("app:HKLM64\\one"),
                    "Shared",
                    CandidateKind::Application,
                    false
                ),
                (
                    id("app:HKCU\\two"),
                    "Shared",
                    CandidateKind::Application,
                    false
                ),
                (id("var:path"), "Path", var, false),
                (id("var:api_token"), "API_TOKEN", var, true),
                (
                    id("runtime:path"),
                    "Path",
                    CandidateKind::Component(ComponentKind::Runtime),
                    false
                ),
            ]
        );
        // Capabilities are not items, so their unsupported area is no gap.
        assert_eq!(found.gaps, []);
    }

    #[test]
    fn ids_come_from_keys_and_survive_a_rescan() {
        let first = snapshot(results(
            AreaScan::Scanned(Findings::complete(vec![app("k", "Editor")])),
            AreaScan::Scanned(Findings::complete(vec![component(
                ComponentKind::EnvironmentVariable,
                "Path",
                false,
            )])),
        ));
        let rescan = first.refresh(results(
            AreaScan::Scanned(Findings::complete(vec![app("k", "Editor 2")])),
            AreaScan::Scanned(Findings::complete(vec![component(
                ComponentKind::EnvironmentVariable,
                "PATH",
                false,
            )])),
        ));
        let ids = |s: &ScanSnapshot| -> Vec<ItemId> {
            candidates(s).items.into_iter().map(|c| c.id).collect()
        };
        assert_eq!(ids(&first), ids(&rescan));
    }

    #[test]
    fn freshness_is_carried() {
        let path = || component(ComponentKind::EnvironmentVariable, "Path", false);
        let first = snapshot(results(
            AreaScan::Scanned(Findings::complete(vec![app("k", "Editor")])),
            AreaScan::Scanned(Findings::complete(vec![path()])),
        ));
        let failed = first.refresh(results(
            AreaScan::Failed("denied".to_owned()),
            AreaScan::Scanned(Findings::complete(vec![path()])),
        ));
        let found = candidates(&failed);
        let freshness: Vec<_> = found.items.iter().map(|c| c.freshness).collect();
        assert_eq!(freshness, [Freshness::Unverified, Freshness::Current]);
        assert_eq!(found.gaps, [(ScanArea::Applications, AreaGap::Failed)]);

        let mut stale = first.clone();
        stale.mark_stale(ScanArea::Environment);
        let freshness: Vec<_> = candidates(&stale)
            .items
            .iter()
            .map(|c| c.freshness)
            .collect();
        assert_eq!(freshness, [Freshness::Current, Freshness::Stale]);
    }

    #[test]
    fn gaps_name_every_area_that_may_be_incomplete() {
        let unread = snapshot(results(
            AreaScan::Unsupported,
            AreaScan::Scanned(Findings {
                found: Vec::new(),
                unreadable: vec!["one value".to_owned()],
            }),
        ));
        assert_eq!(
            candidates(&unread).gaps,
            [
                (ScanArea::Applications, AreaGap::Unsupported),
                (ScanArea::Environment, AreaGap::Incomplete),
            ]
        );
        let failed_first = snapshot(results(
            AreaScan::Failed("denied".to_owned()),
            AreaScan::Failed("denied".to_owned()),
        ));
        let found = candidates(&failed_first);
        assert_eq!(found.items, []);
        assert_eq!(
            found.gaps,
            [
                (ScanArea::Applications, AreaGap::Failed),
                (ScanArea::Environment, AreaGap::Failed),
            ]
        );
    }
}
