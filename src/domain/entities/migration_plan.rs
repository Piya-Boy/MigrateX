//! What will move from one source to one destination (`SPEC.md` §11, §13: one plan per
//! destination), and whether it is ready for final confirmation.

use std::collections::{HashMap, HashSet};

use super::conflict::Conflict;
use super::dependency::Dependency;
use super::device::{ConnectionStatus, DestinationBlocker, Device, DeviceRole, TrustState};
use super::inventory::Freshness;
use super::migration_candidate::candidates;
use super::migration_item::{ItemId, MethodChoice, MigrationItem, MigrationMethod, SupportLevel};
use super::scan_snapshot::ScanSnapshot;
use crate::domain::errors::FreshnessBlocker;

/// Why a plan cannot go to final confirmation yet. Mirrors the step gates of the
/// migration wizard (`design/mockups/Main.dc.html`, `gate`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanBlocker {
    SameDevice,
    SourceNotASource,
    SourceOffline,
    SourceNotTrusted,
    Destination(DestinationBlocker),
    NoItems,
    DuplicateItem(ItemId),
    /// Unsupported items are reported, not migrated.
    UnsupportedItem(ItemId),
    MethodNotChosen(ItemId),
    DependencyUndecided(String),
    ConflictUnresolved(String),
    /// The snapshot is of another device, so it says nothing about the source.
    SnapshotOfAnotherDevice,
    /// The item matches no finding in the snapshot: it is gone from the source, or
    /// was never found there.
    NotInSnapshot(ItemId),
    /// The item's finding is stale, or unverified without the user's approval.
    Freshness(ItemId, FreshnessBlocker),
    /// The item may hold a secret, and the user has not chosen to include secrets
    /// (`SECURITY.md` §7.2).
    SecretNotAuthorized(ItemId),
}

/// A migration plan for one destination. Fields are plain data; [`MigrationPlan::blockers`]
/// checks them as a whole, so every problem can be shown at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationPlan {
    pub source: Device,
    pub destination: Device,
    /// The items selected for migration.
    pub items: Vec<MigrationItem>,
    pub dependencies: Vec<Dependency>,
    pub conflicts: Vec<Conflict>,
    /// The user's explicit choice to migrate items that may hold secrets. Off until the
    /// user turns it on and confirms (`SECURITY.md` §7.2; the Package step's Secrets
    /// switch). While off, any such item not skipped blocks the plan.
    pub include_secrets: bool,
}

impl MigrationPlan {
    /// Every reason the plan is not ready against `snapshot`, the source's latest scan;
    /// empty when it is. Items skipped by the user are not migrated, so their
    /// findings may be stale.
    pub fn blockers(&self, snapshot: &ScanSnapshot) -> Vec<PlanBlocker> {
        let mut blockers = Vec::new();

        if self.source.id == self.destination.id {
            blockers.push(PlanBlocker::SameDevice);
        }
        if self.source.role != DeviceRole::Source {
            blockers.push(PlanBlocker::SourceNotASource);
        }
        if self.source.status == ConnectionStatus::Offline {
            blockers.push(PlanBlocker::SourceOffline);
        }
        if self.source.trust == TrustState::Untrusted {
            blockers.push(PlanBlocker::SourceNotTrusted);
        }
        blockers.extend(
            self.destination
                .destination_blockers()
                .into_iter()
                .map(PlanBlocker::Destination),
        );

        if self.items.is_empty() {
            blockers.push(PlanBlocker::NoItems);
        }
        let mut seen = HashSet::new();
        for item in &self.items {
            if !seen.insert(item.id()) {
                blockers.push(PlanBlocker::DuplicateItem(item.id().clone()));
            } else if item.support() == SupportLevel::Unsupported {
                blockers.push(PlanBlocker::UnsupportedItem(item.id().clone()));
            } else if item.choice().is_none() {
                blockers.push(PlanBlocker::MethodNotChosen(item.id().clone()));
            }
        }

        blockers.extend(self.snapshot_blockers(snapshot));

        blockers.extend(
            self.dependencies
                .iter()
                .filter(|d| d.needs_decision())
                // Only while an item that needs it may still be migrated.
                .filter(|d| {
                    d.required_by().iter().any(|id| {
                        self.items.iter().any(|item| {
                            item.id() == id
                                && item.support() != SupportLevel::Unsupported
                                && item.choice() != Some(MethodChoice::Skip)
                        })
                    })
                })
                .map(|d| PlanBlocker::DependencyUndecided(d.id().to_owned())),
        );
        blockers.extend(
            self.conflicts
                .iter()
                .filter(|c| c.resolution().is_none())
                .map(|c| PlanBlocker::ConflictUnresolved(c.id().to_owned())),
        );
        blockers
    }

