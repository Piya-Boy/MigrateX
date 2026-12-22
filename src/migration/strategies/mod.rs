//! Migration strategy registry (`ARCHITECTURE.md` §6): the item MigrateX offers for
//! each scan finding, with its support level, methods, recommendation, and a note on
//! what is left out (`SPEC.md` §7).
//!
//! The registry never chooses a method; the user does. It never offers copying files
//! for an application it does not know (`SPEC.md` §7, `DESIGN.md` §7.2): such an
//! application gets a guided manual install (ADR 0004). A variable whose value may hold
//! a secret is offered for export but never recommended (`SECURITY.md` §7.2). Compatibility with a
//! destination is not checked here; that needs the destination's capabilities, which
//! wait on pairing (Q-003).

// Git for Windows' user configuration: the scan area that runs it is the next slice.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the configuration scan area calls it next")
)]
pub mod git;

use crate::domain::entities::inventory::{ApplicationInfo, ComponentKind, EnvironmentComponent};
use crate::domain::entities::migration_item::{MigrationItem, MigrationMethod, SupportLevel};
use crate::domain::entities::scan_snapshot::ScanSnapshot;
use crate::domain::errors::MigrationItemError;

/// Shown for an application no strategy recognizes.
const UNRECOGNIZED_APPLICATION: &str = "MigrateX has no strategy for this application. \
    Reinstall it on the destination yourself; its files and settings are not migrated, \
    and what it needs to run is not detected.";

/// Shown for a runtime or package manager no strategy recognizes.
const UNRECOGNIZED_COMPONENT: &str = "MigrateX has no strategy for this component. \
    Install it on the destination yourself; it is not migrated, and what it needs is \
    not detected.";

const VARIABLE: &str = "Exported from the source and set as a user variable on the destination.";

/// Shown for a variable whose value may hold a secret (`SECURITY.md` §7.2: identify
/// sensitive items, export them only with explicit authorization). Never includes the
/// value.
const SENSITIVE_VARIABLE: &str = "Its value may hold a secret. It is exported only if \
    you choose this method; otherwise skip it.";

const PATH_VARIABLE: &str = "Exported from the source. On the destination its entries \
    are merged with the existing PATH, never replacing it.";

/// One offered item per finding in `snapshot`, with the same id and in the same order
/// as its candidates: applications, then environment components.
pub fn offered_items(snapshot: &ScanSnapshot) -> Result<Vec<MigrationItem>, MigrationItemError> {
    let applications = snapshot.applications().iter().map(application_item);
    let components = snapshot.environment().iter().map(component_item);
    applications.chain(components).collect()
}

fn application_item(app: &ApplicationInfo) -> Result<MigrationItem, MigrationItemError> {
    MigrationItem::new(
        app.item_id().as_str(),
        app.name.as_str(),
        SupportLevel::Partial,
        vec![MigrationMethod::Manual],
        None,
        UNRECOGNIZED_APPLICATION,
    )
}

