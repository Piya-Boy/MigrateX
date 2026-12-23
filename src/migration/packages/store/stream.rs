//! A package folder as one byte stream and back, for LAN transfer
//! (`docs/adr/0007-lan-transfer-protocol.md`).
//!
//! The stream is a 4-byte big-endian length, a table of `[path, size]` pairs in JSON,
//! and the files' bytes in that order: the manifest, its checksum, the salt file when
//! there is one, then the entries. Only what the manifest names travels.
//!
//! Unpacking takes every path from the verified manifest and uses the table only to
//! compare against it, writes into a folder of its own, and gives it a package's name
//! only when everything in it checks out.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;

/// The table names no more than the manifest does.
const MAX_TABLE_BYTES: u64 = MAX_MANIFEST_BYTES;

/// A package folder read as one stream. Nothing is copied: the files are opened as the
/// reading reaches them.
pub struct PackageStream {
    head: Vec<u8>,
    files: Vec<(PathBuf, u64)>,
    total: u64,
    position: u64,
    open: Option<(usize, File)>,
}

impl Read for PackageStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.position >= self.total {
            return Ok(0);
        }
        let head = self.head.len() as u64;
        if self.position < head {
            let read = (&self.head[self.position as usize..]).read(buf)?;
            self.position += read as u64;
            return Ok(read);
        }
        let mut start = head;
        let mut at = 0;
        while self.position >= start + self.files[at].1 {
            start += self.files[at].1;
            at += 1;
        }
        let (path, size) = &self.files[at];
        if self.open.as_ref().is_none_or(|(open, _)| *open != at) {
            self.open = Some((at, File::open(path)?));
        }
        let file = &mut self.open.as_mut().expect("just opened").1;
        file.seek(SeekFrom::Start(self.position - start))?;
        let want = (start + size - self.position).min(buf.len() as u64) as usize;
        let read = file.read(&mut buf[..want])?;
        if read == 0 {
            return Err(io::Error::other("a package file became shorter"));
        }
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for PackageStream {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(back) => self.total.checked_add_signed(back),
            SeekFrom::Current(step) => self.position.checked_add_signed(step),
        };
        self.position = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

/// The files of a manifest's package after the manifest and its checksum, in stream
/// order, each with the size it must have where the manifest decides it.
fn listed(manifest: &PackageManifest) -> Vec<(EntryPath, Option<u64>)> {
    let salt = manifest.entries.iter().any(|e| e.encrypted);
    let salt = salt.then(|| (metadata_path(), None));
    let entries = manifest.entries.iter().map(|entry| {
        // An encrypted entry stores the nonce and tag on top of its plaintext.
        let overhead = if entry.encrypted {
            (NONCE_LEN + TAG_LEN) as u64
        } else {
            0
        };
        (
            entry.path.clone(),
            Some(entry.size.saturating_add(overhead)),
        )
    });
    salt.into_iter().chain(entries).collect()
}

/// The manifest of the package in `dir`, checked against its checksum and `limits`.
fn manifest_of(dir: &Path, limits: &PackageLimits) -> Result<PackageManifest, PackageReadError> {
    let bytes = read_bounded(&dir.join(MANIFEST_NAME), MAX_MANIFEST_BYTES)
        .map_err(|e| io_error("read the manifest", e))?
        .ok_or(PackageReadError::ManifestTooLarge(MAX_MANIFEST_BYTES))?;
    verify_manifest_checksum(dir, &bytes)?;
    let manifest = decode_manifest(&bytes)?;
    let problems = manifest.problems(limits);
    match problems.is_empty() {
        true => Ok(manifest),
        false => Err(PackageReadError::Problems(problems)),
    }
}

