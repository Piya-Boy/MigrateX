//! What will move from one source to one destination (`SPEC.md` §11, §13: one plan per
//! destination), and whether it is ready for final confirmation.

use std::collections::HashSet;

use super::conflict::Conflict;
use super::dependency::Dependency;
use super::device::{ConnectionStatus, DestinationBlocker, Device, DeviceRole, TrustState};
use super::migration_item::{ItemId, MigrationItem, SupportLevel};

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
}

impl MigrationPlan {
    /// Every reason the plan is not ready; empty when it is.
    pub fn blockers(&self) -> Vec<PlanBlocker> {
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

        blockers.extend(
            self.dependencies
                .iter()
                .filter(|d| d.needs_decision())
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

    pub fn is_ready(&self) -> bool {
        self.blockers().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::conflict::{ConflictKind, ConflictResolution};
    use crate::domain::entities::dependency::{DependencyDecision, DependencyStatus};
    use crate::domain::entities::device::DeviceId;
    use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};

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
        )
        .expect("valid item")
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("valid id")
    }

    /// A plan with one decision of each kind still open.
    fn open_plan() -> MigrationPlan {
        MigrationPlan {
            source: device("old-pc", DeviceRole::Source),
            destination: device("new-pc", DeviceRole::Destination),
            items: vec![item("editor")],
            dependencies: vec![
                Dependency::new(
                    "runtime",
                    "Runtime",
                    vec![id("editor")],
                    DependencyStatus::Missing,
                )
                .expect("valid"),
            ],
            conflicts: vec![
                Conflict::new(
                    "c1",
                    id("editor"),
                    ConflictKind::ExistingConfiguration,
                    vec![
                        ConflictResolution::Merge,
                        ConflictResolution::KeepDestination,
                    ],
                )
                .expect("valid"),
            ],
        }
    }

    #[test]
    fn open_decisions_block_until_made() {
        let mut plan = open_plan();
        assert_eq!(
            plan.blockers(),
            [
                PlanBlocker::MethodNotChosen(id("editor")),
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
        assert_eq!(plan.blockers(), []);
        assert!(plan.is_ready());
    }

    #[test]
    fn device_problems_are_reported() {
        let mut plan = open_plan();
        plan.destination = plan.source.clone();
        plan.source.status = ConnectionStatus::Offline;
        plan.source.trust = TrustState::Untrusted;
        let blockers = plan.blockers();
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
        assert!(plan.blockers().contains(&PlanBlocker::SourceNotASource));
    }

    #[test]
    fn item_problems_are_reported() {
        let mut plan = open_plan();
        plan.items.clear();
        assert!(plan.blockers().contains(&PlanBlocker::NoItems));

        let unsupported =
            MigrationItem::new("driver", "Driver", SupportLevel::Unsupported, vec![], None)
                .expect("valid item");
        plan.items = vec![item("editor"), item("editor"), unsupported];
        let blockers = plan.blockers();
        assert!(blockers.contains(&PlanBlocker::DuplicateItem(id("editor"))));
        assert!(blockers.contains(&PlanBlocker::UnsupportedItem(id("driver"))));
    }
}
