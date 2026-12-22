//! Keeps what Git's restore is about to replace (`SPEC.md` §9, `SECURITY.md` §6.1,
//! §7.3): one numbered record for each file and state, never overwritten and never
//! deleted here. The first record of a path is what the destination had before
//! MigrateX; a later one is what it held when a second run would have replaced it.
//!
//! A file that may hold a secret is sealed with AES-256-GCM under its own new key,
//! kept in a separate folder, so no key ever seals twice. The key is still on the same
//! disk under the same user: it protects a record copied or shared alone, not against
//! software running as that user. A file that did not exist is recorded too, so an
//! undo knows what to remove.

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
}

/// One record: the content, or `None` for a file that did not exist.
pub type Record = Option<Zeroizing<Vec<u8>>>;

/// A record that is there and cannot be read back.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

impl Originals {
    pub fn new(records: PathBuf, keys: PathBuf) -> Self {
        Self { records, keys }
    }

    /// Records `original`, unless a record already holds exactly this.
    pub fn keep(&self, original: Original<'_>) -> Result<(), ()> {
        // The path names files here too.
        if !git::restorable(original.path) {
            return Err(());
        }
        for number in 1..=MAX_RECORDS {
            match self.record(original.path, number) {
                Ok(Some(held)) => {
                    if held.as_ref().map(|bytes| bytes.as_slice()) == original.bytes {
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

    /// The records of `path`, oldest first.
    pub fn records(&self, path: &str) -> Result<Vec<Record>, Unreadable> {
        if !git::restorable(path) {
            return Err(Unreadable);
        }
        let mut found = Vec::new();
        for number in 1..=MAX_RECORDS {
            match self.record(path, number)? {
                Some(record) => found.push(record),
                None => break,
            }
        }
        Ok(found)
    }

    /// Record `number` of `path`, `None` when there is none.
    fn record(&self, path: &str, number: u32) -> Result<Option<Record>, Unreadable> {
        let at = |kind: &str| named(&self.records, path, number, kind);
        if at(ABSENT).exists() {
            return Ok(Some(None));
        }
        if at(PLAIN).exists() {
            let bytes = fs::read(at(PLAIN)).map_err(|_| Unreadable)?;
            return Ok(Some(Some(Zeroizing::new(bytes))));
        }
        if !at(SEALED).exists() {
            return Ok(None);
        }
        let sealed = fs::read(at(SEALED)).map_err(|_| Unreadable)?;
        let key_file = named(&self.keys, path, number, "key");
        // `load_or_create` would make a key where one was lost.
        if !key_file.exists() {
            return Err(Unreadable);
        }
        let (key, _) = StateKey::load_or_create(&key_file).map_err(|_| Unreadable)?;
        let (_, bytes) = key
            .open(aad(path, number).as_bytes(), &sealed)
            .map_err(|_| Unreadable)?;
        Ok(Some(Some(bytes)))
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
                if key_file.exists() {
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

/// `<folder>/<path>.<number>.<kind>`.
fn named(folder: &Path, path: &str, number: u32, kind: &str) -> PathBuf {
    let mut name = path
        .split('/')
        .fold(folder.to_path_buf(), |at, part| at.join(part))
        .into_os_string();
    name.push(format!(".{number}.{kind}"));
    PathBuf::from(name)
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