/// The package in `dir` as a stream, for `transfer::send`.
pub fn pack(dir: &Path, limits: &PackageLimits) -> Result<PackageStream, PackageReadError> {
    let manifest = manifest_of(dir, limits)?;
    let fixed = [MANIFEST_NAME, MANIFEST_CHECKSUM_NAME].map(|name| (static_path(name), None));
    let mut table = Vec::new();
    let mut files = Vec::new();
    for (name, expected) in fixed.into_iter().chain(listed(&manifest)) {
        check_entry_path(dir, &name)?;
        let path = entry_path(dir, &name);
        let size = fs::metadata(&path)
            .map_err(|e| io_error("read a package file", e))?
            .len();
        if expected.is_some_and(|expected| expected != size) {
            return Err(PackageReadError::EntrySizeMismatch(name));
        }
        // Better refused here than by the destination after the whole transfer.
        if let Some(entry) = manifest
            .entries
            .iter()
            .find(|e| e.path == name && !e.encrypted)
            && digest_of(&path).map_err(|e| io_error("read a package file", e))? != entry.sha256
        {
            return Err(PackageReadError::HashMismatch(name));
        }
        table.push(json!([name.as_str(), size]));
        files.push((path, size));
    }
    let table = Value::Array(table).to_string().into_bytes();
    let length = u32::try_from(table.len())
        .ok()
        .filter(|&length| u64::from(length) <= MAX_TABLE_BYTES)
        .ok_or(PackageReadError::Stream(
            "this package has too many files to send",
        ))?;
    let head = [length.to_be_bytes().to_vec(), table].concat();
    let total = head.len() as u64 + files.iter().map(|(_, size)| size).sum::<u64>();
    Ok(PackageStream {
        head,
        files,
        total,
        position: 0,
        open: None,
    })
}

pub(super) fn digest_of(path: &Path) -> io::Result<Sha256Digest> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(Sha256Digest::from_bytes(hasher.finalize().into()));
        }
        hasher.update(&buffer[..read]);
    }
}

/// Whether `held` has every one of `files` of `dir`, byte for byte. A manifest alone
/// does not tell: it lists an encrypted entry by its plaintext.
fn same_files(dir: &Path, held: &Path, files: &[EntryPath]) -> bool {
    files.iter().all(|file| {
        check_entry_path(held, file).is_ok()
            && same_bytes(&entry_path(dir, file), &entry_path(held, file)).unwrap_or(false)
    })
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let size = a.metadata()?.len();
    if b.metadata()?.len() != size {
        return Ok(false);
    }
    let mut left = size;
    let (mut one, mut two) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    while left > 0 {
        let want = left.min(one.len() as u64) as usize;
        a.read_exact(&mut one[..want])?;
        b.read_exact(&mut two[..want])?;
        if one[..want] != two[..want] {
            return Ok(false);
        }
        left -= want as u64;
    }
    Ok(true)
}

fn read_table(from: &mut impl Read) -> Result<Vec<(String, u64)>, PackageReadError> {
    const MALFORMED: PackageReadError =
        PackageReadError::Stream("the received data has a malformed file table");
    let mut length = [0; 4];
    from.read_exact(&mut length)
        .map_err(|e| io_error("read the file table", e))?;
    let length = u64::from(u32::from_be_bytes(length));
    if length > MAX_TABLE_BYTES {
        return Err(PackageReadError::Stream(
            "the received file table is too large",
        ));
    }
    let mut bytes = Vec::new();
    from.take(length)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error("read the file table", e))?;
    let rows: Vec<(String, u64)> = match serde_json::from_slice(&bytes) {
        Ok(Value::Array(rows)) => rows
            .iter()
            .map(|row| match row.as_array().map(Vec::as_slice) {
                Some([Value::String(path), size]) => size.as_u64().map(|s| (path.clone(), s)),
                _ => None,
            })
            .collect::<Option<_>>()
            .ok_or(MALFORMED)?,
        _ => return Err(MALFORMED),
    };
    Ok(rows)
}

