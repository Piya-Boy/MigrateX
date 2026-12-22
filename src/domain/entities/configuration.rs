//! Configuration files a scan found for a strategy that knows them (`SPEC.md` §7), and
//! what it left behind.

use std::fmt;

use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::package_manifest::EntryPath;

/// One configuration file.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfigFile {
    /// Relative to the profile folder.
    pub path: EntryPath,
    pub bytes: Vec<u8>,
    /// It may hold a secret, or could not be read as what it should be
    /// (`SECURITY.md` §7.2).
    pub sensitive: bool,
}

/// Never shows the content (`SECURITY.md` §15).
impl fmt::Debug for ConfigFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigFile")
            .field("path", &self.path.as_str())
            .field("bytes", &self.bytes.len())
            .field("sensitive", &self.sensitive)
            .finish()
    }
}

/// Why something is not collected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// A credential store: never opened.
    Credentials,
    /// In the folder, but not one of the files read there.
    NotListed,
    /// Included from outside the approved places.
    OutsideFolder,
    /// A link, or reached through one.
    Link,
    TooLarge,
    Unreadable,
    /// Included, and not there.
    Missing,
    TooManyIncludes,
}

/// Something not collected. The path is as found or as written by the source: it is
/// shown to the user and never opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub path: String,
    pub why: Left,
}

/// The item offered for Git's settings.
pub const GIT_ITEM_NAME: &str = "Git user settings";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    pub files: Vec<ConfigFile>,
    pub skipped: Vec<Skipped>,
    /// Settings of the source that make the application use other files than the ones
    /// read, by name.
    pub redirected: Vec<String>,
}

impl Configuration {
    pub fn item_id() -> ItemId {
        ItemId::prefixed("config", "git")
    }

    /// Whether the source has settings to move: files read, settings kept elsewhere,
    /// or something there that could not be taken. A credential store or an unrelated
    /// file alone is none.
    pub fn has_settings(&self) -> bool {
        !self.files.is_empty() || !self.redirected.is_empty() || self.missed().next().is_some()
    }

    /// What was there to take and could not be: everything left out but credential
    /// stores and unrelated files.
    pub fn missed(&self) -> impl Iterator<Item = &Skipped> {
        self.skipped
            .iter()
            .filter(|s| !matches!(s.why, Left::Credentials | Left::NotListed))
    }

    /// Files that belong to the settings and were not read: a copy would lack them.
    pub fn unread(&self) -> impl Iterator<Item = &Skipped> {
        self.skipped.iter().filter(|s| {
            matches!(
                s.why,
                Left::Unreadable | Left::Link | Left::TooLarge | Left::TooManyIncludes
            )
        })
    }

    pub fn may_hold_secret(&self) -> bool {
        self.files.iter().any(|f| f.sensitive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credential_store_or_an_unrelated_file_alone_is_no_setting() {
        let skipped = |why| Configuration {
            skipped: vec![Skipped {
                path: "x".to_owned(),
                why,
            }],
            ..Configuration::default()
        };
        assert!(!Configuration::default().has_settings());
        assert!(!skipped(Left::Credentials).has_settings());
        assert!(!skipped(Left::NotListed).has_settings());
        for why in [
            Left::OutsideFolder,
            Left::Link,
            Left::TooLarge,
            Left::Unreadable,
            Left::Missing,
            Left::TooManyIncludes,
        ] {
            assert!(skipped(why).has_settings(), "{why:?}");
        }
        let redirected = Configuration {
            redirected: vec!["HOME".to_owned()],
            ..Configuration::default()
        };
        assert!(redirected.has_settings());
    }
}
