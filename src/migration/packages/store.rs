//! Write a package to a directory and read it back as untrusted input
//! (`SPEC.md` §9, `SECURITY.md` §8; roadmap item 9).
//!
//! A package is a directory holding `manifest.json`, its SHA-256 in `manifest.sha256`,
//! the entry payloads at their manifest paths, and, when any entry is encrypted,
//! `metadata/crypto.json` with the package's salt. Writing only ever fills an empty
//! directory and never overwrites a file: [`write_package`] takes the directory from the
//! caller, and [`write_into_store`] creates a new one in the store the caller names. The
//! manifest is written last, so an interrupted write leaves no readable package.
//!
//! Reading treats everything as untrusted. The manifest is checked against its checksum
//! file and size-limited before parsing,
//! parsed strictly (no unknown fields), and must pass [`PackageManifest::problems`]
//! before any payload is opened. Entry files must be regular files under the package
//! directory with no symbolic link on the way, are read within the caller's limits, and
//! their SHA-256 must match the manifest. Argon2id and AES-GCM settings come from this
//! build's format version, never from the package, so an untrusted file cannot choose a
//! memory cost. Encrypted entries carry their nonce before the ciphertext and are
//! authenticated together with their path, so a moved or changed entry does not open.
//!
//! A matching hash shows the content matches the manifest; it does not show the package
//! is safe (`SECURITY.md` §8.2). Restore still requires explicit user approval.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{PackageContents, PackageFile};

pub mod library;
// The receive listener and the transfer step use it in later slices.
#[cfg_attr(not(test), expect(dead_code, reason = "the LAN transfer uses it next"))]
pub mod stream;
use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::package_manifest::{
    EntryPath, ManifestEntry, ManifestProblem, PackageLimits, PackageManifest, Sha256Digest,
};
use crate::infrastructure::security::package_crypto::{
    CryptoError, NONCE_LEN, OpeningKey, Passphrase, SALT_LEN, SealingKey,
};

/// The manifest is structural data, never a place for payloads. Refuse anything larger
/// before parsing it.
pub const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
/// `metadata/crypto.json`: one salt and a format number.
const MAX_CRYPTO_METADATA_BYTES: u64 = 4096;
/// The version of `metadata/crypto.json`.
const CRYPTO_METADATA_VERSION: u32 = 1;
const MANIFEST_NAME: &str = "manifest.json";
/// The manifest's own SHA-256, so a changed manifest is caught before it is parsed.
const MANIFEST_CHECKSUM_NAME: &str = "manifest.sha256";
/// A checksum file holds one digest and some room for its line ending.
const MAX_MANIFEST_CHECKSUM_BYTES: u64 = 128;
const CRYPTO_METADATA_PATH: &str = "metadata/crypto.json";
/// AES-GCM adds a 16-byte authentication tag.
const TAG_LEN: usize = 16;

/// Why a package could not be written. Never carries a passphrase, key, or payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageWriteError {
    /// A filesystem operation failed; the action names which one.
    Io {
        action: &'static str,
        kind: io::ErrorKind,
    },
    /// The target exists and is not a directory.
    NotADirectory,
    /// The target directory already holds something: a package never overwrites.
    NotEmpty,
    /// The contents hold encrypted entries and no passphrase was given.
    PassphraseRequired,
    /// The package's name cannot be a folder name on Windows.
    UnusableName,
    /// The package store already holds this name and every numbered variant.
    NameTaken,
    /// The folder no longer holds the package that was written, so nothing in it is
    /// removed.
    NotTheWrittenPackage,
    /// The in-memory manifest disagrees with its payload files.
    ContentsMismatch(&'static str),
    Crypto(CryptoError),
}

