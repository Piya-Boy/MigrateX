//! Each plugin's isolated storage: one folder per plugin under a root kept apart from
//! the application's own data (`SECURITY.md` §9.1). The folder is named by the
//! plugin's id, which `Plugin::new` accepts only as a safe folder name, so it is
//! always a direct child of the root. Created on install; removed with everything in
//! it on uninstall (Plugins mockup: "its isolated storage is removed").
//!
//! Removal uses `std::fs::remove_dir_all`, which removes a symbolic link or junction
//! itself and never what it points to. The Rust 1.96.0 documentation says it protects
//! against symlink races on most platforms and names Miri and Redox OS as the
//! exceptions. Read-only files are removed too. Choosing the root is the caller's
//! (item 16).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::entities::plugin::Plugin;

pub struct PluginStorage {
    root: PathBuf,
}

impl PluginStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The plugin's folder: `root/<id>`.
    pub fn folder(&self, plugin: &Plugin) -> PathBuf {
        self.root.join(plugin.id())
    }

    /// Creates the plugin's empty folder, and the root if needed. A folder already
    /// there is refused (`AlreadyExists`): it may hold another install's data, and the
    /// user decides what happens to it.
    pub fn create(&self, plugin: &Plugin) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.root)?;
        let folder = self.folder(plugin);
        fs::create_dir(&folder)?;
        Ok(folder)
    }

    /// Removes the plugin's folder and everything in it. A folder that is not there
    /// has nothing to remove.
    pub fn remove(&self, plugin: &Plugin) -> io::Result<()> {
        match fs::remove_dir_all(self.folder(plugin)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::plugin::{
        PluginOrigin, PluginRelease, PluginRuntime, PluginSettings, PluginSource, ReleaseChannel,
        ResourceLimits,
    };

    fn plugin(id: &str) -> Plugin {
        Plugin::new(
            id,
            "Fixture",
            PluginRuntime::WebAssembly,
            PluginRelease {
                version: "1.0.0".to_owned(),
                permissions: vec![],
                dependencies: vec![],
                origin: PluginOrigin {
                    source: PluginSource::LocalFile,
                    signature_valid: false,
                },
            },
            PluginSettings {
                channel: ReleaseChannel::Stable,
                limits: ResourceLimits::new(10, 64).expect("in range"),
            },
        )
        .expect("valid plugin")
    }

    #[test]
    fn each_plugin_gets_its_own_folder_under_the_root() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path().join("plugins"));
        let a = storage.create(&plugin("db-dump")).expect("created");
        let b = storage.create(&plugin("x_1.2")).expect("created");
        assert_eq!(a, storage.root().join("db-dump"));
        assert_eq!(b.parent(), Some(storage.root()));
        assert!(a.is_dir() && b.is_dir());
        assert_eq!(fs::read_dir(&a).expect("listed").count(), 0);
    }

    #[test]
    fn an_existing_folder_is_not_taken_over() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let folder = storage.create(&plugin("db-dump")).expect("created");
        fs::write(folder.join("data.bin"), b"kept").expect("written");
        let again = storage.create(&plugin("db-dump")).expect_err("exists");
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(folder.join("data.bin")).expect("read"), b"kept");
    }

    #[test]
    fn removing_deletes_only_that_plugins_folder() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let gone = storage.create(&plugin("db-dump")).expect("created");
        fs::create_dir(gone.join("cache")).expect("created");
        fs::write(gone.join("cache").join("a.bin"), b"x").expect("written");
        let kept = storage.create(&plugin("other")).expect("created");
        storage.remove(&plugin("db-dump")).expect("removed");
        assert!(!gone.exists());
        assert!(kept.is_dir());
        storage
            .remove(&plugin("db-dump"))
            .expect("nothing left to remove");
    }

    #[test]
    fn a_failed_removal_is_reported() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        // A file where the plugin's folder should be: not a folder, so not removed.
        fs::write(storage.folder(&plugin("db-dump")), b"x").expect("written");
        assert!(storage.remove(&plugin("db-dump")).is_err());
        assert!(storage.folder(&plugin("db-dump")).is_file());
    }

    #[test]
    fn read_only_files_are_removed_too() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = PluginStorage::new(temp.path());
        let folder = storage.create(&plugin("db-dump")).expect("created");
        let file = folder.join("pack.idx");
        fs::write(&file, b"x").expect("written");
        let mut permissions = fs::metadata(&file).expect("metadata").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).expect("read-only");
        storage.remove(&plugin("db-dump")).expect("removed");
        assert!(!folder.exists());
    }

    #[cfg(windows)]
    fn junction(link: &Path, to: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(to)
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "mklink /J failed");
    }

    /// A junction inside a plugin's folder, or in place of it, is removed as a link:
    /// the folder it points to keeps its files.
    #[cfg(windows)]
    #[test]
    fn removing_never_follows_a_junction() {
        let temp = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("temp dir");
        fs::write(outside.path().join("user.txt"), b"user data").expect("written");
        let storage = PluginStorage::new(temp.path());

        let folder = storage.create(&plugin("db-dump")).expect("created");
        junction(&folder.join("link"), outside.path());
        storage.remove(&plugin("db-dump")).expect("removed");
        assert!(!folder.exists());

        junction(&storage.folder(&plugin("db-dump")), outside.path());
        storage.remove(&plugin("db-dump")).expect("removed");
        assert!(!storage.folder(&plugin("db-dump")).exists());

        assert_eq!(
            fs::read(outside.path().join("user.txt")).expect("still there"),
            b"user data"
        );
    }
}
