//! Build a migration package's contents in memory (`SPEC.md` §9, `ARCHITECTURE.md` §8).
//!
//! Only environment variables exported with `ConfigurationExportImport` have a payload
//! today; every other method either needs none (`Manual`) or has no producer yet and is
//! refused, never dropped. A plan that does not authorize secrets is blocked at the
//! plan gate. An authorized sensitive item is marked encrypted here and sealed by
//! [`store::write_package`] (`SECURITY.md` §6.1, §7.2). Building never touches the
//! disk; only the store writes, into a folder the caller supplies or a new one in the
//! package store the caller names.

use std::fmt;

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::domain::entities::inventory::{ComponentKind, ComponentValue};
use crate::domain::entities::migration_item::{
    ItemId, MethodChoice, MigrationMethod, SupportLevel,
};
use crate::domain::entities::migration_plan::{MigrationPlan, PlanBlocker};
use crate::domain::entities::package_manifest::{
    EntryPath, ManifestEntry, PackageManifest, SUPPORTED_FORMAT_VERSION, Sha256Digest,
};
use crate::domain::entities::scan_snapshot::ScanSnapshot;

mod store;
pub use store::{PackageWriteError, WrittenPackage, read_package, write_into_store};
// Restore (roadmap item 11) reads packages; until it lands these have no caller outside
// the store's own tests.
#[allow(unused_imports)]
pub use store::{MAX_MANIFEST_BYTES, PackageReadError, write_package};

/// Why a plan's package cannot be built. Carries item ids, never values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageBuildError {
    /// The plan's items are not usable findings in the snapshot.
    Snapshot(Vec<PlanBlocker>),
    /// The user has not chosen a method for the item.
    NoMethod(ItemId),
    /// No package producer exists for the item's method.
    UnsupportedMethod(ItemId),
    /// The item's value cannot be exported as it was found.
    UnsupportedValue(ItemId),
}

impl fmt::Display for PackageBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Snapshot(_) => "the plan does not match the latest scan of the source",
            Self::NoMethod(_) => "an item has no migration method yet",
            Self::UnsupportedMethod(_) => "an item's migration method cannot be packaged yet",
            Self::UnsupportedValue(_) => "an item's value cannot be exported as found",
        })
    }
}

impl std::error::Error for PackageBuildError {}

/// One package file. Its `Debug` output shows only the path and size, so payloads
/// never reach logs through formatting (`SECURITY.md` §15).
#[derive(Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: EntryPath,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for PackageFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PackageFile({}, {} bytes)",
            self.path.as_str(),
            self.bytes.len()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageContents {
    /// Holds no values: paths, sizes, hashes, and item ids only (`ARCHITECTURE.md` §8).
    pub manifest: PackageManifest,
    pub files: Vec<PackageFile>,
}

/// The package for `plan`, built from `snapshot`, the source's latest scan. Items
/// being migrated are listed in the manifest; skipped and unsupported items are not.
pub fn build_package(
    plan: &MigrationPlan,
    snapshot: &ScanSnapshot,
) -> Result<PackageContents, PackageBuildError> {
    let blockers = plan.snapshot_blockers(snapshot);
    if !blockers.is_empty() {
        return Err(PackageBuildError::Snapshot(blockers));
    }
    let mut items = Vec::new();
    let mut entries = Vec::new();
    let mut files = Vec::new();
    for item in &plan.items {
        if item.support() == SupportLevel::Unsupported {
            continue;
        }
        let method = match item.choice() {
            None => return Err(PackageBuildError::NoMethod(item.id().clone())),
            Some(MethodChoice::Skip) => continue,
            Some(MethodChoice::Migrate(method)) => method,
        };
        items.push(item.id().clone());
        match method {
            // The user installs it; nothing is packaged.
            MigrationMethod::Manual => {}
            MigrationMethod::ConfigurationExportImport => {
                let (bytes, sensitive) = variable_payload(item.id(), snapshot)?;
                let path = entry_path(files.len());
                entries.push(ManifestEntry {
                    path: path.clone(),
                    size: bytes.len() as u64,
                    sha256: sha256(&bytes),
                    item: item.id().clone(),
                    encrypted: sensitive,
                });
                files.push(PackageFile { path, bytes });
            }
            _ => return Err(PackageBuildError::UnsupportedMethod(item.id().clone())),
        }
    }
    Ok(PackageContents {
        manifest: PackageManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            items,
            entries,
        },
        files,
    })
}

/// Entry paths are numbered, never named after a variable: names are untrusted text.
fn entry_path(index: usize) -> EntryPath {
    // `environments/<digits>.json` always passes `EntryPath::new`.
    EntryPath::new(format!("environments/{index}.json")).unwrap_or_else(|_| unreachable!())
}

fn sha256(bytes: &[u8]) -> Sha256Digest {
    Sha256Digest::from_bytes(Sha256::digest(bytes).into())
}

