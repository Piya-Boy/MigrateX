//! Every file here is made in a temporary folder: nothing of this computer is written.

use super::*;
use crate::migration::engine::git_originals::NotKept;

type Kept = Vec<(String, Option<Vec<u8>>, bool)>;

fn put_file(profile: &Path, path: &str, text: &str) {
    let at = profile.join(path);
    fs::create_dir_all(at.parent().expect("parent")).expect("folder");
    fs::write(at, text).expect("file");
}

fn read(profile: &Path, path: &str) -> Option<String> {
    fs::read_to_string(profile.join(path)).ok()
}

fn run(profile: &Path, files: &[(&str, &str)]) -> (Result<Written, Refused>, Kept) {
    let files: Vec<Incoming<'_>> = files
        .iter()
        .map(|&(path, text)| Incoming {
            path,
            bytes: text.as_bytes(),
        })
        .collect();
    let mut kept = Kept::new();
    let result = write(profile, &files, true, |original| {
        kept.push((
            original.path.to_owned(),
            original.bytes.map(<[u8]>::to_vec),
            original.sensitive,
        ));
        Ok(())
    });
    (result, kept)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn files_are_created_replaced_after_being_kept_and_left_when_the_same() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig", "[github]\n token = old\n");
    put_file(home.path(), ".config/git/ignore", "same\n");
    put_file(home.path(), ".config/git/attributes", "old\n");
    let files = [
        (".gitconfig", "[include]\n path = .config/git/more/work\n"),
        (".config/git/ignore", "same\n"),
        (".config/git/attributes", "new\n"),
        (".config/git/more/work", "new\n"),
    ];

    let (result, kept) = run(home.path(), &files);
    assert_eq!(
        result,
        Ok(Written {
            created: names(&[".config/git/more/work"]),
            replaced: names(&[".gitconfig", ".config/git/attributes"]),
            unchanged: names(&[".config/git/ignore"]),
            failed: Vec::new(),
            not_read: Vec::new(),
        })
    );
    let held = |text: &str| Some(text.as_bytes().to_vec());
    assert_eq!(
        kept,
        [
            (
                ".gitconfig".to_owned(),
                held("[github]\n token = old\n"),
                true
            ),
            (".config/git/attributes".to_owned(), held("old\n"), false),
            (".config/git/more/work".to_owned(), None, false),
        ]
    );
    for (path, text) in files {
        assert_eq!(read(home.path(), path).as_deref(), Some(text), "{path}");
    }

    // A second run writes nothing and keeps nothing: the originals stay the originals.
    let (result, kept) = run(home.path(), &files);
    assert_eq!(result.expect("run").unchanged.len(), 4);
    assert!(kept.is_empty());
}

#[test]
fn one_path_that_is_not_gits_refuses_everything() {
    let home = tempfile::tempdir().expect("profile");
    for path in [
        ".git-credentials",
        ".config/git/credentials",
        ".config/git/CREDENTIALS",
        ".config/git/CREDEN~1",
        ".config/git/credentials.",
        ".config/git/../../evil",
        ".config/git//x",
        ".config/git",
        ".ssh/config",
        "evil",
        "C:/evil",
        "/evil",
        ".config\\git\\config",
        ".GITCONFIG",
    ] {
        let (result, kept) = run(home.path(), &[(".gitconfig", "new"), (path, "x")]);
        assert_eq!(result, Err(Refused::Path(path.to_owned())), "{path}");
        assert!(kept.is_empty());
        assert_eq!(read(home.path(), ".gitconfig"), None, "{path}");
    }
    let (result, _) = run(
        home.path(),
        &[(".config/git/a", "1"), (".config/git/A", "2")],
    );
    assert_eq!(result, Err(Refused::Path(".config/git/A".to_owned())));
}

