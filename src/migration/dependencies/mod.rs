//! Dependency-aware restore order (`SPEC.md` §8, `ARCHITECTURE.md` §7): what the
//! restore engine does, and in which order, for a ready plan.
//!
//! The only relation the domain models is "this dependency is required by these
//! items", so the order is: every dependency the user chose to install, then every item
//! being migrated. Relations it does not model, such as an extension installed after
//! its host but before the host's data is restored, need strategies that declare them;
//! none does yet.

use crate::domain::entities::dependency::{DependencyDecision, DependencyStatus};
use crate::domain::entities::migration_item::{ItemId, MethodChoice};
use crate::domain::entities::migration_plan::MigrationPlan;

/// One step of the restore, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreStep {
    /// Install or update a dependency the user approved (by dependency id).
    InstallDependency(String),
    /// Restore an item. `at_risk` lists the missing or outdated dependencies it needs
    /// that will not be installed, so it may fail or migrate partially.
    RestoreItem { id: ItemId, at_risk: Vec<String> },
}

/// The steps for `plan`: approved dependency installs first, then the items being
/// migrated, each in plan order. A dependency is installed only while an item being
/// migrated needs it. Items the user skipped, unsupported items, and items
/// without a method produce no step; so do dependencies already present or skipped.
/// A dependency still undecided is not installed, and its items are at risk.
pub fn restore_order(plan: &MigrationPlan) -> Vec<RestoreStep> {
    let installed = |status: DependencyStatus, decision: Option<DependencyDecision>| {
        status == DependencyStatus::Present || decision == Some(DependencyDecision::Install)
    };
    let migrated = |id: &ItemId| {
        plan.items
            .iter()
            .any(|item| item.id() == id && matches!(item.choice(), Some(MethodChoice::Migrate(_))))
    };
    let installs = plan
        .dependencies
        .iter()
        // A present dependency never has a decision (`Dependency::decide`).
        .filter(|d| d.decision() == Some(DependencyDecision::Install))
        // Approved for its items; if none of them is migrated, nothing needs it.
        .filter(|d| d.required_by().iter().any(migrated))
        .map(|d| RestoreStep::InstallDependency(d.id().to_owned()));
    let items = plan
        .items
        .iter()
        .filter(|item| matches!(item.choice(), Some(MethodChoice::Migrate(_))))
        .map(|item| RestoreStep::RestoreItem {
            id: item.id().clone(),
            at_risk: plan
                .dependencies
                .iter()
                .filter(|d| d.required_by().contains(item.id()))
                .filter(|d| !installed(d.status(), d.decision()))
                .map(|d| d.id().to_owned())
                .collect(),
        });
    installs.chain(items).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::dependency::Dependency;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_item::{MigrationItem, MigrationMethod, SupportLevel};

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("id")
    }

    fn item(name: &str, choice: Option<MethodChoice>) -> MigrationItem {
        let mut item = MigrationItem::new(
            name,
            name,
            SupportLevel::Full,
            vec![MigrationMethod::FileBased],
            None,
            "",
        )
        .expect("valid");
        if let Some(choice) = choice {
            item.choose(choice).expect("offered");
        }
        item
    }

    fn dep(
        name: &str,
        needed_by: &[&str],
        status: DependencyStatus,
        decision: Option<DependencyDecision>,
    ) -> Dependency {
        let mut dep = Dependency::new(
            name,
            name,
            needed_by.iter().map(|s| id(s)).collect(),
            status,
            "",
        )
        .expect("valid");
        if let Some(decision) = decision {
            dep.decide(decision).expect("not present");
        }
        dep
    }

    fn plan(items: Vec<MigrationItem>, dependencies: Vec<Dependency>) -> MigrationPlan {
        MigrationPlan {
            source: device("old", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items,
            dependencies,
            conflicts: Vec::new(),
            include_secrets: false,
            backup: Default::default(),
        }
    }

    const COPY: Option<MethodChoice> = Some(MethodChoice::Migrate(MigrationMethod::FileBased));

    fn restore(item: &str, at_risk: &[&str]) -> RestoreStep {
        RestoreStep::RestoreItem {
            id: id(item),
            at_risk: at_risk.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn approved_dependencies_come_before_the_items() {
        let steps = restore_order(&plan(
            vec![item("editor", COPY), item("db", COPY)],
            vec![
                dep(
                    "runtime",
                    &["editor"],
                    DependencyStatus::Missing,
                    Some(DependencyDecision::Install),
                ),
                dep(
                    "redist",
                    &["db"],
                    DependencyStatus::Outdated,
                    Some(DependencyDecision::Install),
                ),
            ],
        ));
        assert_eq!(
            steps,
            [
                RestoreStep::InstallDependency("runtime".to_owned()),
                RestoreStep::InstallDependency("redist".to_owned()),
                restore("editor", &[]),
                restore("db", &[]),
            ]
        );
    }

    #[test]
    fn present_and_skipped_dependencies_are_not_installed() {
        let steps = restore_order(&plan(
            vec![item("editor", COPY)],
            vec![
                dep("winget", &["editor"], DependencyStatus::Present, None),
                dep(
                    "runtime",
                    &["editor"],
                    DependencyStatus::Missing,
                    Some(DependencyDecision::Skip),
                ),
            ],
        ));
        // The editor needs a runtime that will not be installed.
        assert_eq!(steps, [restore("editor", &["runtime"])]);
    }

    #[test]
    fn a_dependency_no_migrated_item_needs_is_not_installed() {
        let steps = restore_order(&plan(
            vec![
                item("editor", Some(MethodChoice::Skip)),
                item("viewer", COPY),
            ],
            vec![dep(
                "runtime",
                &["editor"],
                DependencyStatus::Missing,
                Some(DependencyDecision::Install),
            )],
        ));
        assert_eq!(steps, [restore("viewer", &[])]);
    }

    #[test]
    fn undecided_dependencies_leave_their_items_at_risk() {
        let steps = restore_order(&plan(
            vec![item("editor", COPY), item("viewer", COPY)],
            vec![dep(
                "runtime",
                &["editor"],
                DependencyStatus::Outdated,
                None,
            )],
        ));
        assert_eq!(
            steps,
            [restore("editor", &["runtime"]), restore("viewer", &[])]
        );
    }

    #[test]
    fn only_items_being_migrated_are_restored() {
        let unsupported = MigrationItem::new(
            "driver",
            "driver",
            SupportLevel::Unsupported,
            vec![],
            None,
            "x",
        )
        .expect("valid");
        let steps = restore_order(&plan(
            vec![
                item("skipped", Some(MethodChoice::Skip)),
                item("unchosen", None),
                unsupported,
                item("editor", COPY),
            ],
            Vec::new(),
        ));
        assert_eq!(steps, [restore("editor", &[])]);
    }
}