impl fmt::Display for PackageWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { action, kind } => write!(f, "could not {action}: {kind}"),
            Self::NotADirectory => f.write_str("the package location is not a directory"),
            Self::NotEmpty => f.write_str("the package folder must be empty"),
            Self::PassphraseRequired => {
                f.write_str("a passphrase is required to seal this package")
            }
            Self::UnusableName => f.write_str("Windows cannot use this package name"),
            Self::NameTaken => f.write_str("the package store has too many of this name"),
            Self::NotTheWrittenPackage => {
                f.write_str("the folder no longer holds the package that was written")
            }
            Self::ContentsMismatch(detail) => {
                write!(f, "the package contents are inconsistent: {detail}")
            }
            Self::Crypto(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PackageWriteError {}

/// Why a package could not be read. Carries paths and conditions only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageReadError {
    Io {
        action: &'static str,
        kind: io::ErrorKind,
    },
    /// The package location is not a directory.
    NotADirectory,
    /// `manifest.json` is missing.
    ManifestMissing,
    /// `manifest.sha256` is missing.
    ManifestChecksumMissing,
    ManifestChecksumTooLarge,
    /// The checksum file does not hold one SHA-256 digest in lower-case hex.
    MalformedManifestChecksum(&'static str),
    /// The manifest bytes do not hash to their checksum file.
    ManifestChecksumMismatch,
    ManifestTooLarge(u64),
    /// The manifest is not the shape this format version defines.
    MalformedManifest(&'static str),
    /// The manifest parsed but failed its structural checks.
    Problems(Vec<ManifestProblem>),
    /// A symbolic link on the way to an entry, or an entry that is not a regular file.
    UnsafeEntry(EntryPath),
    EntryMissing(EntryPath),
    /// The stored file does not have the length its manifest entry implies.
    EntrySizeMismatch(EntryPath),
    HashMismatch(EntryPath),
    /// An entry is encrypted and no passphrase was given.
    PassphraseRequired,
    CryptoMetadataMissing,
    CryptoMetadataTooLarge,
    UnsupportedCryptoMetadata(u32),
    MalformedCryptoMetadata(&'static str),
    Crypto(CryptoError),
    /// Why a package's stream could not be made or unpacked (`stream`).
    Stream(&'static str),
}

impl fmt::Display for PackageReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { action, kind } => write!(f, "could not {action}: {kind}"),
            Self::NotADirectory => f.write_str("the package location is not a directory"),
            Self::ManifestMissing => f.write_str("the package has no manifest"),
            Self::ManifestChecksumMissing => {
                f.write_str("the package manifest has no checksum file")
            }
            Self::ManifestChecksumTooLarge => {
                f.write_str("the package's manifest checksum file is too large")
            }
            Self::MalformedManifestChecksum(detail) => {
                write!(f, "the manifest checksum is malformed: {detail}")
            }
            Self::ManifestChecksumMismatch => {
                f.write_str("the manifest does not match its checksum")
            }
            Self::ManifestTooLarge(bytes) => {
                write!(f, "the manifest is {bytes} bytes, beyond the allowed size")
            }
            Self::MalformedManifest(detail) => write!(f, "the manifest is malformed: {detail}"),
            Self::Problems(problems) => {
                write!(
                    f,
                    "the package has {} structural problem(s)",
                    problems.len()
                )
            }
            Self::UnsafeEntry(path) => {
                write!(
                    f,
                    "the entry {} is a link or not a regular file",
                    path.as_str()
                )
            }
            Self::EntryMissing(path) => write!(f, "the entry {} is missing", path.as_str()),
            Self::EntrySizeMismatch(path) => {
                write!(
                    f,
                    "the entry {} does not have its declared size",
                    path.as_str()
                )
            }
            Self::HashMismatch(path) => {
                write!(f, "the entry {} does not match its digest", path.as_str())
            }
            Self::PassphraseRequired => {
                f.write_str("this package is encrypted and needs its passphrase")
            }
            Self::CryptoMetadataMissing => {
                f.write_str("the package is encrypted but its salt is missing")
            }
            Self::CryptoMetadataTooLarge => f.write_str("the package's salt file is too large"),
            Self::UnsupportedCryptoMetadata(version) => {
                write!(
                    f,
                    "the package's salt file has unsupported version {version}"
                )
            }
            Self::MalformedCryptoMetadata(detail) => {
                write!(f, "the package's salt file is malformed: {detail}")
            }
            Self::Crypto(error) => write!(f, "{error}"),
            Self::Stream(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for PackageReadError {}

/// Write `contents` into `dir`, which must not exist or must be empty.
///
/// Sensitive entries are sealed with one [`SealingKey`] for the package; every other
/// entry is written as it appears in the manifest. The package's salt goes to
/// `metadata/crypto.json`, and `manifest.json` is written last.
pub fn write_package(
    dir: &Path,
    contents: &PackageContents,
    passphrase: Option<&Passphrase>,
) -> Result<(), PackageWriteError> {
    check_contents(contents)?;
    let encrypted = contents
        .manifest
        .entries
        .iter()
        .filter(|e| e.encrypted)
        .count();
    if encrypted > 0 && passphrase.is_none() {
        return Err(PackageWriteError::PassphraseRequired);
    }
    prepare_directory(dir)?;

    let mut sealing = match (encrypted > 0, passphrase) {
        (true, Some(passphrase)) => {
            Some(SealingKey::for_new_package(passphrase).map_err(PackageWriteError::Crypto)?)
        }
        _ => None,
    };

    for (entry, file) in contents.manifest.entries.iter().zip(&contents.files) {
        let target = entry_path(dir, &entry.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| write_io_error("create the entry's folder", e))?;
        }
        let bytes = match (&mut sealing, entry.encrypted) {
            (Some(key), true) => {
                let sealed = key
                    .seal(entry.path.as_str(), &file.bytes)
                    .map_err(PackageWriteError::Crypto)?;
                let mut bytes = Vec::with_capacity(NONCE_LEN + sealed.ciphertext.len());
                bytes.extend_from_slice(&sealed.nonce);
                bytes.extend_from_slice(&sealed.ciphertext);
                bytes
            }
            _ => file.bytes.clone(),
        };
        write_new(&target, "write an entry", &bytes)?;
    }

    if let Some(key) = sealing {
        let metadata = json!({
            "format_version": CRYPTO_METADATA_VERSION,
            "salt": hex(&key.salt()),
        });
        let target = entry_path(dir, &metadata_path());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| write_io_error("create the metadata folder", e))?;
        }
        write_new(
            &target,
            "write the package salt",
            metadata.to_string().as_bytes(),
        )?;
    }

    // The manifest and its checksum go last, checksum first, so a package whose
    // manifest exists is never accepted as complete without matching bytes.
    let manifest = encode_manifest(&contents.manifest);
    write_new(
        &dir.join(MANIFEST_CHECKSUM_NAME),
        "write the manifest checksum",
        manifest_checksum(manifest.as_bytes()).as_bytes(),
    )?;
    write_new(
        &dir.join(MANIFEST_NAME),
        "write the manifest",
        manifest.as_bytes(),
    )
}

/// How many numbered folders are tried for one package name.
const MAX_SAME_NAME: u32 = 1000;

/// A package this process wrote, and what it may remove again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenPackage {
    dir: PathBuf,
    /// The files written, relative to `dir`, in the order they are removed: the manifest
    /// first, so a half-removed folder is no package, and its checksum last, so a removal
    /// that failed part way can be tried again.
    files: Vec<EntryPath>,
    /// What `manifest.sha256` held: another package in the folder has another.
    checksum: String,
}

impl WrittenPackage {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Removes the files that were written, then the folders left empty (Q-023).
    /// Anything else in the folder stays, and so does the folder that holds it. A folder
    /// already gone is removed.
    pub fn remove(&self) -> Result<(), PackageWriteError> {
        match fs::symlink_metadata(&self.dir) {
            Ok(found) if found.file_type().is_dir() => {}
            // A link would lead the removal elsewhere.
            Ok(_) => return Err(PackageWriteError::NotTheWrittenPackage),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(write_io_error("read the written package", e)),
        }
        let path = self.dir.join(MANIFEST_CHECKSUM_NAME);
        let checksum = match read_bounded(&path, MAX_MANIFEST_CHECKSUM_BYTES) {
            Ok(checksum) => checksum,
            // The checksum goes last: with nothing listed left, the removal is done.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let left = self.files.iter().any(|f| entry_path(&self.dir, f).exists());
                return match left {
                    false => Ok(()),
                    true => Err(PackageWriteError::NotTheWrittenPackage),
                };
            }
            Err(e) => return Err(write_io_error("read the written package", e)),
        };
        if checksum.as_deref() != Some(self.checksum.as_bytes()) {
            return Err(PackageWriteError::NotTheWrittenPackage);
        }
        remove_files(&self.dir, &self.files)
    }
}

