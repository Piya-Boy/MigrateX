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

pub mod git;

use crate::domain::entities::configuration::{Configuration, GIT_ITEM_NAME};
use crate::domain::entities::inventory::{ApplicationInfo, ComponentKind, EnvironmentComponent};
use crate::domain::entities::migration_item::{MigrationItem, MigrationMethod, SupportLevel};
use crate::domain::entities::scan_snapshot::ScanSnapshot;
use crate::domain::errors::MigrationItemError;
use crate::domain::value_objects::shown_text::readable;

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
    let configuration = snapshot
        .configuration()
        .filter(|(found, _)| found.has_settings())
        .map(|(found, _)| git_item(found));
    applications
        .chain(components)
        .chain(configuration)
        .collect()
}

/// Paths a note names of each kind; the rest are counted.
const NAMED_FILES: usize = 6;

/// Characters of a path a note shows.
const SHOWN_PATH: usize = 60;

/// Reported and not offered: MigrateX reads Git's settings and cannot write them yet,
/// so no method is true. The note says what to copy by hand.
fn git_item(found: &Configuration) -> Result<MigrationItem, MigrationItemError> {
    let mut note = "MigrateX does not copy Git's settings yet.".to_owned();
    if !found.files.is_empty() {
        let paths = found.files.iter().map(|f| f.path.as_str());
        note.push_str(&format!(
            " Copy these from your profile folder yourself: {}.",
            named(paths)
        ));
    }
    if found.may_hold_secret() {
        note.push_str(" Some may hold a secret.");
    }
    if found.missed().next().is_some() {
        let paths = found.missed().map(|s| s.path.as_str());
        note.push_str(&format!(" Not read, so check them too: {}.", named(paths)));
    }
    if !found.redirected.is_empty() {
        note.push_str(&format!(
            " {} is set on the source, so Git may keep settings elsewhere.",
            found.redirected.join(", ")
        ));
    }
    MigrationItem::new(
        Configuration::item_id().as_str(),
        GIT_ITEM_NAME,
        SupportLevel::Unsupported,
        Vec::new(),
        None,
        note,
    )
}

/// The first paths, cleaned and cut, and how many more there are. The source wrote them.
fn named<'a>(paths: impl Iterator<Item = &'a str>) -> String {
    let mut shown: Vec<String> = Vec::new();
    let mut more = 0;
    for path in paths {
        match readable(path) {
            Some(path) if shown.len() < NAMED_FILES => {
                shown.push(match path.char_indices().nth(SHOWN_PATH) {
                    Some((end, _)) => format!("{}…", &path[..end]),
                    None => path,
                });
            }
            _ => more += 1,
        }
    }
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    shown.join(", ")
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
    use crate::domain::entities::configuration::{ConfigFile, Left, Skipped};
    use crate::domain::entities::device::DeviceId;
    use crate::domain::entities::inventory::{ComponentValue, Freshness};
    use crate::domain::entities::migration_candidate::candidates;
    use crate::domain::entities::migration_item::ItemId;
    use crate::domain::entities::package_manifest::EntryPath;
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
                configuration: AreaScan::Skipped,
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

    fn with_git(found: Configuration) -> ScanSnapshot {
        ScanSnapshot::first(
            DeviceId::new("local").expect("id"),
            ScanResults {
                configuration: AreaScan::Scanned(Findings::complete(found)),
                applications: AreaScan::Scanned(Findings::complete(vec![app("a")])),
                environment: AreaScan::Scanned(Findings::complete(Vec::new())),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        )
    }

    #[test]
    fn git_settings_are_reported_after_the_other_findings_with_no_method() {
        let file = |path: &str, sensitive| ConfigFile {
            path: EntryPath::new(path).expect("path"),
            bytes: b"s3cret".to_vec(),
            sensitive,
        };
        let snapshot = with_git(Configuration {
            files: vec![file(".gitconfig", false), file(".config/git/ignore", false)],
            ..Configuration::default()
        });
        let items = offered_items(&snapshot).expect("valid");
        let found = candidates(&snapshot);
        let ids: Vec<&ItemId> = found.items.iter().map(|c| &c.id).collect();
        assert_eq!(items.iter().map(|i| i.id()).collect::<Vec<_>>(), ids);
        let git = &items[1];
        assert_eq!(git.name(), GIT_ITEM_NAME);
        assert_eq!(git.support(), SupportLevel::Unsupported);
        assert!(git.methods().is_empty());
        assert_eq!(
            git.note(),
            "MigrateX does not copy Git's settings yet. Copy these from your profile \
             folder yourself: .gitconfig, .config/git/ignore."
        );

        // Many files, a Thai name, a direction mark, and things left out.
        let mut files: Vec<ConfigFile> = (0..NAMED_FILES + 1)
            .map(|i| file(&format!(".config/git/{i}"), i == 0))
            .collect();
        files.insert(0, file(".config/git/\u{e07}\u{e32}\u{e19}\u{202e}", false));
        let skipped = |path: String, why| Skipped { path, why };
        let items = offered_items(&with_git(Configuration {
            files,
            redirected: vec!["HOME".to_owned()],
            skipped: vec![
                skipped("cred".to_owned(), Left::Credentials),
                skipped("extra".to_owned(), Left::NotListed),
                skipped("D:/work.inc".to_owned(), Left::OutsideFolder),
                skipped("x".repeat(SHOWN_PATH + 1), Left::Missing),
            ],
        }))
        .expect("valid");
        let note = items[1].note();
        assert!(
            note.contains(".config/git/\u{e07}\u{e32}\u{e19}, "),
            "{note}"
        );
        assert!(!note.contains('\u{202e}'), "{note}");
        assert!(note.contains(".config/git/4, 2 more."), "{note}");
        assert!(note.contains("Some may hold a secret."), "{note}");
        let cut = format!("too: D:/work.inc, {}\u{2026}.", "x".repeat(SHOWN_PATH));
        assert!(note.contains(&cut), "{note}");
        assert!(!note.contains("cred") && !note.contains("extra"), "{note}");
        assert!(note.ends_with("HOME is set on the source, so Git may keep settings elsewhere."));

        // Nothing to move, nothing offered.
        let items = offered_items(&with_git(Configuration::default())).expect("valid");
        assert_eq!(items.len(), 1);
        assert_eq!(
            candidates(&with_git(Configuration::default())).items.len(),
            1
        );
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
