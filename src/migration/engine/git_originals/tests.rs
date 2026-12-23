//! Every folder here is temporary.

use super::*;
use crate::migration::engine::git_files::{self, Incoming};

fn originals(temp: &Path) -> Originals {
    Originals::new(temp.join("records"), temp.join("keys"))
}

fn original<'a>(path: &'a str, bytes: Option<&'a [u8]>, sensitive: bool) -> Original<'a> {
    Original {
        path,
        bytes,
        sensitive,
    }
}

fn held(store: &Originals, path: &str) -> Vec<Option<Vec<u8>>> {
    store
        .records(path)
        .expect("records")
        .into_iter()
        .map(|record| record.expect("readable").bytes().map(<[u8]>::to_vec))
        .collect()
}

fn files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![folder.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                left.push(entry.path());
            } else {
                let relative = entry.path();
                let relative = relative.strip_prefix(folder).expect("inside");
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn the_first_record_stays_and_only_new_content_adds_one() {
    let temp = tempfile::tempdir().expect("temp");
    let store = originals(temp.path());
    let path = ".config/git/ignore";
    assert!(held(&store, path).is_empty());
    for bytes in [
        Some(&b"old"[..]),
        Some(b"old"),
        Some(b"newer"),
        Some(b"old"),
    ] {
        store.keep(original(path, bytes, false)).expect("kept");
    }
    assert_eq!(
        held(&store, path),
        [Some(b"old".to_vec()), Some(b"newer".to_vec())]
    );
    store
        .keep(original(".gitconfig", None, false))
        .expect("kept");
    store
        .keep(original(".gitconfig", None, false))
        .expect("kept");
    assert_eq!(held(&store, ".gitconfig"), [None]);
    // An empty file is not an absent one.
    store
        .keep(original(".gitconfig", Some(b""), false))
        .expect("kept");
    assert_eq!(held(&store, ".gitconfig"), [None, Some(Vec::new())]);
}

#[test]
fn a_secret_is_sealed_under_a_key_of_its_own_kept_apart() {
    let temp = tempfile::tempdir().expect("temp");
    let store = originals(temp.path());
    let path = ".gitconfig";
    for bytes in [&b"token = s3cret-one"[..], b"token = s3cret-two"] {
        store.keep(original(path, Some(bytes), true)).expect("kept");
    }
    assert_eq!(
        files(&temp.path().join("records")),
        [".gitconfig.1.sealed", ".gitconfig.2.sealed"]
    );
    assert_eq!(
        files(&temp.path().join("keys")),
        [".gitconfig.1.key", ".gitconfig.2.key"]
    );
    let read = |name: &str| fs::read(temp.path().join(name)).expect("file");
    assert!(
        !read("records/.gitconfig.1.sealed")
            .windows(6)
            .any(|w| w == b"s3cret")
    );
    assert_ne!(read("keys/.gitconfig.1.key"), read("keys/.gitconfig.2.key"));
    assert_eq!(held(&store, path)[0], Some(b"token = s3cret-one".to_vec()));

    // A record put in another's place does not open.
    fs::copy(
        temp.path().join("records/.gitconfig.2.sealed"),
        temp.path().join("records/.gitconfig.1.sealed"),
    )
    .expect("copy");
    fs::copy(
        temp.path().join("keys/.gitconfig.2.key"),
        temp.path().join("keys/.gitconfig.1.key"),
    )
    .expect("copy");
    let records = store.records(path).expect("records");
    assert_eq!(records[0], Err(Unreadable));
    assert!(records[1].is_ok());
    // A record never prints what it holds.
    let shown = format!("{records:?}");
    assert!(shown.contains("Record(18 bytes)"), "{shown}");
    assert!(!shown.contains("115, 51"), "{shown}");
}

#[test]
fn an_unreadable_record_is_left_and_the_content_kept_again() {
    let temp = tempfile::tempdir().expect("temp");
    let store = originals(temp.path());
    let secret = || original(".gitconfig", Some(&b"token = a"[..]), true);
    store.keep(secret()).expect("kept");
    fs::remove_file(temp.path().join("keys/.gitconfig.1.key")).expect("lose the key");
    assert_eq!(
        store.records(".gitconfig").expect("records"),
        [Err(Unreadable)]
    );
    assert!(!temp.path().join("keys/.gitconfig.1.key").exists());

    store.keep(secret()).expect("kept");
    assert_eq!(
        files(&temp.path().join("records")),
        [".gitconfig.1.sealed", ".gitconfig.2.sealed"]
    );
    let records = store.records(".gitconfig").expect("records");
    let good = records[1].as_ref().expect("the second record opens");
    assert_eq!(good.bytes(), Some(&b"token = a"[..]));
}

#[test]
fn one_files_records_never_sit_where_anothers_would() {
    let temp = tempfile::tempdir().expect("temp");
    let store = originals(temp.path());
    let paths = [
        ".config/git/a.1.orig/b",
        ".config/git/a",
        ".config/git/a%2Fb",
        ".config/git/a/b",
    ];
    for path in paths {
        store
            .keep(original(path, Some(path.as_bytes()), false))
            .expect("kept");
    }
    for path in paths {
        assert_eq!(
            held(&store, path),
            [Some(path.as_bytes().to_vec())],
            "{path}"
        );
    }
}

#[test]
fn a_key_left_by_an_interrupted_run_is_replaced() {
    let temp = tempfile::tempdir().expect("temp");
    let left = temp.path().join("keys/.gitconfig.1.key");
    fs::create_dir_all(left.parent().expect("parent")).expect("folder");
    let (_, _) = StateKey::load_or_create(&left).expect("key");
    let before = fs::read(&left).expect("key");
    originals(temp.path())
        .keep(original(".gitconfig", Some(b"x"), true))
        .expect("kept");
    assert_ne!(fs::read(&left).expect("key"), before);
}

#[test]
fn a_path_that_is_not_gits_names_no_record() {
    let temp = tempfile::tempdir().expect("temp");
    let store = originals(temp.path());
    for path in ["../outside", ".config/git/credentials", "C:/x"] {
        assert_eq!(store.keep(original(path, Some(b"x"), false)), Err(()));
        assert_eq!(store.records(path), Err(Unreadable));
    }
    assert!(files(temp.path()).is_empty());
}

#[test]
fn a_restore_keeps_what_it_replaces_and_a_second_run_keeps_the_originals() {
    let temp = tempfile::tempdir().expect("temp");
    let profile = temp.path().join("profile");
    fs::create_dir_all(&profile).expect("profile");
    fs::write(profile.join(".gitconfig"), "[github]\n token = mine\n").expect("file");
    let store = originals(temp.path());
    let incoming = [
        Incoming {
            path: ".gitconfig",
            bytes: b"theirs",
        },
        Incoming {
            path: ".config/git/ignore",
            bytes: b"*.log",
        },
    ];
    let run = || {
        git_files::write(&profile, &incoming, true, |o| {
            store.keep(o).map_err(|()| NotKept::Write)
        })
        .expect("written")
    };
    run();
    let mine = Some(b"[github]\n token = mine\n".to_vec());
    assert_eq!(held(&store, ".gitconfig"), std::slice::from_ref(&mine));
    assert_eq!(held(&store, ".config/git/ignore"), [None]);

    run();
    assert_eq!(held(&store, ".gitconfig"), std::slice::from_ref(&mine));

    // An edit made after the restore is kept too, and does not take the first's place.
    fs::write(profile.join(".gitconfig"), "edited").expect("edit");
    run();
    assert_eq!(held(&store, ".gitconfig"), [mine, Some(b"edited".to_vec())]);
}