/// Writes `contents` into a new folder `<name>.mxpkg` of `store`, adding a number when
/// the name is taken (Q-023). It never writes into a folder that exists, and a failed
/// write leaves no folder.
pub fn write_into_store(
    store: &Path,
    name: &str,
    contents: &PackageContents,
    passphrase: Option<&Passphrase>,
) -> Result<WrittenPackage, PackageWriteError> {
    // The name is typed by the user: one component, and not a device name.
    if name.contains('/') || EntryPath::new(name).is_err() {
        return Err(PackageWriteError::UnusableName);
    }
    fs::create_dir_all(store).map_err(|e| write_io_error("create the package store", e))?;
    let dir = new_folder(store, name)?;

    let manifest = encode_manifest(&contents.manifest);
    let mut files = vec![static_path(MANIFEST_NAME)];
    if contents.manifest.entries.iter().any(|e| e.encrypted) {
        files.push(metadata_path());
    }
    files.extend(contents.manifest.entries.iter().map(|e| e.path.clone()));
    files.push(static_path(MANIFEST_CHECKSUM_NAME));

    if let Err(error) = write_package(&dir, contents, passphrase) {
        // The folder is this call's own; the first failure is the one to report.
        let _ = remove_files(&dir, &files);
        return Err(error);
    }
    Ok(WrittenPackage {
        dir,
        files,
        checksum: manifest_checksum(manifest.as_bytes()),
    })
}

/// The folders tried for one package name, with the extension `kind`.
fn numbered<'a>(
    store: &'a Path,
    name: &'a str,
    kind: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    (1..=MAX_SAME_NAME).map(move |number| {
        let suffix = match number {
            1 => String::new(),
            n => format!(" ({n})"),
        };
        store.join(format!("{name}{suffix}.{kind}"))
    })
}

/// Creates the first free folder for `name`. `create_dir` fails on anything already
/// there, so the folder is new.
fn new_folder(store: &Path, name: &str) -> Result<PathBuf, PackageWriteError> {
    for dir in numbered(store, name, "mxpkg") {
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(write_io_error("create the package folder", e)),
        }
    }
    Err(PackageWriteError::NameTaken)
}