fn component_item(component: &EnvironmentComponent) -> Result<MigrationItem, MigrationItemError> {
    let id = component.item_id();
    let name = component.name.as_str();
    match component.kind {
        ComponentKind::EnvironmentVariable => {
            let export = MigrationMethod::ConfigurationExportImport;
            // A secret is never recommended for export: the user must pick it.
            let (recommended, note) = if component.sensitive {
                (None, SENSITIVE_VARIABLE)
            } else if component.name.eq_ignore_ascii_case("path") {
                (Some(export), PATH_VARIABLE)
            } else {
                (Some(export), VARIABLE)
            };
            MigrationItem::new(
                id.as_str(),
                name,
                SupportLevel::Full,
                vec![export],
                recommended,
                note,
            )
        }
        ComponentKind::Runtime | ComponentKind::PackageManager => MigrationItem::new(
            id.as_str(),
            name,
            SupportLevel::Partial,
            vec![MigrationMethod::Manual],
            None,
            UNRECOGNIZED_COMPONENT,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::DeviceId;
    use crate::domain::entities::inventory::{ComponentValue, Freshness};
    use crate::domain::entities::migration_candidate::candidates;
    use crate::domain::entities::migration_item::ItemId;
    use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanResults};

    fn app(key: &str) -> ApplicationInfo {
        ApplicationInfo {
            key: key.to_owned(),
            name: format!("{key} name"),
            version: None,
            publisher: None,
            install_location: None,
            size_bytes: None,
            freshness: Freshness::Current,
        }
    }

    fn component(kind: ComponentKind, name: &str) -> EnvironmentComponent {
        EnvironmentComponent {
            kind,
            key: name.to_lowercase(),
            name: name.to_owned(),
            version: None,
            value: Some(ComponentValue::Text("v".to_owned())),
            sensitive: false,
            freshness: Freshness::Current,
        }
    }

    fn snapshot() -> ScanSnapshot {
        ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                applications: AreaScan::Scanned(Findings::complete(vec![app("b"), app("a")])),
                environment: AreaScan::Scanned(Findings::complete(vec![
                    component(ComponentKind::EnvironmentVariable, "Path"),
                    component(ComponentKind::EnvironmentVariable, "EDITOR"),
                    component(ComponentKind::Runtime, "node"),
                    EnvironmentComponent {
                        sensitive: true,
                        ..component(ComponentKind::EnvironmentVariable, "API_TOKEN")
                    },
                ])),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        )
    }

    #[test]
    fn every_candidate_is_offered_once_in_order() {
        let snapshot = snapshot();
        let offered: Vec<ItemId> = offered_items(&snapshot)
            .expect("valid")
            .iter()
            .map(|item| item.id().clone())
            .collect();
        let candidate_ids: Vec<ItemId> = candidates(&snapshot)
            .items
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(offered, candidate_ids);
    }

    #[test]
    fn unrecognized_applications_get_a_guided_manual_install_only() {
        let items = offered_items(&snapshot()).expect("valid");
        let app = &items[0];
        assert_eq!(app.name(), "b name");
        assert_eq!(app.support(), SupportLevel::Partial);
        assert_eq!(app.methods(), [MigrationMethod::Manual]);
        assert_eq!(app.recommended(), None);
        assert_eq!(app.note(), UNRECOGNIZED_APPLICATION);
        assert_eq!(app.choice(), None);
    }

    #[test]
    fn variables_are_exported_and_path_is_merged() {
        let items = offered_items(&snapshot()).expect("valid");
        let export = MigrationMethod::ConfigurationExportImport;
        for variable in &items[2..4] {
            assert_eq!(variable.support(), SupportLevel::Full);
            assert_eq!(variable.methods(), [export]);
            assert_eq!(variable.recommended(), Some(export));
            assert_eq!(variable.choice(), None);
        }
        assert_eq!(items[2].note(), PATH_VARIABLE);
        assert_eq!(items[3].note(), VARIABLE);
    }

    #[test]
    fn other_components_get_a_guided_manual_install_only() {
        let items = offered_items(&snapshot()).expect("valid");
        let runtime = &items[4];
        assert_eq!(runtime.support(), SupportLevel::Partial);
        assert_eq!(runtime.methods(), [MigrationMethod::Manual]);
        assert_eq!(runtime.note(), UNRECOGNIZED_COMPONENT);
    }

    #[test]
    fn secrets_are_offered_but_never_recommended() {
        let items = offered_items(&snapshot()).expect("valid");
        let token = &items[5];
        assert_eq!(token.name(), "API_TOKEN");
        assert_eq!(
            token.methods(),
            [MigrationMethod::ConfigurationExportImport]
        );
        assert_eq!(token.recommended(), None);
        assert_eq!(token.note(), SENSITIVE_VARIABLE);
        assert_eq!(token.choice(), None);
    }
}