#[test]
fn nothing_is_written_when_an_original_cannot_be_kept() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig", "old");
    let files = [
        Incoming {
            path: ".config/git/ignore",
            bytes: b"new",
        },
        Incoming {
            path: ".gitconfig",
            bytes: b"new",
        },
    ];
    let result = write(home.path(), &files, true, |original| match original.path {
        ".gitconfig" => Err(NotKept::Write),
        _ => Ok(()),
    });
    assert_eq!(
        result,
        Err(Refused::Backup(".gitconfig".to_owned(), NotKept::Write))
    );
    assert_eq!(read(home.path(), ".gitconfig").as_deref(), Some("old"));
    assert_eq!(read(home.path(), ".config/git/ignore"), None);
}

#[test]
fn a_link_or_a_folder_in_the_way_is_never_written_through() {
    let home = tempfile::tempdir().expect("profile");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    fs::create_dir_all(home.path().join(".gitconfig")).expect("folder");
    let (result, _) = run(home.path(), &[(".gitconfig", "new")]);
    assert_eq!(result, Err(Refused::Target(".gitconfig".to_owned())));

    // A junction needs no privilege, unlike a symbolic link.
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(home.path().join(".config"))
        .arg(elsewhere.path())
        .output()
        .expect("mklink");
    assert!(made.status.success(), "{made:?}");
    let (result, _) = run(home.path(), &[(".config/git/config", "new")]);
    assert_eq!(
        result,
        Err(Refused::Target(".config/git/config".to_owned()))
    );
    assert_eq!(
        fs::read_dir(elsewhere.path()).expect("list").count(),
        0,
        "nothing through the link"
    );
}

#[test]
fn a_file_that_cannot_be_replaced_is_reported_and_the_rest_are_written() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig", "old");
    let target = home.path().join(".gitconfig");
    let mut permissions = fs::metadata(&target).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&target, permissions.clone()).expect("read only");

    let (result, _) = run(
        home.path(),
        &[(".gitconfig", "new"), (".config/git/ignore", "new")],
    );
    let written = result.expect("run");
    assert_eq!(written.failed, names(&[".gitconfig"]));
    assert_eq!(written.created, names(&[".config/git/ignore"]));
    assert_eq!(read(home.path(), ".gitconfig").as_deref(), Some("old"));
    assert!(!home.path().join(".gitconfig.migratex-new").exists());

    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&target, permissions).expect("writable again");
}

#[test]
fn a_partial_file_left_by_an_interrupted_run_does_not_stop_the_next() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig.migratex-new", "half");
    let (result, _) = run(home.path(), &[(".gitconfig", "new")]);
    assert_eq!(result.expect("run").created, names(&[".gitconfig"]));
    assert!(!home.path().join(".gitconfig.migratex-new").exists());
}

#[test]
fn the_main_file_is_written_only_by_its_own_name() {
    let home = tempfile::tempdir().expect("profile");
    let (result, _) = run(home.path(), &[(".GITCONFIG", "x")]);
    assert_eq!(result, Err(Refused::Path(".GITCONFIG".to_owned())));
}

#[test]
fn only_what_git_reads_is_written() {
    let home = tempfile::tempdir().expect("profile");
    let main = format!(
        "[include]\n path = .config/git/one\n path = {}\n path = D:/old/.config/git/old\n",
        home.path()
            .join(".config/git/ABSOLUTE")
            .to_string_lossy()
            .replace('\\', "/")
    );
    let files = [
        (".config/git/two", "[a]\n b = 1\n"),
        (".gitconfig", main.as_str()),
        (".config/git/one", "[include]\n path = two\n path = one\n"),
        (".config/git/absolute", "x"),
        (".config/git/old", "x"),
        (".config/git/hooks/pre-commit", "#!/bin/sh"),
        (
            ".config/git/ignore",
            "[include]\n path = .config/git/listed\n",
        ),
        (".config/git/listed", "x"),
    ];
    let (result, kept) = run(home.path(), &files);
    let written = result.expect("written");
    assert_eq!(
        written.not_read,
        names(&[
            ".config/git/old",
            ".config/git/hooks/pre-commit",
            ".config/git/listed"
        ])
    );
    assert_eq!(written.created.len(), 5);
    assert_eq!(kept.len(), 5, "nothing is kept for what is not written");
    assert!(!home.path().join(".config/git/hooks").exists());
    assert!(read(home.path(), ".config/git/two").is_some());
}

