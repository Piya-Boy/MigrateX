//! Keeps what a restore is about to replace (`SPEC.md` §9, `SECURITY.md` §6.1,
//! §7.3): one numbered record for each name and state, never overwritten and never
//! deleted here. A store belongs to one job and holds either Git's files, named by
//! their paths, or variables, named by a hash (`use_cases::back_up_restore`). The
//! first record of a name is what the destination had when that job first came to it;
//! a later one is what it held when a later run would have replaced it.
//!
//! A file that may hold a secret is sealed with AES-256-GCM under its own new key,
//! kept in a separate folder, so no key ever seals twice. The key is still on the same
//! disk under the same user: it protects a record copied or shared alone, not against
//! software running as that user. A file that did not exist is recorded too, so an
//! undo knows what to remove.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::infrastructure::persistence::write_atomic;
use crate::infrastructure::security::state_crypto::StateKey;
use crate::migration::engine::git_files::Original;
use crate::migration::strategies::git;

/// Records of one file, at most: a run adds one only when the content differs.
const MAX_RECORDS: u32 = 1000;
const PLAIN: &str = "orig";
const SEALED: &str = "sealed";
const ABSENT: &str = "absent";

/// The originals of one job: `records` holds them, `keys` the keys of sealed ones.
pub struct Originals {
    records: PathBuf,
    keys: PathBuf,
    /// Which names may become files here.
    allowed: fn(&str) -> bool,
}

/// One record: the content, or none for a file that did not exist. Its `Debug` output
/// never shows the content (`SECURITY.md` §15).
#[derive(PartialEq, Eq)]
pub struct Record(Option<Zeroizing<Vec<u8>>>);

impl Record {
    pub fn bytes(&self) -> Option<&[u8]> {
        self.0.as_ref().map(|bytes| bytes.as_slice())
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.bytes() {
            Some(bytes) => write!(f, "Record({} bytes)", bytes.len()),
            None => f.write_str("Record(absent)"),
        }
    }
}

/// Why an original was not kept, and so nothing was written over it. It names no
/// path, variable or value, so it may be shown and logged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// Another run already holds a backup under this job's id.
    Held,
    /// The list of backups cannot be read or saved.
    Registry,
    /// The original cannot be added: it cannot be written, its earlier records cannot
    /// be checked, or there is no room for another.
    Write,
}

impl fmt::Display for NotKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Held => "a backup is already held under this job's id",
            Self::Registry => "the list of backups cannot be read or saved",
            Self::Write => "it could not be added to this job's backup",
        })
    }
}

/// A record that is there and cannot be read back.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

impl Originals {
    /// A store for Git's files, named by their paths.
    pub fn new(records: PathBuf, keys: PathBuf) -> Self {
        Self {
            records,
            keys,
            allowed: git::restorable,
        }
    }

    /// The same store for other originals, whose names `allowed` accepts. It must
    /// accept nothing that reaches outside one file name.
    pub fn named(records: PathBuf, keys: PathBuf, allowed: fn(&str) -> bool) -> Self {
        Self {
            records,
            keys,
            allowed,
        }
    }

    /// Records `original`, unless a record already holds exactly this.
    pub fn keep(&self, original: Original<'_>) -> Result<(), ()> {
        // The path names files here too.
        if !(self.allowed)(original.path) {
            return Err(());
        }
        for number in 1..=MAX_RECORDS {
            match self.record(original.path, number) {
                Ok(Some(held)) => {
                    if held.bytes() == original.bytes {
                        return Ok(());
                    }
                }
                // Kept as it is, and another record is made beside it.
                Err(Unreadable) => {}
                Ok(None) => return self.add(original, number),
            }
        }
        Err(())
    }

    /// Records `original` unless the newest record holds exactly this, for a history
    /// whose last entry must be the latest change.
    pub fn keep_latest(&self, original: Original<'_>) -> Result<(), ()> {
        let records = self.records(original.path).map_err(|_| ())?;
        if matches!(records.last(), Some(Ok(held)) if held.bytes() == original.bytes) {
            return Ok(());
        }
        let number = u32::try_from(records.len()).map_err(|_| ())? + 1;
        if number > MAX_RECORDS {
            return Err(());
        }
        self.add(original, number)
    }

