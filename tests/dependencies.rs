//! Enforces the dependency allowlist (`dependency-allowlist.txt`) and exact version pins.
//!
//! Guards against hallucinated or typo-squatted crates: a crate that is not on the
//! allowlist, in the wrong section, unpinned, or from git or a path fails `cargo test`.

use std::collections::HashMap;
use std::fs;

const MANIFEST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
const ALLOWLIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/dependency-allowlist.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Normal,
    Dev,
    Windows,
}

impl Scope {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "normal" => Some(Self::Normal),
            "dev" => Some(Self::Dev),
            "windows" => Some(Self::Windows),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Dependency {
    name: String,
    scope: Scope,
    spec: String,
}

fn allowlist(text: &str) -> HashMap<String, Scope> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            assert_eq!(fields.len(), 3, "malformed allowlist line: {line}");
            let scope = Scope::parse(fields[1])
                .unwrap_or_else(|| panic!("unknown scope in allowlist line: {line}"));
            (fields[0].to_owned(), scope)
        })
        .collect()
}

/// Maps a manifest table header to a dependency scope. Unknown dependency tables panic.
fn table_scope(header: &str) -> Option<Scope> {
    let header = header.trim_matches(|c| c == '[' || c == ']').trim();
    let is_dep_table = |h: &str| {
        h.ends_with("dependencies") || h.contains("dependencies.") || h.contains("dependencies\"")
    };
    if !is_dep_table(header) {
        return None;
    }
    match header {
        "dependencies" => Some(Scope::Normal),
        "dev-dependencies" => Some(Scope::Dev),
        "target.'cfg(windows)'.dependencies" => Some(Scope::Windows),
        _ => panic!(
            "unsupported dependency table [{header}]: use [dependencies], [dev-dependencies], \
             or [target.'cfg(windows)'.dependencies] with inline entries"
        ),
    }
}

fn manifest_dependencies(text: &str) -> Vec<Dependency> {
    let mut scope = None;
    let mut deps = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            scope = table_scope(line);
            continue;
        }
        if let Some(scope) = scope
            && let Some((name, spec)) = line.split_once('=')
        {
            deps.push(Dependency {
                name: name.trim().trim_matches('"').to_owned(),
                scope,
                spec: spec.trim().to_owned(),
            });
        }
    }
    deps
}

/// Returns the version requirement string of an inline dependency spec.
fn version_requirement(spec: &str) -> Option<&str> {
    if let Some(rest) = spec.strip_prefix('"') {
        return rest.split('"').next();
    }
    let after = spec.split("version").nth(1)?;
    let after = after.trim_start().strip_prefix('=')?.trim_start();
    after.strip_prefix('"')?.split('"').next()
}

fn problems(manifest: &str, allow: &HashMap<String, Scope>) -> Vec<String> {
    let mut found = Vec::new();
    for dep in manifest_dependencies(manifest) {
        match allow.get(&dep.name) {
            None => found.push(format!("{}: not on dependency-allowlist.txt", dep.name)),
            Some(scope) if *scope != dep.scope => found.push(format!(
                "{}: allowed as {:?} but declared as {:?}",
                dep.name, scope, dep.scope
            )),
            Some(_) => {}
        }
        for forbidden in ["git", "path", "registry", "branch", "rev"] {
            let key = format!("{forbidden} =");
            let key_tight = format!("{forbidden}=");
            if dep.spec.contains(&key) || dep.spec.contains(&key_tight) {
                found.push(format!("{}: `{forbidden}` source is not allowed", dep.name));
            }
        }
        match version_requirement(&dep.spec) {
            Some(req) if req.starts_with('=') && req[1..].split('.').count() == 3 => {}
            Some(req) => found.push(format!(
                "{}: version \"{req}\" must be an exact pin like \"=1.2.3\"",
                dep.name
            )),
            None => found.push(format!("{}: no version requirement", dep.name)),
        }
    }
    found
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

#[test]
fn manifest_uses_only_allowlisted_pinned_crates() {
    let found = problems(&read(MANIFEST), &allowlist(&read(ALLOWLIST)));
    assert!(
        found.is_empty(),
        "dependency policy violations:\n{}",
        found.join("\n")
    );
}

#[test]
fn detector_rejects_bad_dependencies() {
    let allow = allowlist("serde | normal | x\ntempfile | dev | x\n");
    let manifest = r#"
[dependencies]
serde = { version = "=1.0.0", features = ["derive"] }
serd = "=1.0.0"
tempfile = "=3.0.0"
[dev-dependencies]
serde = "1.0"
[target.'cfg(windows)'.dependencies]
"#;
    let found = problems(manifest, &allow);
    assert!(found.iter().any(|p| p.starts_with("serd:")), "{found:?}");
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("tempfile: allowed as Dev")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("serde: allowed as Normal")),
        "{found:?}"
    );
    assert!(found.iter().any(|p| p.contains("exact pin")), "{found:?}");
    assert_eq!(found.len(), 4, "{found:?}");

    let git = problems(
        "[dependencies]\nserde = { git = \"https://example.com/serde\", version = \"=1.0.0\" }\n",
        &allow,
    );
    assert!(git.iter().any(|p| p.contains("`git` source")), "{git:?}");
}