#[test]
fn an_included_file_is_judged_as_configuration() {
    let home = tempfile::tempdir().expect("profile");
    // A setting only the configuration rules know, and the same words in a list.
    for path in [".config/git/work", ".config/git/ignore"] {
        put_file(home.path(), path, "[sendemail]\n smtpPass = abc\n");
    }
    let (_, kept) = run(
        home.path(),
        &[
            (".config/git/work", "new"),
            (".config/git/ignore", "new"),
            (".gitconfig", "[include]\n path = .config/git/work\n"),
        ],
    );
    let sensitive: Vec<bool> = kept.iter().map(|k| k.2).collect();
    assert_eq!(sensitive, [true, false, false]);
}

#[test]
fn no_path_takes_another_files_partial_name_or_differs_only_in_case() {
    let home = tempfile::tempdir().expect("profile");
    for (first, second, refused) in [
        (
            ".config/git/a.MIGRATEX-new",
            ".config/git/a",
            ".config/git/a.MIGRATEX-new",
        ),
        (
            ".config/git/\u{e9}",
            ".config/git/\u{c9}",
            ".config/git/\u{c9}",
        ),
    ] {
        let (result, _) = run(home.path(), &[(first, "1"), (second, "2")]);
        assert_eq!(result, Err(Refused::Path(refused.to_owned())));
        assert!(!home.path().join(".config").exists());
    }
}

#[test]
fn a_profile_folder_that_is_not_there_is_not_made() {
    let home = tempfile::tempdir().expect("profile");
    let gone = home.path().join("gone");
    let (result, _) = run(&gone, &[(".gitconfig", "x")]);
    assert_eq!(result, Err(Refused::NoProfile));
    assert!(!gone.exists());
}

#[test]
fn a_file_that_differs_is_replaced_only_when_allowed() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig", "old\n");
    let files = [
        Incoming {
            path: ".config/git/ignore",
            bytes: b"new",
        },
        Incoming {
            path: ".gitconfig",
            bytes: b"new",
        },
    ];
    let result = write(home.path(), &files, false, |_| panic!("nothing is kept"));
    assert_eq!(result, Err(Refused::Differs(".gitconfig".to_owned())));
    assert_eq!(read(home.path(), ".config/git/ignore"), None);
    // Without a difference there is nothing to allow.
    put_file(home.path(), ".gitconfig", "new");
    let written = write(home.path(), &files, false, |_| Ok(())).expect("written");
    assert_eq!(written.created, names(&[".config/git/ignore"]));
    assert_eq!(written.unchanged, names(&[".gitconfig"]));
}

#[test]
fn a_file_changed_after_it_was_kept_is_not_written_over() {
    let home = tempfile::tempdir().expect("profile");
    put_file(home.path(), ".gitconfig", "old");
    let files = [
        Incoming {
            path: ".gitconfig",
            bytes: b"new",
        },
        Incoming {
            path: ".config/git/ignore",
            bytes: b"new",
        },
    ];
    let written = write(home.path(), &files, true, |original| {
        // Someone saves both while the originals are being kept.
        put_file(home.path(), original.path, "theirs");
        Ok(())
    })
    .expect("ran");
    assert_eq!(written.failed, names(&[".gitconfig", ".config/git/ignore"]));
    for path in [".gitconfig", ".config/git/ignore"] {
        assert_eq!(read(home.path(), path).as_deref(), Some("theirs"), "{path}");
        assert_eq!(read(home.path(), &format!("{path}{PARTIAL}")), None);
    }
}