    /// The records of `path`, oldest first, each as it can be read back: one that
    /// cannot does not hide the others.
    pub fn records(&self, path: &str) -> Result<Vec<Result<Record, Unreadable>>, Unreadable> {
        if !(self.allowed)(path) {
            return Err(Unreadable);
        }
        let mut found = Vec::new();
        for number in 1..=MAX_RECORDS {
            match self.record(path, number) {
                Ok(Some(record)) => found.push(Ok(record)),
                Ok(None) => break,
                Err(unreadable) => found.push(Err(unreadable)),
            }
        }
        Ok(found)
    }

    /// Record `number` of `path`, `None` when there is none.
    fn record(&self, path: &str, number: u32) -> Result<Option<Record>, Unreadable> {
        let at = |kind: &str| named(&self.records, path, number, kind);
        // Not knowing whether a record is there must not read as none: `add` would
        // write over it.
        let there = |file: &Path| file.try_exists().map_err(|_| Unreadable);
        if there(&at(ABSENT))? {
            return Ok(Some(Record(None)));
        }
        if there(&at(PLAIN))? {
            let bytes = fs::read(at(PLAIN)).map_err(|_| Unreadable)?;
            return Ok(Some(Record(Some(Zeroizing::new(bytes)))));
        }
        if !there(&at(SEALED))? {
            return Ok(None);
        }
        let sealed = fs::read(at(SEALED)).map_err(|_| Unreadable)?;
        let key_file = named(&self.keys, path, number, "key");
        // `load_or_create` would make a key where one was lost.
        if !there(&key_file)? {
            return Err(Unreadable);
        }
        let (key, _) = StateKey::load_or_create(&key_file).map_err(|_| Unreadable)?;
        let (_, bytes) = key
            .open(aad(path, number).as_bytes(), &sealed)
            .map_err(|_| Unreadable)?;
        Ok(Some(Record(Some(bytes))))
    }

    fn add(&self, original: Original<'_>, number: u32) -> Result<(), ()> {
        let Original {
            path,
            bytes,
            sensitive,
        } = original;
        let kind = match bytes {
            None => ABSENT,
            Some(_) if sensitive => SEALED,
            Some(_) => PLAIN,
        };
        let target = named(&self.records, path, number, kind);
        make_parent(&target)?;
        let written = match bytes {
            Some(bytes) if sensitive => {
                let key_file = named(&self.keys, path, number, "key");
                make_parent(&key_file)?;
                // A key left by an interrupted run is never used again.
                if key_file.try_exists().map_err(|_| ())? {
                    fs::remove_file(&key_file).map_err(|_| ())?;
                }
                let (key, _) = StateKey::load_or_create(&key_file).map_err(|_| ())?;
                let (_, sealed) = key
                    .seal(0, aad(path, number).as_bytes(), bytes)
                    .map_err(|_| ())?;
                write_atomic(&target, &sealed)
            }
            bytes => write_atomic(&target, bytes.unwrap_or_default()),
        };
        written.map_err(|_| ())
    }
}

/// `<folder>/<path>.<number>.<kind>`, the path as one name with its separators
/// escaped: a record of one file never sits where another's folder would be.
fn named(folder: &Path, path: &str, number: u32, kind: &str) -> PathBuf {
    let flat = path.replace('%', "%25").replace('/', "%2F");
    folder.join(format!("{flat}.{number}.{kind}"))
}

/// Binds a sealed record to its file and number.
fn aad(path: &str, number: u32) -> String {
    format!("git-original/1/{number}/{path}")
}

fn make_parent(file: &Path) -> Result<(), ()> {
    match file.parent() {
        Some(folder) => fs::create_dir_all(folder).map_err(|_| ()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
