//! Configuration files a scan found for a strategy that knows them (`SPEC.md` §7), and
//! what it left behind.

use std::fmt;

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    pub files: Vec<ConfigFile>,
    pub skipped: Vec<Skipped>,
    /// Settings of the source that make the application use other files than the ones
    /// read, by name.
    pub redirected: Vec<String>,
}
