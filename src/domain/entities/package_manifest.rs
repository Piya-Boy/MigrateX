//! The manifest of a migration package and its structural checks
//! (`SPEC.md` §9, `ARCHITECTURE.md` §8, `SECURITY.md` §8.1, §8.3).
//!
//! A manifest read from a package is untrusted. [`PackageManifest::problems`] checks what
//! can be checked without reading payloads: format version, entry paths, duplicate and
//! conflicting entries, sizes against caller limits, and item references.
//!
//! Left to infrastructure (roadmap item 9): hashing payloads against the declared
//! digests (`SECURITY.md` §8.2), entry types and symbolic links, decompression bombs,
//! and Windows path length limits.

use std::collections::HashSet;

use super::migration_item::ItemId;
use crate::domain::errors::EntryPathError;

/// The manifest format versions this build can read.
pub const SUPPORTED_FORMAT_VERSION: u32 = 1;

/// A relative path inside a package, `/`-separated.
///
/// Built only through [`EntryPath::new`], which rejects anything that could resolve
/// outside the extraction directory or name a special file on Windows (`SECURITY.md` §8.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryPath(String);

impl EntryPath {
    pub fn new(path: impl Into<String>) -> Result<Self, EntryPathError> {
        let path = path.into();
        if path.is_empty() {
            return Err(EntryPathError::Empty);
        }
        if path.chars().any(|c| c.is_control()) {
            return Err(EntryPathError::ControlCharacter);
        }
        // Backslashes would be separators on Windows; one separator keeps one spelling.
        if path.contains('\\') {
            return Err(EntryPathError::Backslash);
        }
        // Rejects drive letters ("C:x") and NTFS alternate data streams ("a:stream").
        if path.contains(':') {
            return Err(EntryPathError::Colon);
        }
        if path.starts_with('/') {
            return Err(EntryPathError::Absolute);
        }
        for component in path.split('/') {
            check_component(component)?;
        }
        Ok(Self(path))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn check_component(component: &str) -> Result<(), EntryPathError> {
    match component {
        "" => return Err(EntryPathError::EmptyComponent),
        "." | ".." => return Err(EntryPathError::DotComponent),
        _ => {}
    }
    // Windows drops trailing dots and spaces, so "a." and "a" would be the same file.
    if component.ends_with(['.', ' ']) {
        return Err(EntryPathError::TrailingDotOrSpace);
    }
    if component.contains(['<', '>', '"', '|', '?', '*']) {
        return Err(EntryPathError::ReservedCharacter);
    }
    let stem = component.split('.').next().unwrap_or(component);
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|n| {
                // Microsoft "Naming Files, Paths, and Namespaces": COM1-9, LPT1-9 and
                // the ISO 8859-1 superscripts. COM0 and LPT0 are not reserved.
                matches!(
                    n,
                    "1" | "2"
                        | "3"
                        | "4"
                        | "5"
                        | "6"
                        | "7"
                        | "8"
                        | "9"
                        | "\u{B9}"
                        | "\u{B2}"
                        | "\u{B3}"
                )
            })
        });
    if reserved {
        return Err(EntryPathError::ReservedName);
    }
    Ok(())
}

/// A SHA-256 digest (`SECURITY.md` §8.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sha256Digest([u8; 32]);

impl Sha256Digest {
    /// Parses 64 hexadecimal digits, either case. Returns `None` for anything else.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let bytes = hex.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (byte, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
            let high = (pair[0] as char).to_digit(16)?;
            let low = (pair[1] as char).to_digit(16)?;
            *byte = u8::try_from(high * 16 + low).ok()?;
        }
        Some(Self(out))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// One payload file in a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestEntry {
    pub path: EntryPath,
    /// Declared size in bytes.
    pub size: u64,
    pub sha256: Sha256Digest,
    /// The migration item the payload belongs to.
    pub item: ItemId,
    /// Whether the payload is encrypted (`SPEC.md` §9: sensitive payloads are).
    pub encrypted: bool,
}

/// Size limits a package must stay within. Set by the caller: no document fixes
/// the numbers yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageLimits {
    pub max_entries: usize,
    pub max_entry_size: u64,
    pub max_total_size: u64,
}

