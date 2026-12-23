//! The packages already in the store: listing, checking and deleting them. Everything
//! here reads folders that anything may have changed, so nothing is trusted.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::stream::digest_of;
use super::{
    CRYPTO_METADATA_PATH, MANIFEST_CHECKSUM_NAME, MANIFEST_NAME, PackageReadError,
    PackageWriteError, TAG_LEN, check_entry_path, entry_path, new_folder, read_bounded,
    read_manifest, remove_files, static_path, write_io_error,
};
use crate::domain::entities::package_manifest::{EntryPath, PackageLimits, Sha256Digest};
use crate::infrastructure::security::package_crypto::NONCE_LEN;

const EXTENSION: &str = "mxpkg";
/// The folders MigrateX writes payloads into.
const PAYLOAD_FOLDERS: [&str; 2] = ["environments", "configurations/git"];

/// Bounds for a package found in the store. The manifest's own size is bounded before
/// it is parsed, and an entry is read whole, so one entry is held to half a GB.
pub const LIBRARY_LIMITS: PackageLimits = PackageLimits {
    max_entries: 100_000,
    max_entry_size: 512 << 20,
    max_total_size: 8 << 30,
};

/// One `.mxpkg` folder of the store.
#[derive(Clone, Debug)]
pub struct StoredPackage {
    /// The folder's name, which is what `delete_package` takes.
    pub folder: String,
    pub dir: PathBuf,
    pub modified: Option<SystemTime>,
    /// The items and their bytes, or why the manifest cannot be read.
    pub contents: Result<(usize, u64), PackageReadError>,
}

/// The package folders directly in `store`, by name. A link or junction is not one,
/// and a store that is not there holds none.
pub fn list_packages(store: &Path) -> Result<Vec<StoredPackage>, PackageReadError> {
    let entries = match fs::read_dir(store) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(super::io_error("list the package store", e)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| super::io_error("list the package store", e))?;
        let dir = entry.path();
        // `file_type` does not follow a link.
        let is_folder = entry.file_type().is_ok_and(|t| t.is_dir());
        if !is_folder || dir.extension().is_none_or(|x| x != EXTENSION) {
            continue;
        }
        let contents = read_manifest(&dir, &LIBRARY_LIMITS).map(|manifest| {
            let bytes = manifest.entries.iter().map(|e| e.size).sum();
            (manifest.items.len(), bytes)
        });
        found.push(StoredPackage {
            folder: entry.file_name().to_string_lossy().into_owned(),
            modified: entry.metadata().ok().and_then(|m| m.modified().ok()),
            contents,
            dir,
        });
    }
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(found)
}

/// Checks what can be checked without the passphrase: the manifest and its checksum,
/// every unencrypted file's hash, and every encrypted file's length. Returns how many
/// files are encrypted, whose contents this does not check.
pub fn check_stored(dir: &Path) -> Result<usize, PackageReadError> {
    let manifest = read_manifest(dir, &LIBRARY_LIMITS)?;
    let mut encrypted = 0;
    for entry in &manifest.entries {
        check_entry_path(dir, &entry.path)?;
        let overhead = if entry.encrypted {
            encrypted += 1;
            (NONCE_LEN + TAG_LEN) as u64
        } else {
            0
        };
        let wrong_size = || PackageReadError::EntrySizeMismatch(entry.path.clone());
        let stored = read_bounded(&entry_path(dir, &entry.path), entry.size + overhead)
            .map_err(|e| super::io_error("read an entry", e))?
            .ok_or_else(wrong_size)?;
        if stored.len() as u64 != entry.size + overhead {
            return Err(wrong_size());
        }
        if !entry.encrypted
            && Sha256Digest::from_bytes(Sha256::digest(&stored).into()) != entry.sha256
        {
            return Err(PackageReadError::HashMismatch(entry.path.clone()));
        }
    }
    Ok(encrypted)
}

