use super::super::tests::{contents, entry, limits, passphrase};
use super::*;

/// A written package of one plain and one encrypted entry.
fn written(temp: &Path) -> (PathBuf, PackageContents) {
    let package = contents(vec![
        entry("config/one.json", "env:one", b"{\"a\":1}", false),
        entry("secrets/two.bin", "env:two", b"value", true),
    ]);
    let written = write_into_store(
        &temp.join("source"),
        "Laptop",
        &package,
        Some(&passphrase("correct horse battery staple")),
    )
    .expect("written");
    (written.dir().to_owned(), package)
}

fn packed(dir: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    pack(dir, &limits())
        .expect("packed")
        .read_to_end(&mut bytes)
        .expect("read");
    bytes
}

/// The stream with its table rewritten by `change`.
fn retabled(stream: &[u8], change: impl FnOnce(&mut Vec<Value>)) -> Vec<u8> {
    let length = u32::from_be_bytes(stream[..4].try_into().expect("length")) as usize;
    let mut table: Vec<Value> = serde_json::from_slice(&stream[4..4 + length]).expect("table");
    change(&mut table);
    let table = Value::Array(table).to_string().into_bytes();
    let length_new = (table.len() as u32).to_be_bytes().to_vec();
    [length_new, table, stream[4 + length..].to_vec()].concat()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("folder")
        .map(|e| e.expect("entry").file_name().into_string().expect("name"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_package_survives_the_round_trip_beside_what_is_there() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, package) = written(temp.path());
    // A file the manifest does not name stays behind.
    fs::write(dir.join("notes.txt"), "private").expect("stray");
    let stream = packed(&dir);
    let store = temp.path().join("store");

    let first = unpack(stream.as_slice(), &store, "Laptop", &limits()).expect("unpacked");
    // The same entries encrypted anew: the manifest is the same, the bytes are not.
    let (other, _) = written(&temp.path().join("other"));
    let other = packed(&other);
    let second = unpack(other.as_slice(), &store, "Laptop", &limits()).expect("another");
    assert_eq!(names(&store), ["Laptop (2).mxpkg", "Laptop.mxpkg"]);
    for folder in [first, second] {
        let read = read_package(
            &folder,
            &limits(),
            Some(&passphrase("correct horse battery staple")),
        )
        .expect("readable");
        assert_eq!(read.manifest, package.manifest);
        assert!(!folder.join("notes.txt").exists());
    }
}

/// A sender that never read the result sends the same stream again.
#[test]
fn a_stream_already_unpacked_is_not_unpacked_twice() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, _) = written(temp.path());
    let stream = packed(&dir);
    let store = temp.path().join("store");
    let go = || unpack(stream.as_slice(), &store, "Laptop", &limits()).expect("unpacked");

    let first = go();
    assert_eq!(go(), first);
    assert_eq!(names(&store), ["Laptop.mxpkg"]);

    // A copy with one byte changed is not that package.
    let entry = first.join("config/one.json");
    fs::write(&entry, b"{\"a\":2}").expect("changed");
    let second = go();
    assert_eq!(second, store.join("Laptop (2).mxpkg"));
    // Found past the first name, and past a name that is free again.
    assert_eq!(go(), second);
    fs::remove_dir_all(&first).expect("removed");
    assert_eq!(go(), second);
    assert_eq!(names(&store), ["Laptop (2).mxpkg"]);
}

#[test]
fn the_stream_reads_the_same_from_any_offset_in_any_step() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, _) = written(temp.path());
    let whole = packed(&dir);
    let mut stream = pack(&dir, &limits()).expect("packed");
    for from in [0, 3, 4, whole.len() / 2, whole.len() - 1, whole.len()] {
        stream.seek(SeekFrom::Start(from as u64)).expect("seek");
        let mut read = Vec::new();
        let mut step = [0; 7];
        loop {
            let got = stream.read(&mut step).expect("read");
            if got == 0 {
                break;
            }
            read.extend_from_slice(&step[..got]);
        }
        assert_eq!(read, &whole[from..], "from {from}");
    }
    assert_eq!(
        stream.seek(SeekFrom::End(0)).expect("end"),
        whole.len() as u64
    );
}