/// The variable's name and value, with its type kept: an expandable value stays
/// expandable, so the restore is exact. The flag says whether the entry must be sealed.
fn variable_payload(
    id: &ItemId,
    snapshot: &ScanSnapshot,
) -> Result<(Vec<u8>, bool), PackageBuildError> {
    let component = snapshot
        .environment()
        .iter()
        .find(|c| c.kind == ComponentKind::EnvironmentVariable && &c.item_id() == id)
        .ok_or_else(|| PackageBuildError::UnsupportedMethod(id.clone()))?;
    let (value_type, value) = match &component.value {
        Some(ComponentValue::Text(text)) => ("text", text),
        Some(ComponentValue::Expandable(text)) => ("expandable", text),
        Some(ComponentValue::Raw { .. }) | None => {
            return Err(PackageBuildError::UnsupportedValue(id.clone()));
        }
    };
    let payload = json!({
        "kind": "environment-variable",
        "name": component.name,
        "value_type": value_type,
        "value": value,
    });
    Ok((payload.to_string().into_bytes(), component.sensitive))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::inventory::{EnvironmentComponent, Freshness};
    use crate::domain::entities::migration_item::MigrationItem;
    use crate::domain::entities::package_manifest::PackageLimits;
    use crate::domain::entities::scan_snapshot::{AreaScan, Findings, ScanArea, ScanResults};
    use crate::domain::errors::FreshnessBlocker;

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn variable(name: &str, value: ComponentValue, sensitive: bool) -> EnvironmentComponent {
        EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            key: name.to_lowercase(),
            name: name.to_owned(),
            version: None,
            value: Some(value),
            sensitive,
            freshness: Freshness::Current,
        }
    }

    fn snapshot() -> ScanSnapshot {
        ScanSnapshot::first(
            DeviceId::new("old").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(Vec::new())),
                environment: AreaScan::Scanned(Findings::complete(vec![
                    variable("EDITOR", ComponentValue::Text("code".to_owned()), false),
                    variable(
                        "TOOLS",
                        ComponentValue::Expandable("%USERPROFILE%\\tools".to_owned()),
                        false,
                    ),
                    variable(
                        "API_TOKEN",
                        ComponentValue::Text("fixture".to_owned()),
                        true,
                    ),
                ])),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        )
    }

    fn item(id: &str, method: MigrationMethod, choice: Option<MethodChoice>) -> MigrationItem {
        let mut item =
            MigrationItem::new(id, id, SupportLevel::Full, vec![method], None, "").expect("valid");
        if let Some(choice) = choice {
            item.choose(choice).expect("offered");
        }
        item
    }

    const EXPORT: MigrationMethod = MigrationMethod::ConfigurationExportImport;

    fn export(id: &str) -> MigrationItem {
        item(id, EXPORT, Some(MethodChoice::Migrate(EXPORT)))
    }

    fn plan(items: Vec<MigrationItem>) -> MigrationPlan {
        MigrationPlan {
            source: device("old", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items,
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            // Authorized, so a sensitive item can be packaged and encrypted.
            include_secrets: true,
        }
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s).expect("id")
    }

    fn payload(file: &PackageFile) -> serde_json::Value {
        serde_json::from_slice(&file.bytes).expect("json")
    }

    #[test]
    fn exported_variables_become_hashed_entries() {
        let contents = build_package(
            &plan(vec![export("var:editor"), export("var:tools")]),
            &snapshot(),
        )
        .expect("built");
        let paths: Vec<_> = contents.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["environments/0.json", "environments/1.json"]);
        assert_eq!(contents.manifest.items, [id("var:editor"), id("var:tools")]);
        for (entry, file) in contents.manifest.entries.iter().zip(&contents.files) {
            assert_eq!(entry.path, file.path);
            assert_eq!(entry.size, file.bytes.len() as u64);
            assert_eq!(entry.sha256, sha256(&file.bytes));
            assert!(!entry.encrypted);
        }
        assert_eq!(contents.manifest.entries[1].item, id("var:tools"));
        let limits = PackageLimits {
            max_entries: 10,
            max_entry_size: 1024,
            max_total_size: 4096,
        };
        assert_eq!(contents.manifest.problems(&limits), []);
    }

    #[test]
    fn values_keep_their_type() {
        let contents = build_package(
            &plan(vec![export("var:editor"), export("var:tools")]),
            &snapshot(),
        )
        .expect("built");
        let editor = payload(&contents.files[0]);
        assert_eq!(editor["name"], "EDITOR");
        assert_eq!(editor["value_type"], "text");
        assert_eq!(editor["value"], "code");
        let tools = payload(&contents.files[1]);
        assert_eq!(tools["value_type"], "expandable");
        assert_eq!(tools["value"], "%USERPROFILE%\\tools");
    }

    #[test]
    fn the_digest_is_sha256() {
        // FIPS 180-2 / NIST test vector for "abc".
        let expected = Sha256Digest::from_hex(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .expect("hex");
        assert_eq!(sha256(b"abc"), expected);
    }

    #[test]
    fn authorized_secrets_are_marked_for_encryption() {
        let contents = build_package(
            &plan(vec![export("var:editor"), export("var:api_token")]),
            &snapshot(),
        )
        .expect("built");
        assert!(!contents.manifest.entries[0].encrypted);
        assert!(contents.manifest.entries[1].encrypted);
        assert_eq!(contents.manifest.entries[1].item, id("var:api_token"));
        assert_eq!(payload(&contents.files[1])["value"], "fixture");
    }

    #[test]
    fn unauthorized_secrets_are_blocked_by_the_plan() {
        // A plan that does not authorize secrets never reaches the value gate: the
        // plan-level blocker names the sensitive item first (`SECURITY.md` §7.2).
        let mut plan = plan(vec![export("var:editor"), export("var:api_token")]);
        plan.include_secrets = false;
        assert_eq!(
            build_package(&plan, &snapshot()),
            Err(PackageBuildError::Snapshot(vec![
                PlanBlocker::SecretNotAuthorized(id("var:api_token"))
            ]))
        );
    }

    #[test]
    fn manual_skipped_and_unsupported_items_have_no_entry() {
        let manual = item(
            "var:editor",
            MigrationMethod::Manual,
            Some(MethodChoice::Migrate(MigrationMethod::Manual)),
        );
        let skipped = item("var:tools", EXPORT, Some(MethodChoice::Skip));
        let unsupported = MigrationItem::new(
            "var:api_token",
            "x",
            SupportLevel::Unsupported,
            vec![],
            None,
            "x",
        )
        .expect("valid");
        let contents =
            build_package(&plan(vec![manual, skipped, unsupported]), &snapshot()).expect("built");
        assert_eq!(contents.files, []);
        assert_eq!(contents.manifest.items, [id("var:editor")]);
    }

    #[test]
    fn methods_without_a_producer_are_refused_not_dropped() {
        let copy = item(
            "var:editor",
            MigrationMethod::FileBased,
            Some(MethodChoice::Migrate(MigrationMethod::FileBased)),
        );
        assert_eq!(
            build_package(&plan(vec![copy]), &snapshot()),
            Err(PackageBuildError::UnsupportedMethod(id("var:editor")))
        );
        let unchosen = item("var:editor", EXPORT, None);
        assert_eq!(
            build_package(&plan(vec![unchosen]), &snapshot()),
            Err(PackageBuildError::NoMethod(id("var:editor")))
        );
    }

    #[test]
    fn stale_findings_are_not_packaged() {
        let mut stale = snapshot();
        stale.mark_stale(ScanArea::Environment);
        assert_eq!(
            build_package(&plan(vec![export("var:editor")]), &stale),
            Err(PackageBuildError::Snapshot(vec![PlanBlocker::Freshness(
                id("var:editor"),
                FreshnessBlocker::Stale
            )]))
        );
    }

    #[test]
    fn raw_values_are_refused() {
        let raw = ScanSnapshot::first(
            DeviceId::new("old").expect("id"),
            ScanResults {
                configuration: AreaScan::Skipped,
                applications: AreaScan::Scanned(Findings::complete(Vec::new())),
                environment: AreaScan::Scanned(Findings::complete(vec![variable(
                    "BLOB",
                    ComponentValue::Raw {
                        native_type: 3,
                        bytes: vec![1, 2],
                    },
                    false,
                )])),
                capabilities: AreaScan::Unsupported,
                fingerprints: Vec::new(),
            },
        );
        assert_eq!(
            build_package(&plan(vec![export("var:blob")]), &raw),
            Err(PackageBuildError::UnsupportedValue(id("var:blob")))
        );
    }

    #[test]
    fn debug_output_shows_no_payload() {
        let contents =
            build_package(&plan(vec![export("var:editor")]), &snapshot()).expect("built");
        let debug = format!("{contents:?}");
        assert!(!debug.contains("code"), "{debug}");
        assert!(debug.contains("environments/0.json"));
    }

    #[test]
    fn each_error_message_names_its_condition() {
        // `Display` reaches the user through toasts and reports: every variant must
        // carry its own text, not a default.
        use std::fmt::Write as _;
        let cases: [(PackageBuildError, &str); 4] = [
            (
                PackageBuildError::Snapshot(vec![]),
                "the plan does not match the latest scan",
            ),
            (PackageBuildError::NoMethod(id("x")), "no migration method"),
            (
                PackageBuildError::UnsupportedMethod(id("x")),
                "cannot be packaged yet",
            ),
            (
                PackageBuildError::UnsupportedValue(id("x")),
                "cannot be exported as found",
            ),
        ];
        for (error, needle) in cases {
            let mut text = String::new();
            write!(&mut text, "{error}").expect("write");
            assert!(text.contains(needle), "{error:?} -> {text:?}");
        }
    }

    #[test]
    fn a_files_debug_shows_its_own_path_and_size_only() {
        // `Debug` on the file itself, not the whole package: a default write would
        // print nothing and lose the path and size (`SECURITY.md` §15).
        let file = PackageFile {
            path: entry_path(3),
            bytes: vec![0u8; 17],
        };
        let debug = format!("{file:?}");
        assert!(debug.contains("environments/3.json"), "{debug}");
        assert!(debug.contains("17 bytes"), "{debug}");
        assert!(!debug.contains("0u8"), "{debug}");
    }
}
