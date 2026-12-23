//! Git for Windows, user configuration (`QUESTIONS.md` Q-020,
//! `docs/adr/0008-git-user-configuration.md`): which files are read, which of them may
//! hold a secret, and what is left behind.
//!
//! Only files named here are opened. `.config\git\` can hold a credential store, so the
//! folder is listed and never copied. Reading changes nothing, follows no link, and
//! reports whatever it leaves.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use crate::domain::entities::configuration::{ConfigFile, Configuration, Left, Skipped};
use crate::domain::entities::inventory::may_hold_secret;
use crate::domain::entities::package_manifest::EntryPath;

/// Where Git keeps a user's configuration, relative to the profile folder.
const MAIN_FILE: &str = ".gitconfig";
const FOLDER: &str = ".config/git";
const FOLDER_FILES: [&str; 3] = ["config", "ignore", "attributes"];
/// The credential store's name in that folder, and in the profile (`git-credential-store`).
const CREDENTIALS: [&str; 2] = ["credentials", ".git-credentials"];
/// A configuration file is small text; anything larger is not one.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Included files followed, at most.
const MAX_INCLUDES: usize = 32;

/// The variables that make Git use other files than the ones read here. `env` reads an
/// environment variable of the source; `profile` is its profile folder.
pub fn redirections(env: impl Fn(&str) -> Option<String>, profile: &Path) -> Vec<&'static str> {
    let same = |a: &str, b: &Path| {
        let plain = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
        plain(a) == plain(&b.to_string_lossy())
    };
    let set = |name| env(name).filter(|value| !value.is_empty());
    let mut found = Vec::new();
    if let Some(home) = set("HOME") {
        if !same(&home, profile) {
            found.push("HOME");
        }
    } else if let (Some(drive), Some(path)) = (set("HOMEDRIVE"), set("HOMEPATH"))
        && !same(&format!("{drive}{path}"), profile)
    {
        found.push("HOMEDRIVE and HOMEPATH");
    }
    if set("XDG_CONFIG_HOME").is_some_and(|dir| !same(&dir, &profile.join(".config"))) {
        found.push("XDG_CONFIG_HOME");
    }
    if set("GIT_CONFIG_GLOBAL").is_some() {
        found.push("GIT_CONFIG_GLOBAL");
    }
    found
}

/// Reads the configuration under `profile`.
pub fn collect(profile: &Path) -> Configuration {
    let mut found = Configuration::default();
    let mut wanted: VecDeque<(String, bool)> = VecDeque::new();
    wanted.push_back((MAIN_FILE.to_owned(), false));
    wanted.extend(FOLDER_FILES.map(|name| (format!("{FOLDER}/{name}"), false)));
    list_the_rest(profile, &mut found);

    let mut seen: Vec<String> = wanted.iter().map(|(path, _)| path.clone()).collect();
    let mut includes = 0;
    while let Some((path, included)) = wanted.pop_front() {
        let file = match read(profile, &path) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                if included {
                    found.skipped.push(Skipped {
                        path,
                        why: Left::Missing,
                    });
                }
                continue;
            }
            Err(why) => {
                found.skipped.push(Skipped { path, why });
                continue;
            }
        };
        let (sensitive, named) = classify(&path, included, &file);
        for target in named {
            match resolve(&target, &path, profile) {
                Ok(next) => {
                    if seen.iter().any(|s| s.eq_ignore_ascii_case(&next)) {
                        continue;
                    }
                    includes += 1;
                    if includes > MAX_INCLUDES {
                        found.skipped.push(Skipped {
                            path: target,
                            why: Left::TooManyIncludes,
                        });
                        continue;
                    }
                    seen.push(next.clone());
                    wanted.push_back((next, true));
                }
                Err(why) => found.skipped.push(Skipped { path: target, why }),
            }
        }
        found.files.push(ConfigFile {
            path: EntryPath::new(path).expect("checked before reading"),
            bytes: file,
            sensitive,
        });
    }
    // A file reached by an include was first listed as one Git does not read by itself.
    let read: Vec<&str> = found.files.iter().map(|f| f.path.as_str()).collect();
    found.skipped.retain(|s| {
        s.why != Left::NotListed || !read.iter().any(|r| r.eq_ignore_ascii_case(&s.path))
    });
    // Git's own credential store beside the profile: said to be there, never opened.
    let stored = ".git-credentials";
    if fs::symlink_metadata(profile.join(stored)).is_ok()
        && !found.skipped.iter().any(|s| s.path == stored)
    {
        found.skipped.push(Skipped {
            path: stored.to_owned(),
            why: Left::Credentials,
        });
    }
    found
}