#[test]
fn a_stream_that_is_not_the_manifests_package_leaves_nothing() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, _) = written(temp.path());
    let good = packed(&dir);
    let store = temp.path().join("store");

    let mut flipped = good.clone();
    let at = flipped
        .windows(7)
        .position(|w| w == b"{\"a\":1}")
        .expect("the plain entry");
    flipped[at + 5] = b'2';

    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("a changed entry", flipped),
        ("cut short", good[..good.len() - 1].to_vec()),
        ("too long", [good.as_slice(), b"x"].concat()),
        (
            "a path out of the folder",
            retabled(&good, |t| t[3][0] = json!("../evil")),
        ),
        (
            "a manifest under another name",
            retabled(&good, |t| t[0][0] = json!("other.json")),
        ),
        (
            "an extra row",
            retabled(&good, |t| t.push(json!(["extra", 0]))),
        ),
        ("a missing row", retabled(&good, |t| drop(t.pop()))),
        (
            "an oversized salt file",
            retabled(&good, |t| t[2][1] = json!(MAX_CRYPTO_METADATA_BYTES + 1)),
        ),
        (
            "an entry of another size",
            retabled(&good, |t| t[3][1] = json!(8)),
        ),
        ("not a table", [&[0, 0, 0, 2][..], b"{}"].concat()),
        ("a huge table", u32::MAX.to_be_bytes().to_vec()),
    ];
    for (what, stream) in cases {
        let result = unpack(stream.as_slice(), &store, "Laptop", &limits());
        assert!(result.is_err(), "{what}");
        assert!(names(&store).is_empty(), "{what}: {:?}", names(&store));
    }
    for name in ["", "a/b", "..", "CON"] {
        assert!(
            unpack(good.as_slice(), &store, name, &limits()).is_err(),
            "{name:?}"
        );
    }
    assert!(names(&store).is_empty());
}

/// A size the manifest decides is refused from the table, before a byte of it is
/// written.
#[test]
fn a_table_size_unlike_the_manifest_is_refused_from_the_table() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, _) = written(temp.path());
    let good = packed(&dir);
    let store = temp.path().join("store");
    for (row, size) in [
        (2, MAX_CRYPTO_METADATA_BYTES + 1),
        (3, 1 << 40),
        (4, 1 << 40),
    ] {
        let stream = retabled(&good, |t| t[row][1] = json!(size));
        let refused = unpack(stream.as_slice(), &store, "Laptop", &limits());
        assert!(
            matches!(
                refused,
                Err(PackageReadError::Stream(
                    "the received file table does not match the package's manifest"
                ))
            ),
            "row {row}: {refused:?}"
        );
    }
}

#[test]
fn a_package_that_changed_since_it_was_written_is_not_packed() {
    let temp = tempfile::tempdir().expect("temp");
    let (dir, _) = written(temp.path());
    fs::write(dir.join("config/one.json"), "longer than before").expect("changed");
    assert!(matches!(
        pack(&dir, &limits()),
        Err(PackageReadError::EntrySizeMismatch(_))
    ));
    fs::write(dir.join("config/one.json"), "{\"a\":2}").expect("same length");
    assert!(matches!(
        pack(&dir, &limits()),
        Err(PackageReadError::HashMismatch(_))
    ));
    fs::remove_file(dir.join("config/one.json")).expect("removed");
    assert!(matches!(
        pack(&dir, &limits()),
        Err(PackageReadError::EntryMissing(_))
    ));
}

/// The whole path: packed, sent to a paired device, unpacked and read back.
#[test]
fn a_package_arrives_readable_over_the_pinned_channel() {
    use crate::infrastructure::networking::secure_channel::{client_config, server_config};
    use crate::infrastructure::networking::transfer::{Session, receive, send};
    use crate::infrastructure::security::device_identity::DeviceIdentity;
    use std::sync::Arc;

    let temp = tempfile::tempdir().expect("temp");
    let (dir, package) = written(temp.path());
    let sender = DeviceIdentity::generate("Source").expect("identity");
    let receiver = DeviceIdentity::generate("Destination").expect("identity");
    let client = Arc::new(client_config(&sender, receiver.device_id()).expect("client"));
    let server = Arc::new(server_config(&receiver, &[sender.device_id().clone()]).expect("server"));
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let address = listener.local_addr().expect("address");
    let held = temp.path().to_owned();
    let taken = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        receive(stream, server, &held, &|| u64::MAX, &mut Session::default()).expect("received")
    });

    let stream = pack(&dir, &limits()).expect("packed");
    send(address, client, stream, "Laptop", &Arc::default(), None).expect("sent");
    let received = taken.join().expect("thread");
    let file = File::open(&received.path).expect("stream");
    let folder =
        unpack(file, &temp.path().join("store"), &received.name, &limits()).expect("unpacked");
    let read = read_package(
        &folder,
        &limits(),
        Some(&passphrase("correct horse battery staple")),
    )
    .expect("readable");
    assert_eq!(read.manifest, package.manifest);
}