/// A structural problem in a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestProblem {
    UnsupportedFormatVersion(u32),
    TooManyEntries(usize),
    EntryTooLarge(EntryPath),
    TotalTooLarge,
    /// Two entries name the same file, also when they differ only in letter case
    /// (Windows file names ignore case).
    DuplicatePath(EntryPath),
    /// A file entry is also a directory of another entry, as `a` and `a/b`. Such an
    /// entry could redirect a later write (`SECURITY.md` §8.1: conflicting entries).
    PathConflict(EntryPath),
    /// The entry belongs to an item the manifest does not list.
    UnknownItem(EntryPath),
}

/// The manifest of a migration package. Fields are plain data, as decoded from the
/// package; nothing in it is trusted until [`PackageManifest::problems`] is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageManifest {
    pub format_version: u32,
    pub items: Vec<ItemId>,
    pub entries: Vec<ManifestEntry>,
}

impl PackageManifest {
    /// Every structural problem; empty when the manifest passes.
    pub fn problems(&self, limits: &PackageLimits) -> Vec<ManifestProblem> {
        let mut problems = Vec::new();
        if self.format_version != SUPPORTED_FORMAT_VERSION {
            // Nothing else in an unknown format can be interpreted safely.
            return vec![ManifestProblem::UnsupportedFormatVersion(
                self.format_version,
            )];
        }
        if self.entries.len() > limits.max_entries {
            problems.push(ManifestProblem::TooManyEntries(self.entries.len()));
        }

        let items: HashSet<&ItemId> = self.items.iter().collect();
        // Case-folded like Windows file names. `to_lowercase` approximates the NTFS
        // upcase table; it does not match it for every character.
        let folded: HashSet<String> = self
            .entries
            .iter()
            .map(|e| e.path.as_str().to_lowercase())
            .collect();
        let mut seen = HashSet::new();
        let mut total: Option<u64> = Some(0);
        for entry in &self.entries {
            if entry.size > limits.max_entry_size {
                problems.push(ManifestProblem::EntryTooLarge(entry.path.clone()));
            }
            total = total.and_then(|t| t.checked_add(entry.size));
            let key = entry.path.as_str().to_lowercase();
            let is_under_file = key
                .match_indices('/')
                .any(|(i, _)| folded.contains(&key[..i]));
            if is_under_file {
                problems.push(ManifestProblem::PathConflict(entry.path.clone()));
            }
            if !seen.insert(key) {
                problems.push(ManifestProblem::DuplicatePath(entry.path.clone()));
            }
            if !items.contains(&entry.item) {
                problems.push(ManifestProblem::UnknownItem(entry.path.clone()));
            }
        }
        if total.is_none_or(|t| t > limits.max_total_size) {
            problems.push(ManifestProblem::TotalTooLarge);
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    #[test]
    fn safe_paths_are_accepted() {
        for ok in [
            "a",
            "data/docs/report.xlsx",
            "configurations/.gitconfig",
            "data/รายงาน.xlsx",
            "a..b/c",
            "console.log",
            "COM10",
            "COM0",
            "lpt0.txt",
        ] {
            assert_eq!(EntryPath::new(ok).map(|p| p.0), Ok(ok.to_owned()), "{ok}");
        }
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        use EntryPathError::*;
        let cases = [
            ("", Empty),
            ("/etc/passwd", Absolute),
            ("../outside", DotComponent),
            ("a/../../b", DotComponent),
            ("a/./b", DotComponent),
            ("a//b", EmptyComponent),
            ("a/", EmptyComponent),
            ("a\\..\\b", Backslash),
            ("C:/Windows", Colon),
            ("C:relative", Colon),
            ("file.txt:stream", Colon),
            ("a\u{0}b", ControlCharacter),
            ("a\nb", ControlCharacter),
            ("dir./x", TrailingDotOrSpace),
            ("name ", TrailingDotOrSpace),
            ("a|b", ReservedCharacter),
            ("data/CON", ReservedName),
            ("nul.txt", ReservedName),
            ("Com1.log", ReservedName),
            ("lpt9", ReservedName),
            ("COM\u{B9}", ReservedName),
            ("data/lpt\u{B3}.log", ReservedName),
            ("NUL.tar.gz", ReservedName),
            ("aux .txt", ReservedName),
        ];
        for (path, expected) in cases {
            assert_eq!(EntryPath::new(path), Err(expected), "{path:?}");
        }
    }

    #[test]
    fn digest_parses_only_64_hex_digits() {
        let d = Sha256Digest::from_hex(DIGEST).expect("valid");
        assert_eq!(d.as_bytes()[0], 0x9f);
        assert_eq!(d.as_bytes()[31], 0x08);
        assert_eq!(
            Sha256Digest::from_hex(&DIGEST.to_uppercase()),
            Some(d),
            "case-insensitive"
        );
        assert_eq!(Sha256Digest::from_hex(&DIGEST[..62]), None);
        assert_eq!(Sha256Digest::from_hex(&format!("{DIGEST}00")), None);
        assert_eq!(Sha256Digest::from_hex(&DIGEST.replace('9', "g")), None);
        assert_eq!(Sha256Digest::from_hex(&"é".repeat(32)), None);
    }

    fn entry(path: &str, size: u64, item: &str) -> ManifestEntry {
        ManifestEntry {
            path: EntryPath::new(path).expect("valid path"),
            size,
            sha256: Sha256Digest::from_hex(DIGEST).expect("valid"),
            item: ItemId::new(item).expect("valid id"),
            encrypted: false,
        }
    }

    const LIMITS: PackageLimits = PackageLimits {
        max_entries: 3,
        max_entry_size: 100,
        max_total_size: 150,
    };

    fn manifest(entries: Vec<ManifestEntry>) -> PackageManifest {
        PackageManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            items: vec![ItemId::new("docs").expect("valid id")],
            entries,
        }
    }

    fn path(p: &str) -> EntryPath {
        EntryPath::new(p).expect("valid path")
    }

    #[test]
    fn valid_manifest_has_no_problems() {
        let m = manifest(vec![
            entry("data/a", 100, "docs"),
            entry("data/b", 50, "docs"),
        ]);
        assert_eq!(m.problems(&LIMITS), []);
    }

    #[test]
    fn unknown_format_stops_further_checks() {
        let mut m = manifest(vec![entry("a", 1000, "nope")]);
        m.format_version = 2;
        assert_eq!(
            m.problems(&LIMITS),
            [ManifestProblem::UnsupportedFormatVersion(2)]
        );
    }

    #[test]
    fn limits_duplicates_and_references_are_checked() {
        let m = manifest(vec![
            entry("data/Report.xlsx", 101, "docs"),
            entry("data/report.XLSX", 10, "docs"),
            entry("data/c", 10, "other"),
            entry("data/d", 10, "docs"),
        ]);
        assert_eq!(
            m.problems(&LIMITS),
            [
                ManifestProblem::TooManyEntries(4),
                ManifestProblem::EntryTooLarge(path("data/Report.xlsx")),
                ManifestProblem::DuplicatePath(path("data/report.XLSX")),
                ManifestProblem::UnknownItem(path("data/c")),
            ]
        );
    }

    #[test]
    fn file_used_as_directory_is_a_conflict() {
        for (file, nested) in [
            ("data/a", "data/a/b"),
            ("DATA/A", "data/a/b/c"),
            ("data/a", "Data/A/b"),
        ] {
            let m = manifest(vec![entry(file, 1, "docs"), entry(nested, 1, "docs")]);
            assert_eq!(
                m.problems(&LIMITS),
                [ManifestProblem::PathConflict(path(nested))],
                "{file} + {nested}"
            );
        }
        let siblings = manifest(vec![
            entry("data/a", 1, "docs"),
            entry("data/ab", 1, "docs"),
        ]);
        assert_eq!(siblings.problems(&LIMITS), []);
    }

    #[test]
    fn total_size_is_checked_without_overflow() {
        let over = manifest(vec![entry("a", 100, "docs"), entry("b", 51, "docs")]);
        assert_eq!(over.problems(&LIMITS), [ManifestProblem::TotalTooLarge]);

        let huge = PackageLimits {
            max_entries: 3,
            max_entry_size: u64::MAX,
            max_total_size: u64::MAX,
        };
        let wraps = manifest(vec![entry("a", u64::MAX, "docs"), entry("b", 2, "docs")]);
        assert_eq!(wraps.problems(&huge), [ManifestProblem::TotalTooLarge]);
    }
}