    pub fn is_ready(&self, snapshot: &ScanSnapshot) -> bool {
        self.blockers(snapshot).is_empty()
    }

    /// Whether each migrated item is still a usable finding in `snapshot`: the part
    /// of [`MigrationPlan::blockers`] that packaging also checks.
    pub fn snapshot_blockers(&self, snapshot: &ScanSnapshot) -> Vec<PlanBlocker> {
        if snapshot.device() != &self.source.id {
            return vec![PlanBlocker::SnapshotOfAnotherDevice];
        }
        let found: HashMap<ItemId, (Freshness, bool)> = candidates(snapshot)
            .items
            .into_iter()
            .map(|c| (c.id, (c.freshness, c.sensitive)))
            .collect();
        let mut seen = HashSet::new();
        let mut blockers = Vec::new();
        for item in &self.items {
            if item.choice() == Some(MethodChoice::Skip) || !seen.insert(item.id()) {
                continue;
            }
            match found.get(item.id()) {
                None => blockers.push(PlanBlocker::NotInSnapshot(item.id().clone())),
                Some((freshness, sensitive)) => {
                    if let Err(blocker) = freshness.check_use(snapshot.is_approved(item.id())) {
                        blockers.push(PlanBlocker::Freshness(item.id().clone(), blocker));
                    }
                    // A manual step packages nothing, so there is nothing to authorize.
                    let manual = Some(MethodChoice::Migrate(MigrationMethod::Manual));
                    if *sensitive && !self.include_secrets && item.choice() != manual {
                        blockers.push(PlanBlocker::SecretNotAuthorized(item.id().clone()));
                    }
                }
            }
        }
        blockers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::conflict::{ConflictKind, ConflictResolution};
    use crate::domain::entities::dependency::{DependencyDecision, DependencyStatus};
    use crate::domain::entities::device::DeviceId;
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::MigrationMethod;
    use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanArea, ScanResults};
    use crate::domain::errors::ApprovalError;

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("valid id"),
            name: id.to_uppercase(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn item(id: &str) -> MigrationItem {
        MigrationItem::new(
            id,
            id,
            SupportLevel::Full,
            vec![MigrationMethod::FileBased],
            None,
            "",
        )
        .expect("valid item")
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("valid id")
    }

    /// The source's snapshot: the editor and the driver are found current.
    fn snapshot() -> ScanSnapshot {
        snapshot_of_apps("old-pc", &["editor", "driver"])
    }

    /// A plan with one decision of each kind still open.
    fn open_plan() -> MigrationPlan {
        MigrationPlan {
            source: device("old-pc", DeviceRole::Source),
            destination: device("new-pc", DeviceRole::Destination),
            items: vec![item("app:editor")],
            dependencies: vec![
                Dependency::new(
                    "runtime",
                    "Runtime",
                    vec![id("app:editor")],
                    DependencyStatus::Missing,
                    "",
                )
                .expect("valid"),
            ],
            conflicts: vec![
                Conflict::new(
                    "c1",
                    id("app:editor"),
                    ConflictKind::ExistingConfiguration,
                    vec![
                        ConflictResolution::Merge,
                        ConflictResolution::KeepDestination,
                    ],
                )
                .expect("valid"),
            ],
            include_secrets: false,
        }
    }

    #[test]
    fn open_decisions_block_until_made() {
        let mut plan = open_plan();
        assert_eq!(
            plan.blockers(&snapshot()),
            [
                PlanBlocker::MethodNotChosen(id("app:editor")),
                PlanBlocker::DependencyUndecided("runtime".to_owned()),
                PlanBlocker::ConflictUnresolved("c1".to_owned()),
            ]
        );

        plan.items[0]
            .choose(MethodChoice::Migrate(MigrationMethod::FileBased))
            .expect("offered");
        plan.dependencies[0]
            .decide(DependencyDecision::Install)
            .expect("missing");
        plan.conflicts[0]
            .resolve(ConflictResolution::Merge)
            .expect("offered");
        assert_eq!(plan.blockers(&snapshot()), []);
        assert!(plan.is_ready(&snapshot()));
    }

    #[test]
    fn device_problems_are_reported() {
        let mut plan = open_plan();
        plan.destination = plan.source.clone();
        plan.source.status = ConnectionStatus::Offline;
        plan.source.trust = TrustState::Untrusted;
        let blockers = plan.blockers(&snapshot());
        for expected in [
            PlanBlocker::SameDevice,
            PlanBlocker::SourceOffline,
            PlanBlocker::SourceNotTrusted,
            PlanBlocker::Destination(DestinationBlocker::NotADestination),
        ] {
            assert!(
                blockers.contains(&expected),
                "missing {expected:?} in {blockers:?}"
            );
        }

        let mut plan = open_plan();
        plan.source.role = DeviceRole::Storage;
        assert!(
            plan.blockers(&snapshot())
                .contains(&PlanBlocker::SourceNotASource)
        );
    }

    #[test]
    fn item_problems_are_reported() {
        let mut plan = open_plan();
        plan.items.clear();
        assert!(plan.blockers(&snapshot()).contains(&PlanBlocker::NoItems));

        let unsupported = MigrationItem::new(
            "app:driver",
            "Driver",
            SupportLevel::Unsupported,
            vec![],
            None,
            "fixture note",
        )
        .expect("valid item");
        plan.items = vec![item("app:editor"), item("app:editor"), unsupported];
        let blockers = plan.blockers(&snapshot());
        assert!(blockers.contains(&PlanBlocker::DuplicateItem(id("app:editor"))));
        assert!(blockers.contains(&PlanBlocker::UnsupportedItem(id("app:driver"))));
    }

    /// The editor's method is chosen and every other decision made.
    fn ready_plan() -> MigrationPlan {
        let mut plan = open_plan();
        plan.items[0]
            .choose(MethodChoice::Migrate(MigrationMethod::FileBased))
            .expect("offered");
        plan.dependencies[0]
            .decide(DependencyDecision::Install)
            .expect("missing");
        plan.conflicts[0]
            .resolve(ConflictResolution::Merge)
            .expect("offered");
        plan
    }

    /// A snapshot of the source in which the editor was carried over unverified,
    /// after a partial rescan.
    fn unverified_snapshot() -> ScanSnapshot {
        snapshot().refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: Vec::new(),
                unreadable: vec!["an entry".to_owned()],
            }),
            environment: AreaScan::Scanned(Findings::complete(Vec::new())),
            capabilities: AreaScan::Unsupported,
            fingerprints: Vec::new(),
        })
    }

    #[test]
    fn a_manual_step_needs_no_secret_authorization_and_every_other_method_does() {
        let mut plan = variable_plan(MethodChoice::Skip);
        plan.items = vec![
            MigrationItem::new(
                "var:api_token",
                "API_TOKEN",
                SupportLevel::Partial,
                vec![MigrationMethod::Manual, MigrationMethod::FileBased],
                None,
                "note",
            )
            .expect("item"),
        ];
        let mut choose = |method| {
            plan.items[0]
                .choose(MethodChoice::Migrate(method))
                .expect("offered");
            plan.snapshot_blockers(&snapshot_with_secret())
        };
        assert!(choose(MigrationMethod::Manual).is_empty());
        assert_eq!(
            choose(MigrationMethod::FileBased),
            [PlanBlocker::SecretNotAuthorized(id("var:api_token"))]
        );
    }

    /// A source with two variables, one of which may hold a secret.
    fn snapshot_with_secret() -> ScanSnapshot {
        use crate::domain::entities::inventory::{ComponentKind, EnvironmentComponent};
        let variable = |name: &str, sensitive| EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            key: name.to_lowercase(),
            name: name.to_owned(),
            version: None,
            value: None,
            sensitive,
            freshness: Freshness::Current,
        };
        ScanSnapshot::first(
            DeviceId::new("old-pc").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(Vec::new())),
                environment: AreaScan::Scanned(Findings::complete(vec![
                    variable("EDITOR", false),
                    variable("API_TOKEN", true),
                ])),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        )
    }

    fn variable_plan(token: MethodChoice) -> MigrationPlan {
        let mut plan = open_plan();
        let migrate = MethodChoice::Migrate(MigrationMethod::FileBased);
        let mut editor = item("var:editor");
        editor.choose(migrate).expect("offered");
        let mut secret = item("var:api_token");
        secret.choose(token).expect("offered");
        plan.items = vec![editor, secret];
        plan.dependencies.clear();
        plan.conflicts.clear();
        plan
    }

    #[test]
    fn secrets_need_the_users_explicit_choice() {
        let migrate = MethodChoice::Migrate(MigrationMethod::FileBased);
        let mut plan = variable_plan(migrate);
        assert_eq!(
            plan.blockers(&snapshot_with_secret()),
            [PlanBlocker::SecretNotAuthorized(id("var:api_token"))]
        );
        plan.include_secrets = true;
        assert_eq!(plan.blockers(&snapshot_with_secret()), []);
    }

    #[test]
    fn a_skipped_secret_needs_no_choice() {
        let plan = variable_plan(MethodChoice::Skip);
        assert_eq!(plan.blockers(&snapshot_with_secret()), []);
    }

    #[test]
    fn a_snapshot_of_another_device_blocks() {
        let other = snapshot_of_apps("someone-else", &["editor"]);
        assert_eq!(
            ready_plan().blockers(&other),
            [PlanBlocker::SnapshotOfAnotherDevice]
        );
    }

    #[test]
    fn items_must_still_be_in_the_snapshot() {
        let gone = snapshot_of_apps("old-pc", &["driver"]);
        assert_eq!(
            ready_plan().blockers(&gone),
            [PlanBlocker::NotInSnapshot(id("app:editor"))]
        );
    }

    #[test]
    fn stale_findings_block_even_when_approved() {
        let mut snap = unverified_snapshot();
        snap.approve(&id("app:editor")).expect("unverified");
        snap.mark_stale(ScanArea::Applications);
        assert_eq!(
            ready_plan().blockers(&snap),
            [PlanBlocker::Freshness(
                id("app:editor"),
                FreshnessBlocker::Stale
            )]
        );
    }

    #[test]
    fn unverified_findings_need_approval_for_this_snapshot_only() {
        let plan = ready_plan();
        let mut snap = unverified_snapshot();
        let needs_approval = [PlanBlocker::Freshness(
            id("app:editor"),
            FreshnessBlocker::NeedsApproval,
        )];
        assert_eq!(plan.blockers(&snap), needs_approval);

        snap.approve(&id("app:editor")).expect("unverified");
        assert_eq!(plan.blockers(&snap), []);

        // A refresh that still cannot read the editor asks again.
        let refreshed = snap.refresh(ScanResults {
            configuration: AreaScan::Skipped,
            applications: AreaScan::Scanned(Findings {
                found: Vec::new(),
                unreadable: vec!["an entry".to_owned()],
            }),
            environment: AreaScan::Scanned(Findings::complete(Vec::new())),
            capabilities: AreaScan::Unsupported,
            fingerprints: Vec::new(),
        });
        assert_eq!(plan.blockers(&refreshed), needs_approval);
    }

    #[test]
    fn only_unverified_findings_can_be_approved() {
        let mut current = snapshot();
        assert_eq!(
            current.approve(&id("app:editor")),
            Err(ApprovalError::NotUnverified)
        );
        assert_eq!(
            current.approve(&id("app:missing")),
            Err(ApprovalError::UnknownItem)
        );
        let mut stale = snapshot();
        stale.mark_stale(ScanArea::Applications);
        assert_eq!(
            stale.approve(&id("app:editor")),
            Err(ApprovalError::NotUnverified)
        );
        assert!(!current.is_approved(&id("app:editor")));
        assert!(!stale.is_approved(&id("app:editor")));
    }

    #[test]
    fn skipped_items_are_not_checked_against_the_snapshot() {
        let mut plan = ready_plan();
        plan.items[0].choose(MethodChoice::Skip).expect("always");
        let gone = snapshot_of_apps("old-pc", &[]);
        assert_eq!(plan.blockers(&gone), []);
        let mut stale = snapshot();
        stale.mark_stale(ScanArea::Applications);
        assert_eq!(plan.blockers(&stale), []);
    }

    #[test]
    fn dependencies_of_skipped_items_need_no_decision() {
        let mut plan = ready_plan();
        plan.dependencies[0] = Dependency::new(
            "runtime",
            "Runtime",
            vec![id("app:editor")],
            DependencyStatus::Missing,
            "",
        )
        .expect("valid");
        assert_eq!(
            plan.blockers(&snapshot()),
            [PlanBlocker::DependencyUndecided("runtime".to_owned())]
        );
        let mut skipped = plan.clone();
        skipped.items[0].choose(MethodChoice::Skip).expect("always");
        assert_eq!(skipped.blockers(&snapshot()), []);
        // An unsupported item is reported, never migrated.
        plan.items[0] = MigrationItem::new(
            "app:editor",
            "Editor",
            SupportLevel::Unsupported,
            vec![],
            None,
            "fixture note",
        )
        .expect("valid");
        assert_eq!(
            plan.blockers(&snapshot()),
            [PlanBlocker::UnsupportedItem(id("app:editor"))]
        );
    }
}
