//! The third-party notices shipped in the exe list the crates the Windows build links
//! (Q-006). After a dependency change, run `python -I scripts/gen_notices.py`.

use std::collections::{BTreeSet, HashMap};
use std::process::Command;

use serde_json::Value;

const NOTICES: &str = include_str!("../THIRD-PARTY-NOTICES.txt");

/// `name version` of every crate linked into the Windows exe: the normal dependencies,
/// without proc macros, which run only while compiling.
fn linked() -> BTreeSet<String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", "x86_64-pc-windows-msvc"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata");
    assert!(output.status.success(), "cargo metadata failed");
    let metadata: Value = serde_json::from_slice(&output.stdout).expect("metadata");
    let index = |list: &Value| -> HashMap<String, Value> {
        let list = list.as_array().expect("list");
        list.iter()
            .map(|p| (p["id"].as_str().expect("id").to_owned(), p.clone()))
            .collect()
    };
    let packages = index(&metadata["packages"]);
    let nodes = index(&metadata["resolve"]["nodes"]);
    let mut seen = BTreeSet::new();
    let mut stack = vec![
        metadata["resolve"]["root"]
            .as_str()
            .expect("root")
            .to_owned(),
    ];
    let mut linked = BTreeSet::new();
    while let Some(id) = stack.pop() {
        for dep in nodes[&id]["deps"].as_array().expect("deps") {
            let found = dep["pkg"].as_str().expect("pkg");
            let kinds = dep["dep_kinds"].as_array().expect("kinds");
            let package = &packages[found];
            let is_macro = package["targets"]
                .as_array()
                .expect("targets")
                .iter()
                .any(|t| {
                    t["kind"]
                        .as_array()
                        .expect("kind")
                        .contains(&"proc-macro".into())
                });
            if is_macro || !kinds.iter().any(|k| k["kind"].is_null()) {
                continue;
            }
            if seen.insert(found.to_owned()) {
                stack.push(found.to_owned());
                let name = package["name"].as_str().expect("name");
                let version = package["version"].as_str().expect("version");
                linked.insert(format!("{name} {version}"));
            }
        }
    }
    linked
}

/// The crates the COMPONENTS section names, one `* name version:` line each.
fn listed() -> BTreeSet<String> {
    NOTICES
        .lines()
        .skip_while(|l| *l != "COMPONENTS")
        .take_while(|l| *l != "LICENSE TEXTS")
        .filter_map(|l| l.strip_prefix("* ")?.split_once(':'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[test]
fn the_notices_list_what_the_build_links() {
    let (linked, listed) = (linked(), listed());
    assert!(linked.len() > 100, "{}", linked.len());
    let missing: Vec<_> = linked.difference(&listed).collect();
    let extra: Vec<_> = listed.difference(&linked).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "run python -I scripts/gen_notices.py; missing {missing:?}, extra {extra:?}"
    );
}

/// The fonts, icons and borrowed code that no crate list would show.
#[test]
fn the_notices_name_the_bundled_assets() {
    for name in [
        "Inter (font)",
        "Noto Sans Thai (font)",
        "JetBrains Mono (font)",
        "Lucide (icon paths)",
        "Chromium accessibility code",
        "Rust standard library",
    ] {
        let line = format!("\n- {name}");
        assert!(
            NOTICES.replace('\r', "").contains(&line),
            "{name} is missing"
        );
    }
}

/// Every number a component refers to is a text in the file.
#[test]
fn every_license_reference_has_its_text() {
    let components = NOTICES
        .split_once("LICENSE TEXTS")
        .expect("both sections")
        .0;
    let references: BTreeSet<u32> = components
        .split('[')
        .skip(1)
        .filter_map(|part| part.split_once(']'))
        .flat_map(|(inside, _)| inside.split(','))
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    assert!(!references.is_empty());
    for n in references {
        let heading = format!("-------- [{n}] --------");
        assert!(NOTICES.contains(&heading), "no text {n}");
    }
}
