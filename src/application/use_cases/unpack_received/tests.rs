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

/// Sent to a paired device whose listener unpacks what arrives.
#[test]
fn a_sent_package_lands_in_the_receivers_store() {
    use crate::infrastructure::networking::secure_channel::{client_config, server_config};
    use crate::infrastructure::networking::transfer::listener::{After, TransferListener};
    use crate::infrastructure::networking::transfer::send;
    use crate::infrastructure::security::device_identity::DeviceIdentity;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir().expect("temp");
    let (received, contents) = arrived(temp.path());
    let sender = DeviceIdentity::generate("Source").expect("identity");
    let receiver = DeviceIdentity::generate("Destination").expect("identity");
    let client = Arc::new(client_config(&sender, receiver.device_id()).expect("client"));
    let server = Arc::new(server_config(&receiver, &[sender.device_id().clone()]).expect("server"));
    let store = temp.path().join("store");
    fs::create_dir(&store).expect("store");
    let unpack_into = store.clone();
    let after: After<Result<Unpacked, String>> =
        Arc::new(move |received: &Received| unpack_received(received, &unpack_into));
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let address = socket.local_addr().expect("address");
    let listener =
        TransferListener::start(socket, server, store.clone(), Arc::new(|| u64::MAX), after)
            .expect("listener");

    let stream = File::open(&received.path).expect("packed");
    send(address, client, stream, "Laptop", &Arc::default(), None).expect("sent");
    let started = Instant::now();
    let unpacked = loop {
        if let Some(finished) = listener.next_finished() {
            break finished.expect("received").1.expect("unpacked");
        }
        assert!(started.elapsed() < Duration::from_secs(10), "nothing ended");
        std::thread::sleep(Duration::from_millis(5));
    };

    assert_eq!(unpacked.stream_left, None);
    let read = read_package(&unpacked.package, &limits(), None).expect("readable");
    assert_eq!(read, contents);
    let left: Vec<_> = fs::read_dir(&store)
        .expect("store")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(left, ["Laptop.mxpkg"]);
}
