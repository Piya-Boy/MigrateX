//! Enforces layer boundaries from `ARCHITECTURE.md` §20 by scanning source files.

use std::fs;
use std::path::{Path, PathBuf};

const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// Layers that must stay independent of the UI framework.
const UI_FREE_LAYERS: &[&str] = &[
    "domain",
    "application",
    "infrastructure",
    "platform",
    "migration",
    "jobs",
    "recovery",
    "notifications",
    "reporting",
    "plugins",
];

/// Identifiers that mark a dependency on the UI framework.
const UI_CRATES: &[&str] = &["egui", "eframe"];

/// Identifiers that mark a dependency on Windows APIs.
const WINDOWS_CRATES: &[&str] = &["windows::", "windows_sys::", "winapi::"];

/// `unsafe` code and overrides of the `unsafe_code` lint (`SECURITY.md` §17, ADR 0003).
const UNSAFE: &[&str] = &["unsafe", "unsafe_code"];

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files
}

/// `line` with the contents of its one-line string literals blanked: UI text may say
/// "unsafe" or name a crate without being code.
fn without_strings(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            match c {
                '\\' => i += 1,
                '"' => {
                    in_string = false;
                    out.push(c);
                }
                _ => {}
            }
        } else if c == '\'' && chars.get(i + 1) == Some(&'"') && chars.get(i + 2) == Some(&'\'') {
            // The char literal '"' opens no string.
            out.push_str("'\"'");
            i += 2;
        } else if c == '\'' && chars.get(i + 1) == Some(&'\\') && chars.get(i + 2) == Some(&'"') {
            // '\"' neither.
            out.push_str("'\\\"");
            i += 2;
        } else {
            in_string = c == '"';
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Source lines without line comments or string contents, so doc comments and UI text
/// may name crates freely.
fn code_lines(path: &Path) -> Vec<(usize, String)> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            (
                i + 1,
                without_strings(line.split("//").next().unwrap_or_default()),
            )
        })
        .collect()
}

fn mentions_crate(line: &str, krate: &str) -> bool {
    line.match_indices(krate).any(|(start, _)| {
        let before = line[..start].chars().next_back();
        let after = line[start + krate.len()..].chars().next();
        let is_ident = |c: char| c.is_alphanumeric() || c == '_';
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

/// Lines under `dir` that mention a needle, skipping files under `allowed`.
fn violations(
    dir: &Path,
    needles: &[&str],
    exact_ident: bool,
    allowed: Option<&Path>,
) -> Vec<String> {
    let mut found = Vec::new();
    for file in rust_files(dir) {
        if allowed.is_some_and(|allowed| file.starts_with(allowed)) {
            continue;
        }
        for (number, line) in code_lines(&file) {
            for needle in needles {
                let hit = if exact_ident {
                    mentions_crate(&line, needle)
                } else {
                    line.contains(needle)
                };
                if hit {
                    found.push(format!("{}:{number}: {}", file.display(), line.trim()));
                }
            }
        }
    }
    found
}

#[test]
fn non_ui_layers_do_not_depend_on_ui_framework() {
    let mut found = Vec::new();
    for layer in UI_FREE_LAYERS {
        found.extend(violations(
            &Path::new(SRC).join(layer),
            UI_CRATES,
            true,
            None,
        ));
    }
    assert!(
        found.is_empty(),
        "UI framework used outside src/ui:\n{}",
        found.join("\n")
    );
}

#[test]
fn windows_apis_only_in_windows_adapter() {
    let windows_dir = Path::new(SRC).join("platform").join("windows");
    let found = violations(Path::new(SRC), WINDOWS_CRATES, false, Some(&windows_dir));
    assert!(
        found.is_empty(),
        "Windows APIs used outside src/platform/windows:\n{}",
        found.join("\n")
    );
}

#[test]
fn unsafe_code_only_in_windows_adapter() {
    let windows_dir = Path::new(SRC).join("platform").join("windows");
    let found = violations(Path::new(SRC), UNSAFE, true, Some(&windows_dir));
    assert!(
        found.is_empty(),
        "unsafe code outside src/platform/windows:\n{}",
        found.join("\n")
    );
}

#[test]
fn detector_flags_ui_crate_use() {
    assert!(mentions_crate("use eframe::egui;", "egui"));
    assert!(mentions_crate("use eframe::egui;", "eframe"));
    assert!(!mentions_crate("let egui_like = 1;", "egui"));
}

#[test]
fn string_contents_are_not_code() {
    assert_eq!(
        without_strings(r#"let s = "unsafe"; unsafe {"#),
        r#"let s = ""; unsafe {"#
    );
    assert_eq!(without_strings(r#"x("a\"b") + y"#), r#"x("") + y"#);
    assert_eq!(without_strings(r#"'"' => unsafe {"#), r#"'"' => unsafe {"#);
    assert_eq!(
        without_strings(r#"'\"' => unsafe {"#),
        r#"'\"' => unsafe {"#
    );
}