/// Whether the file at `path` may hold a secret, and what it includes.
fn classify(path: &str, included: bool, bytes: &[u8]) -> (bool, Vec<String>) {
    // `ignore` and `attributes` are not configuration: only their text is checked.
    let is_config = included || path == MAIN_FILE || path.ends_with("/config");
    match std::str::from_utf8(bytes) {
        Ok(text) if is_config => inspect(text),
        Ok(text) => (
            may_hold_secret("", text) || has_authorization(text),
            Vec::new(),
        ),
        Err(_) => (true, Vec::new()),
    }
}

/// Whether the file now at `path` may hold a secret. A file that is not one of the
/// names Git reads by itself is read as configuration.
pub fn may_hold_secret_at(path: &str, bytes: &[u8]) -> bool {
    let plain = FOLDER_FILES[1..]
        .iter()
        .any(|name| path.eq_ignore_ascii_case(&format!("{FOLDER}/{name}")));
    classify(path, !plain, bytes).0
}

/// Whether restore may write `path`, relative to the profile folder: the main file, or
/// a file of the folder, under the rules collection follows. A package is untrusted.
pub fn restorable(path: &str) -> bool {
    path == MAIN_FILE || folder_file(&path.split('/').collect::<Vec<_>>()).is_ok()
}

/// Which of `files` (path, content) Git would read once they are under `profile`: the
/// files it reads by name, and those that their includes, followed from one another,
/// name. The rest may sit in the folder and do anything a setting elsewhere points
/// them at, so restore leaves them.
pub fn read_by_git(files: &[(&str, &[u8])], profile: &Path) -> Vec<bool> {
    let named = |path: &str| {
        path == MAIN_FILE
            || FOLDER_FILES
                .iter()
                .any(|name| path.eq_ignore_ascii_case(&format!("{FOLDER}/{name}")))
    };
    let mut read: Vec<bool> = files.iter().map(|&(path, _)| named(path)).collect();
    let mut next: Vec<(usize, bool)> = (0..files.len())
        .filter(|&i| read[i])
        .map(|i| (i, false))
        .collect();
    while let Some((index, included)) = next.pop() {
        let (path, bytes) = files[index];
        for target in classify(path, included, bytes).1 {
            let Ok(target) = resolve(&target, path, profile) else {
                continue;
            };
            let found = files
                .iter()
                .position(|(other, _)| other.eq_ignore_ascii_case(&target));
            if let Some(found) = found.filter(|&i| !read[i]) {
                read[found] = true;
                next.push((found, true));
            }
        }
    }
    read
}

/// Whether `parts`, a path from the profile folder, name a file of the folder that may
/// be read or written.
fn folder_file(parts: &[&str]) -> Result<(), Left> {
    if parts.iter().any(|part| is_credentials(part)) {
        return Err(Left::Credentials);
    }
    let inside = parts.len() > 2
        && parts[0].eq_ignore_ascii_case(".config")
        && parts[1].eq_ignore_ascii_case("git");
    // A short name such as `CREDEN~1` would open the credential store.
    if !inside || parts.iter().any(|part| part.contains('~')) {
        return Err(Left::OutsideFolder);
    }
    // Refuses `..`, empty parts, and the spellings Windows reads as another name
    // (`credentials.`, streams).
    EntryPath::new(parts.join("/")).map_err(|_| Left::OutsideFolder)?;
    Ok(())
}

/// Names what else the folder holds, without opening any of it.
fn list_the_rest(profile: &Path, found: &mut Configuration) {
    let folder = profile.join(".config").join("git");
    if !is_real_folder(&profile.join(".config")) || !is_real_folder(&folder) {
        return;
    }
    let Ok(entries) = fs::read_dir(&folder) else {
        found.skipped.push(Skipped {
            path: FOLDER.to_owned(),
            why: Left::Unreadable,
        });
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !FOLDER_FILES.iter().any(|f| f.eq_ignore_ascii_case(name)))
        .collect();
    names.sort();
    found.skipped.extend(names.into_iter().map(|name| Skipped {
        why: match is_credentials(&name) {
            true => Left::Credentials,
            false => Left::NotListed,
        },
        path: format!("{FOLDER}/{name}"),
    }));
}

fn is_credentials(name: &str) -> bool {
    CREDENTIALS.iter().any(|c| c.eq_ignore_ascii_case(name))
}

fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// The bytes of the file at `path` under `profile`; `None` when there is none.
fn read(profile: &Path, path: &str) -> Result<Option<Vec<u8>>, Left> {
    let mut at = profile.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        at.push(part);
        let found = match fs::symlink_metadata(&at) {
            Ok(found) => found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Left::Unreadable),
        };
        let kind = found.file_type();
        if kind.is_symlink() {
            return Err(Left::Link);
        }
        let last = index + 1 == parts.len();
        if last != kind.is_file() {
            return Err(Left::Unreadable);
        }
    }
    let file = File::open(&at).map_err(|_| Left::Unreadable)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Left::Unreadable)?;
    match bytes.len() as u64 > MAX_FILE_BYTES {
        true => Err(Left::TooLarge),
        false => Ok(Some(bytes)),
    }
}