/// Deletes the package `folder` of `store`: the files its manifest lists, or, when the
/// manifest cannot be read, the files where MigrateX writes them. Anything else stays,
/// with the folders that hold it; `false` says something did.
pub fn delete_package(store: &Path, folder: &str) -> Result<bool, PackageWriteError> {
    // One component: the name must not lead out of the store.
    if folder.contains('/') || EntryPath::new(folder).is_err() {
        return Err(PackageWriteError::UnusableName);
    }
    let dir = store.join(folder);
    if dir.extension().is_none_or(|x| x != EXTENSION) {
        return Err(PackageWriteError::UnusableName);
    }
    match fs::symlink_metadata(&dir) {
        Ok(found) if found.file_type().is_dir() => {}
        Ok(_) => return Err(PackageWriteError::NotADirectory),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(write_io_error("read the package", e)),
    }
    // The manifest first and its checksum last, as a written package is removed.
    let mut files = vec![static_path(MANIFEST_NAME)];
    files.push(static_path(CRYPTO_METADATA_PATH));
    match read_manifest(&dir, &LIBRARY_LIMITS) {
        Ok(manifest) => files.extend(manifest.entries.into_iter().map(|e| e.path)),
        Err(_) => {
            for folder in PAYLOAD_FOLDERS {
                payload_files(&dir, folder, &mut files)?;
            }
        }
    }
    files.push(static_path(MANIFEST_CHECKSUM_NAME));
    remove_files(&dir, &files)?;
    Ok(!dir.exists())
}

/// Why a package could not be copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyError {
    /// The package being copied is damaged or cannot be read.
    Source(PackageReadError),
    Target(PackageWriteError),
    /// The copy holds other bytes than the package.
    Differs(EntryPath),
    /// The folder picked is inside the package.
    Inside,
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(why) => why.fmt(f),
            Self::Target(why) => why.fmt(f),
            Self::Differs(path) => write!(f, "the copy of {} differs", path.as_str()),
            Self::Inside => f.write_str("the folder picked is inside the package"),
        }
    }
}

/// Copies the package in `from` into a new folder `<name>.mxpkg` of `into`, as it is
/// stored: encrypted files stay encrypted. The package is checked first. Only the files
/// the manifest lists are copied, the manifest last, and `verify` reads each copy back.
/// A failed copy removes what it wrote.
pub fn copy_package(
    from: &Path,
    into: &Path,
    name: &str,
    verify: bool,
) -> Result<PathBuf, CopyError> {
    check_stored(from).map_err(CopyError::Source)?;
    let manifest = read_manifest(from, &LIBRARY_LIMITS).map_err(CopyError::Source)?;
    let mut files = Vec::new();
    if manifest.entries.iter().any(|e| e.encrypted) {
        files.push(static_path(CRYPTO_METADATA_PATH));
    }
    files.extend(manifest.entries.into_iter().map(|e| e.path));
    // A folder without its manifest is no package, so a copy cut off is not one.
    files.push(static_path(MANIFEST_CHECKSUM_NAME));
    files.push(static_path(MANIFEST_NAME));

    let failed = |e| CopyError::Target(write_io_error("open the folder picked", e));
    if fs::canonicalize(into)
        .map_err(failed)?
        .starts_with(fs::canonicalize(from).map_err(failed)?)
    {
        return Err(CopyError::Inside);
    }
    let dir = new_folder(into, name).map_err(CopyError::Target)?;
    let copied = files
        .iter()
        .try_for_each(|file| copy_file(from, &dir, file, verify));
    if let Err(error) = copied {
        // The folder is this call's own; the first failure is the one to report.
        let _ = remove_files(&dir, &files);
        return Err(error);
    }
    Ok(dir)
}