/// Removes `files` under `dir`, never through a link, then the folders left empty.
fn remove_files(dir: &Path, files: &[EntryPath]) -> Result<(), PackageWriteError> {
    let mut folders = vec![dir.to_path_buf()];
    for file in files {
        let mut folder = dir.to_path_buf();
        let parts: Vec<&str> = file.as_str().split('/').collect();
        let (name, parents) = parts.split_last().expect("an entry path has a name");
        let mut real = true;
        for part in parents {
            folder.push(part);
            // A link put where the folder was would lead the removal elsewhere.
            real &= fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_dir());
            if real && !folders.contains(&folder) {
                folders.push(folder.clone());
            }
        }
        if !real {
            continue;
        }
        match fs::remove_file(folder.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(write_io_error("remove a package file", e)),
        }
    }
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for folder in folders {
        // Fails on a folder that still holds something, which is what keeps it.
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

fn static_path(path: &str) -> EntryPath {
    EntryPath::new(path).expect("static path")
}

/// Read the package in `dir`, verifying it before returning anything.
///
/// `limits` bounds entry count, entry size, and total size; `passphrase` is required
/// only when the manifest marks an entry encrypted. The returned files hold plaintext.
pub fn read_package(
    dir: &Path,
    limits: &PackageLimits,
    passphrase: Option<&Passphrase>,
) -> Result<PackageContents, PackageReadError> {
    let kind = fs::symlink_metadata(dir)
        .map_err(|e| io_error("read the package location", e))?
        .file_type();
    if !kind.is_dir() {
        return Err(PackageReadError::NotADirectory);
    }

    let (manifest, _) = read_manifest(dir, limits)?;

    let mut opening = None;
    if manifest.entries.iter().any(|e| e.encrypted) {
        let salt = read_salt(dir)?;
        let passphrase = passphrase.ok_or(PackageReadError::PassphraseRequired)?;
        opening = Some(OpeningKey::derive(passphrase, &salt).map_err(PackageReadError::Crypto)?);
    }
    let mut files = Vec::with_capacity(manifest.entries.len());
    for entry in &manifest.entries {
        let path = entry_path(dir, &entry.path);
        check_entry_path(dir, &entry.path)?;
        // An encrypted entry stores the nonce and tag on top of the declared plaintext.
        let overhead = if entry.encrypted {
            (NONCE_LEN + TAG_LEN) as u64
        } else {
            0
        };
        let cap = limits.max_entry_size.saturating_add(overhead);
        let stored = read_bounded(&path, cap)
            .map_err(|e| io_error("read an entry", e))?
            .ok_or_else(|| PackageReadError::EntrySizeMismatch(entry.path.clone()))?;

        let plaintext = if entry.encrypted {
            let key = opening.as_ref().expect("opening key");
            let (nonce, ciphertext) = stored
                .split_at_checked(NONCE_LEN)
                .ok_or(PackageReadError::EntrySizeMismatch(entry.path.clone()))?;
            let sealed = crate::infrastructure::security::package_crypto::Sealed {
                nonce: nonce.try_into().expect("NONCE_LEN bytes"),
                ciphertext: ciphertext.to_vec(),
            };
            key.open(entry.path.as_str(), &sealed)
                .map_err(PackageReadError::Crypto)?
                .to_vec()
        } else {
            stored
        };

        if plaintext.len() as u64 != entry.size {
            return Err(PackageReadError::EntrySizeMismatch(entry.path.clone()));
        }
        if Sha256Digest::from_bytes(Sha256::digest(&plaintext).into()) != entry.sha256 {
            return Err(PackageReadError::HashMismatch(entry.path.clone()));
        }
        files.push(PackageFile {
            path: entry.path.clone(),
            bytes: plaintext,
        });
    }

    Ok(PackageContents { manifest, files })
}

/// The manifest of the package in `dir`, checked against its checksum and `limits`,
/// with its bytes.
fn read_manifest(
    dir: &Path,
    limits: &PackageLimits,
) -> Result<(PackageManifest, Vec<u8>), PackageReadError> {
    let manifest_path = dir.join(MANIFEST_NAME);
    let file_type = fs::symlink_metadata(&manifest_path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => PackageReadError::ManifestMissing,
            kind => io_error("read the manifest", io::Error::from(kind)),
        })?
        .file_type();
    if !file_type.is_file() {
        return Err(PackageReadError::ManifestMissing);
    }
    let bytes = read_bounded(&manifest_path, MAX_MANIFEST_BYTES)
        .map_err(|e| io_error("read the manifest", e))?
        .ok_or(PackageReadError::ManifestTooLarge(MAX_MANIFEST_BYTES))?;
    verify_manifest_checksum(dir, &bytes)?;
    let manifest = decode_manifest(&bytes)?;
    let problems = manifest.problems(limits);
    if !problems.is_empty() {
        return Err(PackageReadError::Problems(problems));
    }
    Ok((manifest, bytes))
}

/// The manifest must describe exactly the payload files held in memory.
fn check_contents(contents: &PackageContents) -> Result<(), PackageWriteError> {
    if contents.files.len() != contents.manifest.entries.len() {
        return Err(PackageWriteError::ContentsMismatch(
            "the entry count differs from the file count",
        ));
    }
    for (entry, file) in contents.manifest.entries.iter().zip(&contents.files) {
        if entry.path != file.path {
            return Err(PackageWriteError::ContentsMismatch(
                "an entry and its file name different paths",
            ));
        }
        if entry.size != file.bytes.len() as u64
            || entry.sha256 != Sha256Digest::from_bytes(Sha256::digest(&file.bytes).into())
        {
            return Err(PackageWriteError::ContentsMismatch(
                "an entry's size or digest does not match its payload",
            ));
        }
    }
    Ok(())
}

fn prepare_directory(dir: &Path) -> Result<(), PackageWriteError> {
    match fs::symlink_metadata(dir) {
        Ok(metadata) if !metadata.file_type().is_dir() => {
            return Err(PackageWriteError::NotADirectory);
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|e| write_io_error("create the package folder", e))?;
        }
        Err(error) => return Err(write_io_error("read the package location", error)),
    }
    let mut entries =
        fs::read_dir(dir).map_err(|e| write_io_error("list the package folder", e))?;
    if entries.next().is_some() {
        return Err(PackageWriteError::NotEmpty);
    }
    Ok(())
}

fn write_new(path: &Path, action: &'static str, bytes: &[u8]) -> Result<(), PackageWriteError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| write_io_error(action, e))?;
    file.write_all(bytes).map_err(|e| write_io_error(action, e))
}

/// Read at most `max` bytes. `None` means the file is larger than `max`.
fn read_bounded(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Ok(None);
    }
    Ok(Some(bytes))
}

/// Every directory on the way to the entry must be a real directory, and the entry
/// itself a regular file; a symbolic link could escape the package folder.
fn check_entry_path(dir: &Path, name: &EntryPath) -> Result<(), PackageReadError> {
    let components: Vec<&str> = name.as_str().split('/').collect();
    let mut current = dir.to_path_buf();
    for component in &components[..components.len() - 1] {
        current.push(component);
        let kind = fs::symlink_metadata(&current)
            .map_err(|e| io_error("read an entry's folder", e))?
            .file_type();
        if !kind.is_dir() {
            return Err(PackageReadError::UnsafeEntry(name.clone()));
        }
    }
    current.push(components[components.len() - 1]);
    let kind = fs::symlink_metadata(&current)
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => PackageReadError::EntryMissing(name.clone()),
            kind => io_error("read an entry", io::Error::from(kind)),
        })?
        .file_type();
    if !kind.is_file() {
        return Err(PackageReadError::UnsafeEntry(name.clone()));
    }
    Ok(())
}