/// Writes the next `size` bytes of `from` to the new file at `path` under `dir`, and
/// returns their digest.
fn take_file(
    from: &mut impl Read,
    dir: &Path,
    path: &EntryPath,
    size: u64,
) -> Result<Sha256Digest, PackageReadError> {
    let target = entry_path(dir, path);
    let parent = target.parent().expect("inside the folder");
    fs::create_dir_all(parent).map_err(|e| io_error("create a package folder", e))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| io_error("create a package file", e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut left = size;
    while left > 0 {
        let want = left.min(buffer.len() as u64) as usize;
        let read = from
            .read(&mut buffer[..want])
            .map_err(|e| io_error("read the stream", e))?;
        if read == 0 {
            return Err(PackageReadError::Stream("the received data ends early"));
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|e| io_error("write a package file", e))?;
        left -= read as u64;
    }
    // The received stream is removed once unpacked: these must outlast a power cut.
    file.sync_all()
        .map_err(|e| io_error("write a package file", e))?;
    Ok(Sha256Digest::from_bytes(hasher.finalize().into()))
}

fn fill(
    from: &mut impl Read,
    dir: &Path,
    limits: &PackageLimits,
    written: &mut Vec<EntryPath>,
) -> Result<(), PackageReadError> {
    const UNLIKE: PackageReadError =
        PackageReadError::Stream("the received file table does not match the package's manifest");
    let table = read_table(from)?;
    let mut rows = table.iter();
    for (name, most) in [
        (MANIFEST_NAME, MAX_MANIFEST_BYTES),
        (MANIFEST_CHECKSUM_NAME, MAX_MANIFEST_CHECKSUM_BYTES),
    ] {
        let size = match rows.next() {
            Some((path, size)) if path == name && *size <= most => *size,
            _ => return Err(UNLIKE),
        };
        written.push(static_path(name));
        take_file(from, dir, &static_path(name), size)?;
    }

    let manifest = manifest_of(dir, limits)?;
    let expected = listed(&manifest);
    if rows.len() != expected.len() {
        return Err(UNLIKE);
    }
    for ((path, size), (name, wanted)) in rows.zip(expected) {
        let fits = match wanted {
            Some(wanted) => *size == wanted,
            None => *size <= MAX_CRYPTO_METADATA_BYTES,
        };
        if path != name.as_str() || !fits {
            return Err(UNLIKE);
        }
        written.push(name.clone());
        let digest = take_file(from, dir, &name, *size)?;
        // An encrypted entry is authenticated when it is opened with the passphrase.
        let plain = manifest
            .entries
            .iter()
            .find(|e| e.path == name && !e.encrypted);
        if plain.is_some_and(|entry| entry.sha256 != digest) {
            return Err(PackageReadError::HashMismatch(name));
        }
    }
    if manifest.entries.iter().any(|e| e.encrypted) {
        read_salt(dir)?;
    }
    match from.read(&mut [0]) {
        Ok(0) => Ok(()),
        _ => Err(PackageReadError::Stream(
            "more data arrived than the file table lists",
        )),
    }
}

/// Unpacks a received stream into a new folder `<name>.mxpkg` of `store`, adding a
/// number when the name is taken. A package already there under that name with the
/// same bytes is returned instead: a sender that never read the result sends again.
/// Nothing existing is written over, and a refused stream leaves nothing.
pub fn unpack(
    mut from: impl Read,
    store: &Path,
    name: &str,
    limits: &PackageLimits,
) -> Result<PathBuf, PackageReadError> {
    // The sender's name for it: one component, and not a device name.
    if name.contains('/') || EntryPath::new(name).is_err() {
        return Err(PackageReadError::Stream(
            "the package name cannot be a folder name",
        ));
    }
    fs::create_dir_all(store).map_err(|e| io_error("create the package store", e))?;
    let staging = numbered(store, name, "incoming")
        .find_map(|dir| match fs::create_dir(&dir) {
            Ok(()) => Some(Ok(dir)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
            Err(e) => Some(Err(io_error("create the package folder", e))),
        })
        .ok_or(PackageReadError::Stream(
            "there is no free folder name for the package",
        ))??;

    let mut written = Vec::new();
    let done = fill(&mut from, &staging, limits, &mut written).and_then(|()| {
        let held = numbered(store, name, "mxpkg").find(|dir| same_files(&staging, dir, &written));
        if let Some(held) = held {
            // The folder is this call's own; a leftover is not a reason to fail.
            let _ = remove_files(&staging, &written);
            return Ok(held);
        }
        // A rename cannot take the place of a folder that holds anything.
        let target = numbered(store, name, "mxpkg")
            .find(|dir| fs::symlink_metadata(dir).is_err())
            .ok_or(PackageReadError::Stream(
                "there is no free folder name for the package",
            ))?;
        fs::rename(&staging, &target).map_err(|e| io_error("name the package", e))?;
        Ok(target)
    });
    if done.is_err() {
        // The folder is this call's own; the first failure is the one to report.
        let _ = remove_files(&staging, &written);
    }
    done
}

#[cfg(test)]
mod tests;