fn copy_file(from: &Path, to: &Path, file: &EntryPath, verify: bool) -> Result<(), CopyError> {
    check_entry_path(from, file).map_err(CopyError::Source)?;
    let target = entry_path(to, file);
    let written = |e| CopyError::Target(write_io_error("write the copy", e));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(written)?;
    }
    let mut source = fs::File::open(entry_path(from, file))
        .map_err(|e| CopyError::Source(super::io_error("read an entry", e)))?;
    let mut copy = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(written)?;
    io::copy(&mut source, &mut copy).map_err(written)?;
    // Stored bytes are compared: the manifest lists an encrypted file by its
    // plaintext.
    if verify {
        copy.sync_all().map_err(written)?;
        let original = digest_of(&entry_path(from, file));
        let original =
            original.map_err(|e| CopyError::Source(super::io_error("read an entry", e)))?;
        if digest_of(&target).map_err(written)? != original {
            return Err(CopyError::Differs(file.clone()));
        }
    }
    Ok(())
}

/// The files under `folder` of the package, never looking behind a link.
fn payload_files(
    dir: &Path,
    folder: &str,
    files: &mut Vec<EntryPath>,
) -> Result<(), PackageWriteError> {
    let mut at = dir.to_path_buf();
    for part in folder.split('/') {
        at.push(part);
        if !fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_dir()) {
            return Ok(());
        }
    }
    let failed = |e| write_io_error("list the package folder", e);
    for entry in fs::read_dir(&at).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let Some(name) = entry.file_name().to_str().map(|n| format!("{folder}/{n}")) else {
            continue;
        };
        let kind = entry.file_type().map_err(failed)?;
        if kind.is_dir() {
            payload_files(dir, &name, files)?;
        } else if kind.is_file()
            && let Ok(path) = EntryPath::new(name)
        {
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{contents, entry, passphrase};
    use super::super::write_into_store;
    use super::*;

    fn write(store: &Path, name: &str, encrypted: bool) -> PathBuf {
        let files = vec![
            entry("environments/0.json", "var:a", b"plain", false),
            entry("environments/1.json", "var:b", b"secret", encrypted),
        ];
        let secret = passphrase("correct horse battery");
        let written = write_into_store(store, name, &contents(files), Some(&secret));
        written.expect("write").dir().to_path_buf()
    }

    fn put(path: PathBuf, bytes: &[u8]) {
        fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        fs::write(path, bytes).expect("write");
    }

    #[test]
    fn the_store_lists_its_package_folders_and_marks_the_damaged_ones() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        assert!(list_packages(&store).expect("no store").is_empty());

        write(&store, "good", false);
        fs::create_dir(store.join("half.mxpkg")).expect("folder");
        fs::create_dir(store.join("other")).expect("folder");
        put(store.join("file.mxpkg"), b"not a folder");

        let found = list_packages(&store).expect("list");
        let names: Vec<_> = found.iter().map(|p| p.folder.as_str()).collect();
        assert_eq!(names, ["good.mxpkg", "half.mxpkg"]);
        assert_eq!(found[0].contents, Ok((2, 11)));
        assert_eq!(found[1].contents, Err(PackageReadError::ManifestMissing));
    }

    #[test]
    fn a_check_without_the_passphrase_finds_changed_files() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let plain = write(&store, "plain", false);
        let sealed = write(&store, "sealed", true);
        assert_eq!(check_stored(&plain), Ok(0));
        assert_eq!(check_stored(&sealed), Ok(1));

        put(plain.join("environments/0.json"), b"PLAIN");
        assert!(matches!(
            check_stored(&plain),
            Err(PackageReadError::HashMismatch(_))
        ));
        put(sealed.join("environments/1.json"), b"short");
        assert!(matches!(
            check_stored(&sealed),
            Err(PackageReadError::EntrySizeMismatch(_))
        ));
    }

    #[test]
    fn deleting_a_package_keeps_what_migratex_did_not_write() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let whole = write(&store, "whole", true);
        let mixed = write(&store, "mixed", false);
        put(mixed.join("notes.txt"), b"mine");

        assert_eq!(delete_package(&store, "whole.mxpkg"), Ok(true));
        assert!(!whole.exists());
        assert_eq!(delete_package(&store, "mixed.mxpkg"), Ok(false));
        assert!(mixed.join("notes.txt").exists());
        assert!(!mixed.join("environments").exists());
    }

    /// A write cut off before the manifest leaves payloads, which may be secrets.
    #[test]
    fn a_half_written_package_can_be_deleted() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let half = store.join("half.mxpkg");
        put(half.join("environments/0.json"), b"sealed bytes");
        put(half.join("configurations/git/user/.gitconfig"), b"[user]");
        put(half.join("metadata/crypto.json"), b"{}");

        assert_eq!(delete_package(&store, "half.mxpkg"), Ok(true));
        assert!(!half.exists());
    }

    #[test]
    fn deleting_never_leaves_the_store() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        fs::create_dir(&store).expect("store");
        let outside = temp.path().join("outside.mxpkg");
        put(outside.join("environments/0.json"), b"kept");
        put(store.join("plain/environments/0.json"), b"kept");

        for name in ["../outside.mxpkg", "..", "", "plain", "a/b.mxpkg"] {
            assert_eq!(
                delete_package(&store, name),
                Err(PackageWriteError::UnusableName),
                "{name}"
            );
        }
        assert!(outside.join("environments/0.json").exists());
        assert!(store.join("plain/environments/0.json").exists());
    }

    /// Encrypted files are copied as they are stored, so the copy opens with the same
    /// passphrase; a second copy takes a new folder.
    #[test]
    fn a_package_is_copied_as_it_is_stored() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let sealed = write(&store, "sealed", true);
        put(sealed.join("notes.txt"), b"mine");
        let drive = temp.path().join("drive");
        fs::create_dir(&drive).expect("drive");

        let first = copy_package(&sealed, &drive, "sealed", true).expect("copy");
        let second = copy_package(&sealed, &drive, "sealed", false).expect("copy");
        assert_eq!(first, drive.join("sealed.mxpkg"));
        assert_eq!(second, drive.join("sealed (2).mxpkg"));
        let secret = passphrase("correct horse battery");
        let limits = super::super::tests::limits();
        assert_eq!(
            super::super::read_package(&first, &limits, Some(&secret)),
            super::super::read_package(&sealed, &limits, Some(&secret))
        );
        assert!(!first.join("notes.txt").exists(), "not part of the package");
    }

    #[test]
    fn a_damaged_package_or_a_folder_inside_it_is_not_copied_to() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let good = write(&store, "good", false);
        assert_eq!(
            copy_package(&good, &good.join("environments"), "good", true),
            Err(CopyError::Inside)
        );

        put(good.join("environments/0.json"), b"PLAIN");
        let drive = temp.path().join("drive");
        fs::create_dir(&drive).expect("drive");
        assert!(matches!(
            copy_package(&good, &drive, "good", true),
            Err(CopyError::Source(PackageReadError::HashMismatch(_)))
        ));
        assert!(fs::read_dir(&drive).expect("drive").next().is_none());
    }

    /// A junction is neither listed nor deleted through, as the package or inside it.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_never_followed() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let outside = temp.path().join("outside");
        put(outside.join("0.json"), b"kept");
        fs::create_dir_all(store.join("half.mxpkg")).expect("store");
        let junction = |link: PathBuf| {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(&outside)
                .output()
                .expect("cmd runs");
            assert!(made.status.success(), "mklink /J failed");
        };
        junction(store.join("link.mxpkg"));
        junction(store.join("half.mxpkg").join("environments"));

        let found = list_packages(&store).expect("list");
        let names: Vec<_> = found.iter().map(|p| p.folder.as_str()).collect();
        assert_eq!(names, ["half.mxpkg"]);
        assert_eq!(
            delete_package(&store, "link.mxpkg"),
            Err(PackageWriteError::NotADirectory)
        );
        assert_eq!(delete_package(&store, "half.mxpkg"), Ok(false));
        assert!(outside.join("0.json").exists());
    }
}
