use std::io::Read;

use super::*;
use crate::domain::entities::migration_item::ItemId;
use crate::domain::entities::package_manifest::{
    EntryPath, ManifestEntry, PackageManifest, SUPPORTED_FORMAT_VERSION, Sha256Digest,
};
use crate::migration::packages::{
    PackageContents, PackageFile, pack, read_package, write_into_store,
};
use sha2::{Digest, Sha256};

fn limits() -> PackageLimits {
    PackageLimits {
        max_entries: 8,
        max_entry_size: 1024,
        max_total_size: 1024,
    }
}

/// A one-file package as it arrives, at `held`.
fn arrived(temp: &Path) -> (Received, PackageContents) {
    let path = EntryPath::new("config/one.json").expect("path");
    let bytes = b"{\"a\":1}".to_vec();
    let contents = PackageContents {
        manifest: PackageManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            items: vec![ItemId::new("env:one").expect("item")],
            entries: vec![ManifestEntry {
                path: path.clone(),
                size: bytes.len() as u64,
                sha256: Sha256Digest::from_bytes(Sha256::digest(&bytes).into()),
                item: ItemId::new("env:one").expect("item"),
                encrypted: false,
            }],
        },
        files: vec![PackageFile { path, bytes }],
    };
    let written =
        write_into_store(&temp.join("source"), "Laptop", &contents, None).expect("written");
    let mut stream = Vec::new();
    pack(written.dir(), &limits())
        .expect("packed")
        .read_to_end(&mut stream)
        .expect("read");
    let held = temp.join("held.stream");
    fs::write(&held, stream).expect("held");
    let received = Received {
        path: held,
        name: "Laptop".to_owned(),
    };
    (received, contents)
}

#[test]
fn a_received_stream_becomes_a_package_and_is_removed() {
    let temp = tempfile::tempdir().expect("temp");
    let (received, contents) = arrived(temp.path());
    let store = temp.path().join("store");

    let unpacked = unpack_received(&received, &store).expect("unpacked");
    assert_eq!(unpacked.package, store.join("Laptop.mxpkg"));
    assert_eq!(unpacked.stream_left, None);
    assert!(!received.path.exists());
    let read = read_package(&unpacked.package, &limits(), None).expect("readable");
    assert_eq!(read, contents);
}

#[test]
fn a_refused_stream_is_kept_and_nothing_is_added_to_the_store() {
    let temp = tempfile::tempdir().expect("temp");
    let (received, _) = arrived(temp.path());
    let store = temp.path().join("store");
    let mut bytes = fs::read(&received.path).expect("stream");
    bytes.push(0);
    fs::write(&received.path, &bytes).expect("extra byte");

    let why = unpack_received(&received, &store).expect_err("refused");
    assert!(
        why.starts_with("The received package could not be unpacked"),
        "{why}"
    );
    assert_eq!(fs::read(&received.path).expect("kept"), bytes);
    assert_eq!(fs::read_dir(&store).expect("store").count(), 0);
}
