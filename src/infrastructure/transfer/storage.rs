//! Transfer to a storage folder: an external SSD, a USB drive, a network drive, or a NAS
//! share (`SPEC.md` §10). Copies a package's entries from its folder to a target folder,
//! checks each copied part with SHA-256, and resumes an interrupted transfer.
//!
//! The target folder is the checkpoint: a part already there with the right size and
//! hash is kept; any other part is written again. Each part is written to a staging
//! folder inside the target, checked by reading it back, then renamed into place, so
//! a part at its final path is always complete. Pause is cancel, then a later run.
//! Nothing is written under the source folder (`SECURITY.md` §7.1).

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::domain::entities::package_manifest::{EntryPath, ManifestEntry, Sha256Digest};

/// The folder inside the target where parts are written before they are checked. A
/// package entry may not start with it.
pub const STAGING_DIR: &str = ".migratex-staging";
/// How many times a part is written before a failed check stops the transfer.
pub const MAX_ATTEMPTS: u32 = 3;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug)]
pub enum TransferError {
    Io(io::Error),
    /// The target is the source folder, or one folder is inside the other.
    Overlap,
    /// The entry's path starts with [`STAGING_DIR`].
    ReservedPath(EntryPath),
    /// Two entries name the same file, ignoring case; the second would replace the first.
    DuplicatePath(EntryPath),
    MissingPart(EntryPath),
    /// A link, folder, or other non-file where a part is read or written; links are
    /// never followed (`SECURITY.md` §8.3, §12).
    UnexpectedFile(EntryPath),
    /// The source part's size differs from the manifest: it changed after packaging.
    SourceSize(EntryPath),
    /// The copied part failed its SHA-256 check on every attempt.
    VerificationFailed {
        path: EntryPath,
        attempts: u32,
    },
    Cancelled,
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the transfer could not read or write a file: {e}"),
            Self::Overlap => f.write_str("the target folder overlaps the package folder"),
            Self::ReservedPath(p) => write!(f, "{} uses a reserved folder name", p.as_str()),
            Self::DuplicatePath(p) => write!(f, "{} is listed twice", p.as_str()),
            Self::MissingPart(p) => write!(f, "{} is missing from the package", p.as_str()),
            Self::UnexpectedFile(p) => write!(f, "{} is not a plain file", p.as_str()),
            Self::SourceSize(p) => write!(f, "{} changed after it was packaged", p.as_str()),
            Self::VerificationFailed { path, attempts } => write!(
                f,
                "{} failed its integrity check {attempts} times",
                path.as_str()
            ),
            Self::Cancelled => f.write_str("the transfer was cancelled"),
        }
    }
}

impl std::error::Error for TransferError {}

impl From<io::Error> for TransferError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferOutcome {
    pub copied: Vec<EntryPath>,
    /// Parts already at the target with the right size and hash, from an earlier run.
    pub already_present: Vec<EntryPath>,
}

/// Copy `entries` from the package folder `source` to the folder `target`, creating it
/// if needed. `cancel` is checked between chunks; `progress` gets the bytes done.
pub fn copy_to_storage(
    source: &Path,
    target: &Path,
    entries: &[ManifestEntry],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<TransferOutcome, TransferError> {
    // Windows folders ignore case, so names are compared folded, as the manifest does.
    let mut seen = HashSet::new();
    for entry in entries {
        let first = entry.path.as_str().split('/').next().unwrap_or_default();
        if first.eq_ignore_ascii_case(STAGING_DIR) {
            return Err(TransferError::ReservedPath(entry.path.clone()));
        }
        if !seen.insert(entry.path.as_str().to_lowercase()) {
            return Err(TransferError::DuplicatePath(entry.path.clone()));
        }
    }
    // Compared before the target is created, so a refused target leaves no folder
    // under the source.
    let (source, target) = (source.canonicalize()?, resolved(target)?);
    if source.starts_with(&target) || target.starts_with(&source) {
        return Err(TransferError::Overlap);
    }
    fs::create_dir_all(&target)?;
    let total = entries.iter().fold(0u64, |t, e| t.saturating_add(e.size));
    let staging = target.join(STAGING_DIR);
    let mut done = 0u64;
    let mut outcome = TransferOutcome::default();
    for (index, entry) in entries.iter().enumerate() {
        let from = joined(&source, &entry.path);
        let to = joined(&target, &entry.path);
        // Folders are checked first: a junction above a part would make a file outside
        // the target look already copied.
        if let Some(parent) = to.parent() {
            plain_dirs(parent, &target, &entry.path, Create::Yes)?;
        }
        if let Some(parent) = from.parent() {
            plain_dirs(parent, &source, &entry.path, Create::No)?;
        }
        if is_verified(&to, entry)? {
            done = done.saturating_add(entry.size);
            progress(Progress { done, total });
            outcome.already_present.push(entry.path.clone());
            continue;
        }
        match fs::symlink_metadata(&from) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => return Err(TransferError::UnexpectedFile(entry.path.clone())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(TransferError::MissingPart(entry.path.clone()));
            }
            Err(e) => return Err(e.into()),
        }
        plain_dirs(&staging, &target, &entry.path, Create::Yes)?;
        let temp = staging.join(format!("{index}.part"));
        let mut attempts = 0;
        loop {
            attempts += 1;
            let written = write_part(&from, &temp, entry, cancel, &mut |n| {
                progress(Progress {
                    done: done.saturating_add(n),
                    total,
                });
            });
            let written = match written {
                Ok(w) => w,
                Err(e) => {
                    let _ = fs::remove_file(&temp);
                    return Err(e);
                }
            };
            if written == entry.sha256 {
                break;
            }
            if attempts == MAX_ATTEMPTS {
                let _ = fs::remove_file(&temp);
                let _ = fs::remove_dir(&staging);
                return Err(TransferError::VerificationFailed {
                    path: entry.path.clone(),
                    attempts,
                });
            }
        }
        fs::rename(&temp, &to)?;
        done = done.saturating_add(entry.size);
        outcome.copied.push(entry.path.clone());
    }
    let _ = fs::remove_dir(&staging);
    Ok(outcome)
}

