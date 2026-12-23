//! Turning a received stream into a package of the store
//! (`docs/adr/0007-lan-transfer-protocol.md`). Unpacking restores nothing: the package
//! waits in the store for the user's approval.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use crate::domain::entities::package_manifest::PackageLimits;
use crate::infrastructure::networking::transfer::Received;
use crate::migration::packages::unpack;

/// The most entries a received package may list. The stream comes from another
/// computer, so the limit is this computer's, not the package's own.
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Unpacked {
    pub package: PathBuf,
    /// The received stream, when it could not be removed. It holds what the package
    /// holds, so the user is told.
    pub stream_left: Option<PathBuf>,
}

/// Unpacks `received` into `store` and removes the stream. A stream that is refused
/// is kept, so that sending it again does not move it again.
pub fn unpack_received(received: &Received, store: &Path) -> Result<Unpacked, String> {
    let unread = |e: std::io::Error| format!("The received file could not be read: {e}.");
    let file = File::open(&received.path).map_err(unread)?;
    // Nothing unpacked can be larger than what arrived.
    let size = file.metadata().map_err(unread)?.len();
    let limits = PackageLimits {
        max_entries: MAX_ENTRIES,
        max_entry_size: size,
        max_total_size: size,
    };
    let package = unpack(BufReader::new(file), store, &received.name, &limits)
        .map_err(|e| format!("The received package could not be unpacked: {e}."))?;
    let stream_left = fs::remove_file(&received.path)
        .is_err()
        .then(|| received.path.clone());
    Ok(Unpacked {
        package,
        stream_left,
    })
}

#[cfg(test)]
mod tests;