/// The profile-relative path an include names, when it is a file of the approved folder.
fn resolve(target: &str, from: &str, profile: &Path) -> Result<String, Left> {
    let target = target.replace('\\', "/");
    let home = profile.to_string_lossy().replace('\\', "/");
    let home = home.trim_end_matches('/');
    let joined = if let Some(rest) = target.strip_prefix("~/") {
        rest.to_owned()
    } else if target
        .get(..home.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(home))
        && target[home.len()..].starts_with('/')
    {
        target[home.len() + 1..].to_owned()
    } else if target.starts_with('~') || target.starts_with('/') || target.contains(':') {
        return Err(Left::OutsideFolder);
    } else {
        match from.rsplit_once('/') {
            Some((folder, _)) => format!("{folder}/{target}"),
            None => target.clone(),
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or(Left::OutsideFolder)?;
            }
            part => parts.push(part),
        }
    }
    // The main file is read whether or not it is included.
    if let [only] = parts[..]
        && only.eq_ignore_ascii_case(MAIN_FILE)
    {
        return Ok(MAIN_FILE.to_owned());
    }
    folder_file(&parts)?;
    Ok(parts.join("/"))
}

/// An HTTP authorization value written out, under whatever key. Git's files only: in
/// a variable such as `PATH`, "Basic " is a product's name.
fn has_authorization(text: &str) -> bool {
    ["Bearer ", "Basic "]
        .iter()
        .any(|start| text.contains(start))
}

/// Git settings whose names look like a secret's and are not: a program, a key's
/// identifier, a display choice. Their values are still checked.
const PLAIN_KEYS: [&str; 6] = [
    "askPass",
    "signingKey",
    "singleKey",
    "defaultKeyCommand",
    "showSignature",
    "verifySignatures",
];

/// Whether the setting `key` = `value` may hold a secret.
fn secret_setting(key: &str, value: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let plain = PLAIN_KEYS.iter().any(|k| k.eq_ignore_ascii_case(key));
    let header = lower.contains("extraheader");
    let proxy = lower.contains("proxy") && value.contains('@');
    let name = if plain { "" } else { key };
    header || proxy || may_hold_secret(name, value) || has_authorization(value)
}

/// Whether a configuration file may hold a secret, and the files it includes. Anything
/// this does not understand makes the file sensitive.
fn inspect(text: &str) -> (bool, Vec<String>) {
    let mut sensitive = false;
    let mut includes = Vec::new();
    let mut section = String::new();
    let mut lines = text.strip_prefix('\u{feff}').unwrap_or(text).lines();
    while let Some(line) = lines.next() {
        let mut line = line.trim().to_owned();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let Some(end) = header_end(header) else {
                return (true, includes);
            };
            let inside = &header[..end];
            // A subsection can be a URL with its token: `[url "https://user:x@host/"]`.
            sensitive |= may_hold_secret("", inside) || has_authorization(inside);
            section = inside
                .split(|c: char| c.is_whitespace() || c == '.' || c == '"')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            line = header[end + 1..].trim().to_owned();
            if line.is_empty() || line.starts_with(['#', ';']) {
                continue;
            }
        }
        // A trailing backslash continues the value on the next line, but not one inside
        // a comment.
        while !has_comment(&line) && line.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
        {
            line.pop();
            line.push_str(lines.next().unwrap_or_default());
        }
        let (key, value) = line.split_once('=').unwrap_or((line.as_str(), ""));
        let key = key.split(['#', ';']).next().unwrap_or_default().trim();
        let named = key.starts_with(|c: char| c.is_ascii_alphabetic())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        let Some(value) = unquote(value).filter(|_| named) else {
            return (true, includes);
        };
        sensitive |= secret_setting(key, &value);
        let includes_it = matches!(section.as_str(), "include" | "includeif");
        if includes_it && key.eq_ignore_ascii_case("path") && !value.is_empty() {
            includes.push(value);
        }
    }
    (sensitive, includes)
}

/// Where the `]` closing a section header is, outside its quoted subsection.
fn header_end(header: &str) -> Option<usize> {
    let mut quoted = false;
    let mut escaped = false;
    header.char_indices().find_map(|(at, c)| {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            ']' if !quoted => return Some(at),
            _ => {}
        }
        None
    })
}

/// Whether a comment starts in `line`, outside quotes.
fn has_comment(line: &str) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    line.chars().any(|c| {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            '#' | ';' => return !quoted,
            _ => {}
        }
        false
    })
}

/// A value without its quotes and comment; `None` when a quote is left open.
fn unquote(raw: &str) -> Option<String> {
    let mut value = String::new();
    let mut quoted = false;
    let mut chars = raw.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => value.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            }),
            '#' | ';' if !quoted => break,
            other => value.push(other),
        }
    }
    (!quoted).then(|| value.trim_end().to_owned())
}

#[cfg(test)]
mod tests;
