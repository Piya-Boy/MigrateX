//! Persistence: reading and writing MigrateX's own state files.
//!
//! Operational metadata (devices, jobs, checkpoints) lives apart from migration
//! payload storage (`ARCHITECTURE.md` §14): payload storage is the folder the user
//! chooses for packages; these files belong to the app's own data folder.
//!
//! Files here are written atomically: the new contents go to a `*.tmp` file beside
//! the target, are flushed to disk, and are then renamed over the target, so a
//! crash never leaves half a file at the target's path. A crash between the write
//! and the rename leaves the `*.tmp` file behind; the next save overwrites it, and
//! readers ignore it.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Writes `contents` to `path` atomically (see the module comment). The `*.tmp`
/// file is removed when the rename fails, so a failed save leaves either the old
/// file or nothing, never a partial one.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let staging: PathBuf = append_extension(path, "tmp");
    let mut file = File::create(&staging)?;
    file.write_all(contents)?;
    file.sync_all()?;
    if let Err(e) = std::fs::rename(&staging, path) {
        let _ = std::fs::remove_file(&staging);
        return Err(e);
    }
    Ok(())
}

/// `report.txt` becomes `report.txt.tmp`; a file with no extension gains one.
fn append_extension(path: &Path, extension: &str) -> PathBuf {
    let os = std::ffi::OsStr::new(extension);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(os);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn writes_the_file_and_leaves_no_staging_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("devices.json");
        write_atomic(&path, b"{\"version\":1}").expect("write");
        assert_eq!(fs::read(&path).expect("read"), b"{\"version\":1}");
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
    }

    #[test]
    fn a_replaced_file_is_whole() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.json");
        write_atomic(&path, b"first").expect("first");
        write_atomic(&path, b"second-and-longer").expect("second");
        assert_eq!(fs::read(&path).expect("read"), b"second-and-longer");
    }

    #[test]
    fn a_failed_rename_leaves_the_old_file_and_no_staging_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A directory at the target's path: the rename cannot replace it.
        let path = dir.path().join("blocked.json");
        fs::create_dir(&path).expect("target directory");
        assert!(write_atomic(&path, b"data").is_err());
        assert!(path.is_dir(), "the target is untouched");
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
    }

    #[test]
    fn the_staging_name_ends_with_tmp() {
        assert_eq!(
            append_extension(Path::new("C:\\data\\devices.json"), "tmp"),
            PathBuf::from("C:\\data\\devices.json.tmp")
        );
        assert_eq!(
            append_extension(Path::new("C:\\data\\devices"), "tmp"),
            PathBuf::from("C:\\data\\devices.tmp")
        );
    }
}