/// Join a validated relative entry path under `dir`, one component at a time.
fn entry_path(dir: &Path, path: &EntryPath) -> PathBuf {
    let mut joined = dir.to_path_buf();
    for component in path.as_str().split('/') {
        joined.push(component);
    }
    joined
}

fn metadata_path() -> EntryPath {
    EntryPath::new(CRYPTO_METADATA_PATH).expect("static path")
}

fn io_error(action: &'static str, error: io::Error) -> PackageReadError {
    PackageReadError::Io {
        action,
        kind: error.kind(),
    }
}

fn write_io_error(action: &'static str, error: io::Error) -> PackageWriteError {
    PackageWriteError::Io {
        action,
        kind: error.kind(),
    }
}

fn read_salt(dir: &Path) -> Result<[u8; SALT_LEN], PackageReadError> {
    let path = entry_path(dir, &metadata_path());
    let bytes = read_bounded(&path, MAX_CRYPTO_METADATA_BYTES)
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => PackageReadError::CryptoMetadataMissing,
            _ => io_error("read the package salt", e),
        })?
        .ok_or(PackageReadError::CryptoMetadataTooLarge)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| PackageReadError::MalformedCryptoMetadata("not valid JSON"))?;
    let object = strict_object(
        &value,
        &["format_version", "salt"],
        PackageReadError::MalformedCryptoMetadata,
    )?;
    let version = object
        .get("format_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(PackageReadError::MalformedCryptoMetadata(
            "format_version is not a number",
        ))?;
    if version != CRYPTO_METADATA_VERSION {
        return Err(PackageReadError::UnsupportedCryptoMetadata(version));
    }
    let salt = object
        .get("salt")
        .and_then(Value::as_str)
        .and_then(unhex)
        .filter(|s| s.len() == SALT_LEN)
        .ok_or(PackageReadError::MalformedCryptoMetadata(
            "salt is not a 16-byte hexadecimal string",
        ))?;
    Ok(salt.try_into().expect("SALT_LEN bytes"))
}

fn encode_manifest(manifest: &PackageManifest) -> String {
    let entries: Vec<Value> = manifest
        .entries
        .iter()
        .map(|entry| {
            json!({
                "path": entry.path.as_str(),
                "size": entry.size,
                "sha256": hex(&entry.sha256.as_bytes()[..]),
                "item": entry.item.as_str(),
                "encrypted": entry.encrypted,
            })
        })
        .collect();
    json!({
        "format_version": manifest.format_version,
        "items": manifest.items.iter().map(ItemId::as_str).collect::<Vec<_>>(),
        "entries": entries,
    })
    .to_string()
}

/// Parse the manifest without trusting its shape. Unknown fields are refused: a newer
/// format needs its own reader, not one that guesses what it can ignore.
fn decode_manifest(bytes: &[u8]) -> Result<PackageManifest, PackageReadError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| PackageReadError::MalformedManifest("not valid JSON"))?;
    let object = strict_object(
        &value,
        &["format_version", "items", "entries"],
        PackageReadError::MalformedManifest,
    )?;
    let format_version = object
        .get("format_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(PackageReadError::MalformedManifest(
            "format_version is not a number",
        ))?;
    let items = object
        .get("items")
        .and_then(Value::as_array)
        .ok_or(PackageReadError::MalformedManifest("items is not a list"))?
        .iter()
        .map(|item| {
            item.as_str()
                .and_then(ItemId::new)
                .ok_or(PackageReadError::MalformedManifest("an item id is invalid"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let entries = object
        .get("entries")
        .and_then(Value::as_array)
        .ok_or(PackageReadError::MalformedManifest("entries is not a list"))?
        .iter()
        .map(decode_entry)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PackageManifest {
        format_version,
        items,
        entries,
    })
}

fn decode_entry(value: &Value) -> Result<ManifestEntry, PackageReadError> {
    let object = strict_object(
        value,
        &["path", "size", "sha256", "item", "encrypted"],
        PackageReadError::MalformedManifest,
    )?;
    let path = object
        .get("path")
        .and_then(Value::as_str)
        .and_then(|s| EntryPath::new(s).ok())
        .ok_or(PackageReadError::MalformedManifest(
            "an entry path is not safe",
        ))?;
    let size =
        object
            .get("size")
            .and_then(Value::as_u64)
            .ok_or(PackageReadError::MalformedManifest(
                "an entry size is not a number",
            ))?;
    let sha256 = object
        .get("sha256")
        .and_then(Value::as_str)
        .and_then(Sha256Digest::from_hex)
        .ok_or(PackageReadError::MalformedManifest(
            "an entry digest is not 64 hexadecimal digits",
        ))?;
    let item = object
        .get("item")
        .and_then(Value::as_str)
        .and_then(ItemId::new)
        .ok_or(PackageReadError::MalformedManifest(
            "an entry item id is invalid",
        ))?;
    let encrypted = object.get("encrypted").and_then(Value::as_bool).ok_or(
        PackageReadError::MalformedManifest("an entry's encrypted flag is not true or false"),
    )?;
    Ok(ManifestEntry {
        path,
        size,
        sha256,
        item,
        encrypted,
    })
}

/// The value must be an object whose keys are exactly `allowed`.
fn strict_object<'a>(
    value: &'a Value,
    allowed: &[&str],
    error: fn(&'static str) -> PackageReadError,
) -> Result<&'a Map<String, Value>, PackageReadError> {
    let object = value
        .as_object()
        .ok_or_else(|| error("the top level is not an object"))?;
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(error("an unknown field is present"));
    }
    Ok(object)
}

