//! Writes Git's settings on the destination (`docs/adr/0008-git-user-configuration.md`,
//! `SPEC.md` §9: back up before overwriting).
//!
//! A package is untrusted: every path is checked before anything is written, only the
//! files Git reads by name and those they include are written, and no link is
//! followed. The state of each file it is about
//! to change, or its absence, is handed to the caller to keep first; if one cannot be
//! kept, nothing is written. A file is
//! written beside its place and renamed over it, so it is never half written. A file
//! that already holds the new bytes is left alone, which makes a second run after an
//! interruption safe: it neither writes that file again nor keeps the new bytes as the
//! original.

use crate::migration::engine::git_originals::NotKept;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::migration::strategies::git;

/// Added to a file's name while it is written beside its place.
const PARTIAL: &str = ".migratex-new";

/// A file to write, by its path from the profile folder.
pub struct Incoming<'a> {
    pub path: &'a str,
    pub bytes: &'a [u8],
}

/// A file about to be replaced or made, as it is now.
pub struct Original<'a> {
    pub path: &'a str,
    /// `None` when there is no file yet.
    pub bytes: Option<&'a [u8]>,
    /// It may hold a secret, so a copy of it must be encrypted (`SECURITY.md` §6.1).
    pub sensitive: bool,
}

/// Why nothing was written.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// A path that is not one of Git's, that two files share, or that a partial file
    /// would take.
    Path(String),
    /// The profile folder is not there.
    NoProfile,
    /// What is at this place is a link, not a file, or cannot be read.
    Target(String),
    /// The caller could not keep the file's present state.
    Backup(String, NotKept),
    /// A file holds other bytes, and replacing was not allowed.
    Differs(String),
}

/// What happened to each file. The restore is complete only when `failed` and
/// `not_read` are empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub created: Vec<String>,
    pub replaced: Vec<String>,
    /// Already held the new bytes.
    pub unchanged: Vec<String>,
    pub failed: Vec<String>,
    /// Not written: Git would not read it where it would sit.
    pub not_read: Vec<String>,
}

/// Refuses a set of paths that must not be written, before anything is read.
pub fn check_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), Refused> {
    let mut seen = HashSet::new();
    for path in paths {
        // Windows names ignore case, beyond ASCII too, as the manifest's check does.
        let name = path.to_lowercase();
        if name.ends_with(PARTIAL) || !git::restorable(path) || !seen.insert(name) {
            return Err(Refused::Path(path.to_owned()));
        }
    }
    Ok(())
}

/// What [`write`] would create, replace, leave as it is and not write, from reading
/// the destination only. Nothing fails here; a refusal is the one `write` would give.
pub fn inspect(profile: &Path, files: &[Incoming<'_>]) -> Result<Written, Refused> {
    let (found, not_read) = look(profile, files)?;
    let mut would = Written {
        not_read,
        ..Written::default()
    };
    for (file, current) in found {
        let path = file.path.to_owned();
        match current {
            None => would.created.push(path),
            Some(held) if held == file.bytes => would.unchanged.push(path),
            Some(_) => would.replaced.push(path),
        }
    }
    Ok(would)
}

/// The files Git would read, each with what the destination holds now, and the paths
/// of the rest.
type Looked<'f, 'a> = (Vec<(&'f Incoming<'a>, Option<Vec<u8>>)>, Vec<String>);

/// Checks every path and reads the destination; [`write`] and [`inspect`] share it,
/// so what the user is shown is what would be written.
fn look<'f, 'a>(profile: &Path, files: &'f [Incoming<'a>]) -> Result<Looked<'f, 'a>, Refused> {
    // Folders are made below it, never it.
    if !profile.is_dir() {
        return Err(Refused::NoProfile);
    }
    check_paths(files.iter().map(|file| file.path))?;
    let incoming: Vec<(&str, &[u8])> = files.iter().map(|f| (f.path, f.bytes)).collect();
    let read = git::read_by_git(&incoming, profile);
    let mut not_read = Vec::new();
    let mut found = Vec::with_capacity(files.len());
    for (file, read) in files.iter().zip(read) {
        if !read {
            not_read.push(file.path.to_owned());
            continue;
        }
        let current =
            current(profile, file.path).map_err(|()| Refused::Target(file.path.to_owned()))?;
        found.push((file, current));
    }
    Ok((found, not_read))
}

/// Writes `files` under `profile`. `keep` records each file's state before any of
/// them changes. A file that holds other bytes is replaced only when `replace` is
/// set (the user's Overwrite resolution); otherwise nothing is kept or written. A
/// file that changes after it was read is left as it is and counted as failed.
pub fn write(
    profile: &Path,
    files: &[Incoming<'_>],
    replace: bool,
    mut keep: impl FnMut(Original<'_>) -> Result<(), NotKept>,
) -> Result<Written, Refused> {
    let (found, not_read) = look(profile, files)?;
    let mut written = Written {
        not_read,
        ..Written::default()
    };
    let differs = found
        .iter()
        .find(|(file, current)| current.as_deref().is_some_and(|held| held != file.bytes));
    if let Some((file, _)) = differs.filter(|_| !replace) {
        return Err(Refused::Differs(file.path.to_owned()));
    }
    for (file, current) in &found {
        if current.as_deref() != Some(file.bytes) {
            keep(Original {
                path: file.path,
                bytes: current.as_deref(),
                sensitive: current
                    .as_ref()
                    .is_some_and(|bytes| git::may_hold_secret_at(file.path, bytes)),
            })
            .map_err(|why| Refused::Backup(file.path.to_owned(), why))?;
        }
    }
    for (file, current) in found {
        let path = file.path.to_owned();
        if current.as_deref() == Some(file.bytes) {
            written.unchanged.push(path);
        } else if put(profile, file, current.as_deref()).is_err() {
            written.failed.push(path);
        } else if current.is_some() {
            written.replaced.push(path);
        } else {
            written.created.push(path);
        }
    }
    Ok(written)
}

/// The bytes at `path` under `profile`, `None` when nothing is there. An error when
/// something is there that must not be written over: a link on the way, a folder in
/// the file's place, or a file that cannot be read.
fn current(profile: &Path, path: &str) -> Result<Option<Vec<u8>>, ()> {
    let mut at = profile.to_path_buf();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        at.push(part);
        let kind = match fs::symlink_metadata(&at) {
            Ok(found) => found.file_type(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        if kind.is_symlink() || parts.peek().is_some() != kind.is_dir() {
            return Err(());
        }
    }
    fs::read(&at).map(Some).map_err(|_| ())
}

/// Writes one file beside its place and renames it over, unless what is there is no
/// longer `expected`.
fn put(profile: &Path, file: &Incoming<'_>, expected: Option<&[u8]>) -> io::Result<()> {
    let target: PathBuf = file
        .path
        .split('/')
        .fold(profile.to_path_buf(), |at, part| at.join(part));
    // `current` saw no link among the folders that exist; the rest are made here.
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut name = target.clone().into_os_string();
    name.push(PARTIAL);
    let partial = PathBuf::from(name);
    // Left by an interrupted run, if anything: removing a link removes the link, not
    // its file, and `create_new` fails if something is still there.
    let _ = fs::remove_file(&partial);
    let result = File::create_new(&partial)
        .and_then(|mut out| {
            out.write_all(file.bytes)?;
            out.sync_all()
        })
        .and_then(|()| match current(profile, file.path) {
            Ok(held) if held.as_deref() == expected => fs::rename(&partial, &target),
            _ => Err(io::Error::other("changed while restoring")),
        });
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

#[cfg(test)]
mod tests;