/// `path` made absolute with links resolved, for a folder that may not exist yet: its
/// nearest existing ancestor is resolved and the missing names are added back.
fn resolved(path: &Path) -> io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        match existing.canonicalize() {
            Ok(mut out) => {
                out.extend(missing.iter().rev());
                return Ok(out);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let name = existing.file_name().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "target folder has no name")
                })?;
                missing.push(name);
                existing = existing.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    }
}

/// `base` joined with the entry path one component at a time. `EntryPath` has no `..`,
/// no root, and no drive, so the result stays inside `base`.
fn joined(base: &Path, path: &EntryPath) -> PathBuf {
    let mut out = base.to_path_buf();
    out.extend(path.as_str().split('/'));
    out
}

/// Whether `to` is already the entry: a plain file of the right size and hash. A link
/// or folder there is refused, never followed.
fn is_verified(to: &Path, entry: &ManifestEntry) -> Result<bool, TransferError> {
    match fs::symlink_metadata(to) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
        Ok(meta) if !meta.is_file() => Err(TransferError::UnexpectedFile(entry.path.clone())),
        Ok(meta) if meta.len() != entry.size => Ok(false),
        Ok(_) => Ok(hash_file(to)? == entry.sha256),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Create {
    Yes,
    No,
}

/// Check `dir` and its parents below `root` are plain folders, refusing any link or
/// junction, so no read or write leaves `root`. Missing folders are created, or, for
/// the source, reported as a missing part.
fn plain_dirs(
    dir: &Path,
    root: &Path,
    path: &EntryPath,
    create: Create,
) -> Result<(), TransferError> {
    let below = dir.strip_prefix(root).map_err(|_| TransferError::Overlap)?;
    let mut current = root.to_path_buf();
    for component in below.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            // `is_dir` is false for a link or junction: `symlink_metadata` does not follow it.
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(TransferError::UnexpectedFile(path.clone())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => match create {
                Create::Yes => fs::create_dir(&current)?,
                Create::No => return Err(TransferError::MissingPart(path.clone())),
            },
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Copy the source part to `temp` in chunks, reading at most one byte more than the
/// manifest size, so a growing source cannot fill the disk; then hash what was
/// written by reading it back.
fn write_part(
    from: &Path,
    temp: &Path,
    entry: &ManifestEntry,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<Sha256Digest, TransferError> {
    let mut input = File::open(from)?.take(entry.size.saturating_add(1));
    let mut output = File::create(temp)?;
    let mut buf = vec![0u8; CHUNK];
    let mut copied = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(TransferError::Cancelled);
        }
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        copied += n as u64;
        output.write_all(&buf[..n])?;
        progress(copied);
    }
    if copied != entry.size {
        return Err(TransferError::SourceSize(entry.path.clone()));
    }
    output.sync_all()?;
    drop(output);
    Ok(hash_file(temp)?)
}

fn hash_file(path: &Path) -> io::Result<Sha256Digest> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(Sha256Digest::from_bytes(hasher.finalize().into()));
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::entities::migration_item::ItemId;

    fn sha(bytes: &[u8]) -> Sha256Digest {
        Sha256Digest::from_bytes(Sha256::digest(bytes).into())
    }

    fn entry(path: &str, bytes: &[u8]) -> ManifestEntry {
        ManifestEntry {
            path: EntryPath::new(path).expect("path"),
            size: bytes.len() as u64,
            sha256: sha(bytes),
            item: ItemId::new("var:x").expect("id"),
            encrypted: false,
        }
    }

    const PARTS: [(&str, &[u8]); 3] = [
        ("manifest.json", b"{}"),
        ("environments/0.json", b"{\"name\":\"EDITOR\"}"),
        ("environments/1.json", b"{\"name\":\"TOOLS\"}"),
    ];

    /// A package folder holding `PARTS`, and their manifest entries.
    fn package() -> (tempfile::TempDir, Vec<ManifestEntry>) {
        let dir = tempfile::tempdir().expect("temp dir");
        for (path, bytes) in PARTS {
            let file = joined(dir.path(), &EntryPath::new(path).expect("path"));
            fs::create_dir_all(file.parent().expect("parent")).expect("dir");
            fs::write(file, bytes).expect("write");
        }
        let entries = PARTS.iter().map(|(p, b)| entry(p, b)).collect();
        (dir, entries)
    }

    /// Every file under `dir`, by relative path, with its bytes.
    fn contents(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for item in fs::read_dir(dir).expect("read dir") {
                let path = item.expect("item").path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let rel = path.strip_prefix(root).expect("below").to_path_buf();
                    out.insert(rel, fs::read(&path).expect("read"));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(dir, dir, &mut out);
        out
    }

    fn copy(
        source: &Path,
        target: &Path,
        entries: &[ManifestEntry],
    ) -> Result<TransferOutcome, TransferError> {
        copy_to_storage(
            source,
            target,
            entries,
            &AtomicBool::new(false),
            &mut |_| {},
        )
    }

    #[test]
    fn a_package_is_copied_and_the_source_is_unchanged() {
        let (source, entries) = package();
        let before = contents(source.path());
        let target = tempfile::tempdir().expect("temp dir");
        let mut seen = Vec::new();
        let outcome = copy_to_storage(
            source.path(),
            &target.path().join("migratex"),
            &entries,
            &AtomicBool::new(false),
            &mut |p| seen.push(p),
        )
        .expect("copied");
        assert_eq!(outcome.copied.len(), 3);
        assert_eq!(contents(&target.path().join("migratex")), before);
        assert_eq!(contents(source.path()), before);
        let total = entries.iter().map(|e| e.size).sum();
        assert_eq!(seen.last(), Some(&Progress { done: total, total }));
    }

    #[test]
    fn a_rerun_keeps_verified_parts_and_replaces_wrong_ones() {
        let (source, entries) = package();
        let target = tempfile::tempdir().expect("temp dir");
        copy(source.path(), target.path(), &entries).expect("copied");
        let wrong = target.path().join("environments").join("1.json");
        fs::write(&wrong, b"{\"name\":\"XXXXX\"}").expect("write");
        let outcome = copy(source.path(), target.path(), &entries).expect("copied");
        assert_eq!(outcome.copied, [entries[2].path.clone()]);
        assert_eq!(outcome.already_present.len(), 2);
        assert_eq!(fs::read(wrong).expect("read"), PARTS[2].1);
    }

    #[test]
    fn a_part_failing_every_check_is_not_promoted() {
        let (source, mut entries) = package();
        entries[1].sha256 = sha(b"something else");
        let target = tempfile::tempdir().expect("temp dir");
        let result = copy(source.path(), target.path(), &entries);
        assert!(matches!(
            result,
            Err(TransferError::VerificationFailed {
                attempts: MAX_ATTEMPTS,
                ..
            })
        ));
        assert!(!target.path().join("environments").join("0.json").exists());
        assert!(!target.path().join(STAGING_DIR).exists());
    }

    #[test]
    fn a_source_of_another_size_is_refused() {
        let (source, mut entries) = package();
        entries[1].size -= 1;
        let target = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::SourceSize(p)) if p == entries[1].path
        ));
        entries[1].size += 2;
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::SourceSize(p)) if p == entries[1].path
        ));
    }

    #[test]
    fn an_oversized_source_is_read_only_one_byte_past_its_size() {
        let (source, mut entries) = package();
        entries[1].size = 1;
        let target = tempfile::tempdir().expect("temp dir");
        let mut most = 0;
        let result = copy_to_storage(
            source.path(),
            target.path(),
            &entries,
            &AtomicBool::new(false),
            &mut |p| most = most.max(p.done),
        );
        assert!(matches!(result, Err(TransferError::SourceSize(_))));
        // manifest.json (2 bytes), then at most size + 1 = 2 bytes of the 17-byte part.
        assert_eq!(most, 4);
    }

    #[test]
    fn a_missing_part_is_reported_by_path() {
        let (source, mut entries) = package();
        entries.push(entry("environments/2.json", b"x"));
        let target = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::MissingPart(p)) if p.as_str() == "environments/2.json"
        ));
        // A missing folder in the package is reported, never created in the source.
        entries.pop();
        entries.push(entry("absent/2.json", b"x"));
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::MissingPart(p)) if p.as_str() == "absent/2.json"
        ));
        assert!(!source.path().join("absent").exists());
    }

    #[test]
    fn overlapping_folders_are_refused() {
        let (source, entries) = package();
        let before = contents(source.path());
        for target in [
            source.path().to_path_buf(),
            source.path().join("out"),
            source.path().join("environments"),
        ] {
            assert!(
                matches!(
                    copy(source.path(), &target, &entries),
                    Err(TransferError::Overlap)
                ),
                "{}",
                target.display()
            );
        }
        let inner = source.path().join("environments");
        assert!(matches!(
            copy(&inner, source.path(), &entries),
            Err(TransferError::Overlap)
        ));
        assert_eq!(contents(source.path()), before);
        assert!(!source.path().join("out").exists());
    }

    #[test]
    fn the_staging_folder_name_is_reserved() {
        let (source, mut entries) = package();
        // Windows folders ignore case.
        entries.push(entry(".MIGRATEX-STAGING/0.part", b"x"));
        let target = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::ReservedPath(_))
        ));
        assert_eq!(fs::read_dir(target.path()).expect("dir").count(), 0);
    }

    #[test]
    fn a_cancelled_transfer_completes_on_the_next_run() {
        let (source, entries) = package();
        let target = tempfile::tempdir().expect("temp dir");
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            copy_to_storage(source.path(), target.path(), &entries, &cancel, &mut |_| {}),
            Err(TransferError::Cancelled)
        ));
        assert!(!target.path().join("manifest.json").exists());
        let outcome = copy(source.path(), target.path(), &entries).expect("copied");
        assert_eq!(outcome.copied.len(), 3);
        assert_eq!(contents(target.path()), contents(source.path()));
    }

    #[test]
    fn a_folder_where_a_part_goes_is_refused() {
        let (source, entries) = package();
        let target = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(target.path().join("manifest.json")).expect("dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::UnexpectedFile(p)) if p.as_str() == "manifest.json"
        ));
    }

    #[cfg(windows)]
    fn junction(link: &Path, to: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(to)
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "mklink /J failed");
    }

    /// A junction in the target is never written through, nor trusted as holding a
    /// part, even when the folder it points to has a matching file.
    #[cfg(windows)]
    #[test]
    fn a_junction_in_the_target_is_refused() {
        let (source, entries) = package();
        let target = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("temp dir");
        fs::write(outside.path().join("0.json"), PARTS[1].1).expect("write");
        let before = contents(outside.path());
        junction(&target.path().join("environments"), outside.path());
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::UnexpectedFile(p)) if p.as_str() == "environments/0.json"
        ));
        assert_eq!(contents(outside.path()), before);
    }

    /// A junction inside the package is never read through.
    #[cfg(windows)]
    #[test]
    fn a_junction_in_the_source_is_refused() {
        let (source, entries) = package();
        let outside = tempfile::tempdir().expect("temp dir");
        let moved = source.path().join("environments");
        for (name, bytes) in [("0.json", PARTS[1].1), ("1.json", PARTS[2].1)] {
            fs::write(outside.path().join(name), bytes).expect("write");
        }
        fs::remove_dir_all(&moved).expect("remove");
        junction(&moved, outside.path());
        let target = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::UnexpectedFile(p)) if p.as_str() == "environments/0.json"
        ));
    }

    #[test]
    fn duplicate_paths_are_refused_before_writing() {
        let (source, mut entries) = package();
        let mut upper = entries[1].clone();
        upper.path = EntryPath::new("ENVIRONMENTS/0.json").expect("path");
        entries.push(upper);
        let target = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            copy(source.path(), target.path(), &entries),
            Err(TransferError::DuplicatePath(p)) if p.as_str() == "ENVIRONMENTS/0.json"
        ));
        assert_eq!(fs::read_dir(target.path()).expect("dir").count(), 0);
    }
}