/// The checksum of the exact manifest bytes this build writes.
fn manifest_checksum(bytes: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    hex(&digest)
}

/// The manifest bytes must hash to the digest in `manifest.sha256`.
///
/// This catches a changed manifest before it is parsed. The checksum file is not signed,
/// so it proves the manifest is the one written here, not who wrote it; that limit is
/// the same one a package has without a signature (`SECURITY.md` §8.2).
fn verify_manifest_checksum(dir: &Path, manifest: &[u8]) -> Result<(), PackageReadError> {
    let path = dir.join(MANIFEST_CHECKSUM_NAME);
    let file_type = fs::symlink_metadata(&path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => PackageReadError::ManifestChecksumMissing,
            kind => io_error("read the manifest checksum", io::Error::from(kind)),
        })?
        .file_type();
    if !file_type.is_file() {
        return Err(PackageReadError::ManifestChecksumMissing);
    }
    let bytes = read_bounded(&path, MAX_MANIFEST_CHECKSUM_BYTES)
        .map_err(|e| io_error("read the manifest checksum", e))?
        .ok_or(PackageReadError::ManifestChecksumTooLarge)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| PackageReadError::MalformedManifestChecksum("it is not text"))?
        .trim();
    if text.len() != 64 {
        return Err(PackageReadError::MalformedManifestChecksum(
            "it is not a SHA-256 digest",
        ));
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(PackageReadError::MalformedManifestChecksum(
            "it is not lower-case hexadecimal",
        ));
    }
    if text != manifest_checksum(manifest) {
        return Err(PackageReadError::ManifestChecksumMismatch);
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        out.push(char::from(b"0123456789abcdef"[usize::from(byte & 0x0f)]));
    }
    out
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::package_manifest::SUPPORTED_FORMAT_VERSION;
    use std::path::PathBuf;

    pub(super) fn entry(
        path: &str,
        item: &str,
        bytes: &[u8],
        encrypted: bool,
    ) -> (ManifestEntry, PackageFile) {
        let path = EntryPath::new(path).expect("path");
        (
            ManifestEntry {
                path: path.clone(),
                size: bytes.len() as u64,
                sha256: Sha256Digest::from_bytes(Sha256::digest(bytes).into()),
                item: ItemId::new(item).expect("item"),
                encrypted,
            },
            PackageFile {
                path,
                bytes: bytes.to_vec(),
            },
        )
    }

    pub(super) fn contents(pairs: Vec<(ManifestEntry, PackageFile)>) -> PackageContents {
        let mut items: Vec<ItemId> = Vec::new();
        let mut entries = Vec::new();
        let mut files = Vec::new();
        for (entry, file) in pairs {
            if !items.contains(&entry.item) {
                items.push(entry.item.clone());
            }
            entries.push(entry);
            files.push(file);
        }
        PackageContents {
            manifest: PackageManifest {
                format_version: SUPPORTED_FORMAT_VERSION,
                items,
                entries,
            },
            files,
        }
    }

    pub(super) fn limits() -> PackageLimits {
        PackageLimits {
            max_entries: 10,
            max_entry_size: 4096,
            max_total_size: 65536,
        }
    }

    pub(super) fn passphrase(text: &str) -> Passphrase {
        Passphrase::new(text.to_owned()).expect("passphrase")
    }

    fn package_dir(temp: &tempfile::TempDir) -> PathBuf {
        temp.path().join("package")
    }

    /// Replace the manifest and its checksum with one matching pair, as a future writer
    /// or a package edited with its checksum would.
    fn rewrite_manifest(dir: &Path, json: &Value) {
        let text = serde_json::to_string(json).expect("json");
        std::fs::write(
            dir.join(MANIFEST_CHECKSUM_NAME),
            manifest_checksum(text.as_bytes()),
        )
        .expect("write checksum");
        std::fs::write(dir.join(MANIFEST_NAME), text.as_bytes()).expect("write manifest");
    }

    #[test]
    fn a_stored_package_never_takes_another_ones_folder() {
        let temp = tempfile::tempdir().expect("temp");
        let store = temp.path().join("store");
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        let first = write_into_store(&store, "work", &written, None).expect("write");
        let second = write_into_store(&store, "work", &written, None).expect("write");
        assert_eq!(first.dir(), store.join("work.mxpkg"));
        assert_eq!(second.dir(), store.join("work (2).mxpkg"));
        assert_eq!(
            read_package(second.dir(), &limits(), None),
            Ok(written.clone())
        );

        second.remove().expect("remove");
        assert!(!second.dir().exists());
        assert_eq!(read_package(first.dir(), &limits(), None), Ok(written));
    }

    #[test]
    fn removing_takes_only_what_was_written() {
        let temp = tempfile::tempdir().expect("temp");
        let written = contents(vec![entry("environments/0.json", "var:t", b"secret", true)]);
        let key = passphrase("correct horse battery");
        let package = write_into_store(temp.path(), "work", &written, Some(&key)).expect("write");
        let notes = package.dir().join("environments").join("notes.txt");
        fs::write(&notes, "mine").expect("note");

        package.remove().expect("remove");

        assert_eq!(fs::read_to_string(&notes).expect("kept"), "mine");
        for gone in [MANIFEST_NAME, MANIFEST_CHECKSUM_NAME, "metadata"] {
            assert!(!package.dir().join(gone).exists(), "{gone}");
        }
        assert!(!notes.with_file_name("0.json").exists());
    }

    #[test]
    fn a_folder_holding_another_package_is_left_alone() {
        let temp = tempfile::tempdir().expect("temp");
        let one = contents(vec![entry("environments/0.json", "var:a", b"one", false)]);
        let package = write_into_store(temp.path(), "work", &one, None).expect("write");
        fs::remove_dir_all(package.dir()).expect("replaced by hand");
        let other = contents(vec![entry("environments/0.json", "var:b", b"other", false)]);
        write_package(package.dir(), &other, None).expect("write");

        assert_eq!(
            package.remove(),
            Err(PackageWriteError::NotTheWrittenPackage)
        );
        assert_eq!(read_package(package.dir(), &limits(), None), Ok(other));
    }

    /// A junction needs no administrator rights, so one can stand in for any link.
    #[cfg(windows)]
    fn junction(at: &Path, to: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([at, to])
            .output()
            .expect("mklink");
        assert!(made.status.success(), "{made:?}");
    }

    #[cfg(windows)]
    #[test]
    fn removing_never_goes_through_a_link() {
        let temp = tempfile::tempdir().expect("temp");
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        let package = write_into_store(temp.path(), "work", &written, None).expect("write");
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).expect("folder");
        fs::write(outside.join("0.json"), "someone else's").expect("file");
        let folder = package.dir().join("environments");
        fs::remove_dir_all(&folder).expect("removed by hand");
        junction(&folder, &outside);

        package.remove().expect("remove");

        assert!(outside.join("0.json").exists());
    }

    #[test]
    fn a_removal_that_stopped_part_way_can_be_tried_again() {
        let temp = tempfile::tempdir().expect("temp");
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        let package = write_into_store(temp.path(), "work", &written, None).expect("write");
        // A folder in the entry's place cannot be removed as a file.
        let file = package.dir().join("environments").join("0.json");
        fs::remove_file(&file).expect("removed by hand");
        fs::create_dir(&file).expect("folder");

        assert!(package.remove().is_err());
        assert!(!package.dir().join(MANIFEST_NAME).exists());
        fs::remove_dir(&file).expect("cleared");
        assert_eq!(package.remove(), Ok(()));
        assert!(!package.dir().exists());
        // Once it is gone there is nothing left to do.
        assert_eq!(package.remove(), Ok(()));
    }

    #[cfg(windows)]
    #[test]
    fn a_package_folder_replaced_by_a_link_is_left_alone() {
        let temp = tempfile::tempdir().expect("temp");
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        let package = write_into_store(temp.path(), "work", &written, None).expect("write");
        let moved = temp.path().join("moved");
        fs::rename(package.dir(), &moved).expect("moved by hand");
        junction(package.dir(), &moved);

        assert_eq!(
            package.remove(),
            Err(PackageWriteError::NotTheWrittenPackage)
        );
        assert!(moved.join(MANIFEST_NAME).exists());
    }

    #[test]
    fn a_refused_write_leaves_no_folder() {
        let temp = tempfile::tempdir().expect("temp");
        let secret = contents(vec![entry("environments/0.json", "var:t", b"secret", true)]);
        assert_eq!(
            write_into_store(temp.path(), "work", &secret, None),
            Err(PackageWriteError::PassphraseRequired)
        );
        assert_eq!(fs::read_dir(temp.path()).expect("list").count(), 0);
        let plain = contents(vec![]);
        for name in ["", "..", "a/b", "a\\b", "c:", "CON", "trailing."] {
            assert_eq!(
                write_into_store(temp.path(), name, &plain, None),
                Err(PackageWriteError::UnusableName),
                "{name}"
            );
        }
        assert_eq!(fs::read_dir(temp.path()).expect("list").count(), 0);
    }

    #[test]
    fn a_plain_package_round_trips() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![
            entry("environments/0.json", "var:a", b"{\"a\":1}", false),
            entry("environments/1.json", "var:b", b"plain", false),
        ]);
        write_package(&dir, &written, None).expect("write");
        let read = read_package(&dir, &limits(), None).expect("read");
        assert_eq!(read.manifest, written.manifest);
        assert_eq!(read.files, written.files);
    }

    #[test]
    fn sensitive_payloads_round_trip_sealed() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![
            entry("environments/0.json", "var:a", b"plain", false),
            entry("environments/1.json", "var:token", b"secret", true),
        ]);
        write_package(&dir, &written, Some(&passphrase("correct horse battery"))).expect("write");
        assert!(dir.join(MANIFEST_NAME).exists());
        assert!(dir.join(CRYPTO_METADATA_PATH).exists());
        let read = read_package(&dir, &limits(), Some(&passphrase("correct horse battery")))
            .expect("read");
        assert_eq!(read.manifest, written.manifest);
        assert_eq!(read.files, written.files);
    }

    #[test]
    fn encrypted_entries_need_the_passphrase() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry(
            "environments/0.json",
            "var:token",
            b"secret",
            true,
        )]);
        assert_eq!(
            write_package(&dir, &written, None),
            Err(PackageWriteError::PassphraseRequired)
        );
        write_package(&dir, &written, Some(&passphrase("correct horse battery"))).expect("write");
        assert_eq!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::PassphraseRequired)
        );
        assert_eq!(
            read_package(&dir, &limits(), Some(&passphrase("another passphrase"))),
            Err(PackageReadError::Crypto(CryptoError::Decrypt))
        );
    }

    #[test]
    fn a_changed_payload_is_rejected() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let path = dir.join("environments").join("0.json");
        let mut bytes = std::fs::read(&path).expect("read");
        bytes[0] ^= 0xff;
        std::fs::write(&path, &bytes).expect("write");
        assert!(matches!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::HashMismatch(_))
        ));
    }

    #[test]
    fn a_moved_encrypted_payload_is_rejected() {
        // Equal plaintexts keep the manifest valid when the two files swap; only the
        // path bound into the authentication tag can catch it.
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![
            entry("environments/0.json", "var:a", b"same", true),
            entry("environments/1.json", "var:b", b"same", true),
        ]);
        write_package(&dir, &written, Some(&passphrase("correct horse battery"))).expect("write");
        let first = dir.join("environments").join("0.json");
        let second = dir.join("environments").join("1.json");
        std::fs::copy(&first, &second).expect("copy");
        assert!(matches!(
            read_package(&dir, &limits(), Some(&passphrase("correct horse battery"))),
            Err(PackageReadError::Crypto(_))
        ));
    }

    #[test]
    fn a_missing_manifest_is_reported() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        std::fs::create_dir_all(&dir).expect("create");
        assert_eq!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::ManifestMissing)
        );
    }

    #[test]
    fn a_changed_manifest_is_rejected_before_parsing() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let path = dir.join(MANIFEST_NAME);
        let mut bytes = std::fs::read(&path).expect("read");
        let last = bytes.last_mut().expect("byte");
        *last ^= 0x01;
        std::fs::write(&path, &bytes).expect("write");
        assert_eq!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::ManifestChecksumMismatch)
        );
    }

    #[test]
    fn a_missing_manifest_checksum_is_reported() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        std::fs::remove_file(dir.join(MANIFEST_CHECKSUM_NAME)).expect("remove");
        assert_eq!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::ManifestChecksumMissing)
        );
    }

    #[test]
    fn a_malformed_manifest_checksum_is_rejected() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        std::fs::write(dir.join(MANIFEST_CHECKSUM_NAME), b"not a digest").expect("write");
        assert!(matches!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::MalformedManifestChecksum(_))
        ));
        std::fs::write(dir.join(MANIFEST_CHECKSUM_NAME), b"AB".repeat(32)).expect("write");
        assert!(matches!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::MalformedManifestChecksum(_))
        ));
    }

    #[test]
    fn writing_records_the_manifest_checksum() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let manifest = std::fs::read(dir.join(MANIFEST_NAME)).expect("read");
        let recorded =
            std::fs::read_to_string(dir.join(MANIFEST_CHECKSUM_NAME)).expect("read checksum");
        assert_eq!(recorded, manifest_checksum(&manifest));
    }

    #[test]
    fn an_unknown_manifest_schema_is_rejected() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let path = dir.join(MANIFEST_NAME);
        let mut json: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("json");
        json["future"] = Value::Bool(true);
        rewrite_manifest(&dir, &json);
        assert!(matches!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::MalformedManifest(_))
        ));
    }

    #[test]
    fn an_unsupported_format_version_is_rejected() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let path = dir.join(MANIFEST_NAME);
        let mut json: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("json");
        json["format_version"] = Value::from(99);
        rewrite_manifest(&dir, &json);
        assert_eq!(
            read_package(&dir, &limits(), None),
            Err(PackageReadError::Problems(vec![
                ManifestProblem::UnsupportedFormatVersion(99)
            ]))
        );
    }

    #[test]
    fn reading_enforces_the_size_limits() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, None).expect("write");
        let small = PackageLimits {
            max_entry_size: 1,
            ..limits()
        };
        assert_eq!(
            read_package(&dir, &small, None),
            Err(PackageReadError::Problems(vec![
                ManifestProblem::EntryTooLarge(
                    EntryPath::new("environments/0.json").expect("path")
                )
            ]))
        );
    }

    #[test]
    fn crypto_metadata_has_a_fixed_schema() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"secret", true)]);
        write_package(&dir, &written, Some(&passphrase("correct horse battery"))).expect("write");
        let path = dir.join(CRYPTO_METADATA_PATH);
        let mut json: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("json");
        json["extra"] = Value::Bool(true);
        std::fs::write(&path, serde_json::to_vec(&json).expect("json")).expect("write");
        assert!(matches!(
            read_package(&dir, &limits(), Some(&passphrase("correct horse battery"))),
            Err(PackageReadError::MalformedCryptoMetadata(_))
        ));
    }

    #[test]
    fn writing_refuses_a_mismatched_file() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let mut written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        written.files[0].bytes = b"changed".to_vec();
        assert!(matches!(
            write_package(&dir, &written, None),
            Err(PackageWriteError::ContentsMismatch(_))
        ));
    }

    #[test]
    fn writing_refuses_an_occupied_folder() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        std::fs::create_dir_all(&dir).expect("create");
        std::fs::write(dir.join("keep.txt"), b"mine").expect("write");
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        assert_eq!(
            write_package(&dir, &written, None),
            Err(PackageWriteError::NotEmpty)
        );
        assert!(dir.join("keep.txt").exists());
    }

    #[test]
    fn a_package_without_secrets_has_no_crypto_metadata() {
        let temp = tempfile::tempdir().expect("temp");
        let dir = package_dir(&temp);
        let written = contents(vec![entry("environments/0.json", "var:a", b"plain", false)]);
        write_package(&dir, &written, Some(&passphrase("correct horse battery"))).expect("write");
        assert!(!dir.join(CRYPTO_METADATA_PATH).exists());
        assert!(read_package(&dir, &limits(), None).is_ok());
    }
}
