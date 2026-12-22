//! Every file here is made in a temporary folder: nothing of this computer's Git is read.

use super::*;
use std::path::PathBuf;

fn put(profile: &Path, path: &str, text: &str) {
    let at = profile.join(path);
    fs::create_dir_all(at.parent().expect("parent")).expect("folder");
    fs::write(at, text).expect("file");
}

fn paths(found: &Configuration) -> Vec<&str> {
    found.files.iter().map(|f| f.path.as_str()).collect()
}

fn why(found: &Configuration, path: &str) -> Option<Left> {
    found.skipped.iter().find(|s| s.path == path).map(|s| s.why)
}

fn profile() -> tempfile::TempDir {
    tempfile::tempdir().expect("profile")
}

#[test]
fn the_named_files_are_read_and_the_rest_of_the_folder_is_only_listed() {
    let home = profile();
    assert!(collect(home.path()).files.is_empty());
    assert!(collect(home.path()).skipped.is_empty());

    put(
        home.path(),
        ".gitconfig",
        "[user]\n\tname = Ada\n\temail = a@b.c\n",
    );
    put(
        home.path(),
        ".config/git/config",
        "[core]\n autocrlf = true\n",
    );
    put(home.path(), ".config/git/ignore", "*.log\n");
    put(home.path(), ".config/git/attributes", "*.bin binary\n");
    put(
        home.path(),
        ".config/git/credentials",
        "https://u:hunter2@host\n",
    );
    put(home.path(), ".config/git/notes.txt", "mine");
    put(home.path(), ".git-credentials", "https://u:hunter2@host\n");

    let found = collect(home.path());
    assert_eq!(
        paths(&found),
        [
            ".gitconfig",
            ".config/git/config",
            ".config/git/ignore",
            ".config/git/attributes"
        ]
    );
    assert!(found.files.iter().all(|f| !f.sensitive), "{found:?}");
    assert_eq!(why(&found, ".git-credentials"), Some(Left::Credentials));
    assert_eq!(
        why(&found, ".config/git/credentials"),
        Some(Left::Credentials)
    );
    assert_eq!(why(&found, ".config/git/notes.txt"), Some(Left::NotListed));
    assert!(
        found
            .files
            .iter()
            .all(|f| !f.bytes.windows(7).any(|w| w == b"hunter2"))
    );
}

#[test]
fn a_setting_that_may_hold_a_secret_marks_the_file() {
    for text in [
        "[url \"https://me:abc123@host/\"]\n insteadOf = gh:\n",
        "[url \"https://abc123@host/\"] insteadOf = gh:",
        "[sendemail]\n smtpPass = abc\n",
        "[http \"https://host/\"]\n extraHeader = X-Key: abc\n",
        "[http]\n proxy = me:abc@proxy:8080\n",
        "[github]\n token = abc\n",
        "[x]\n clientSecret = abc\n",
        "[x]\n apiKey = abc\n",
        "[x]\n privateKey = abc\n",
        "[a]\n b = c ; C:\\dir\\\n token = abc\n",
        "[x]\n y = ghu_0123456789\n",
        "[x]\n y = ghr_0123456789\n",
        "[core]\n askPass = https://me:abc@host\n",
        "[alias]\n p = !curl -H 'Authorization: Bearer abc' x\n",
        "[x]\n y = ghp_0123456789\n",
        "[core]\n editor = \"unclosed\n",
        "not a setting at all\n",
        "[broken\n",
        "[a]\n b = one \\\n two https://me:abc@host\n",
    ] {
        let home = profile();
        put(home.path(), ".gitconfig", text);
        assert!(collect(home.path()).files[0].sensitive, "{text:?}");
    }
    for text in [
        "",
        "# a comment\n; another\n[core]\n askPass = /bin/ask # not a secret\n bare\n",
        "[alias]\n lg = log --format=\"%h #%s\" \\\n  --graph\n",
        "[credential]\n helper = manager\n",
        "[user]\n signingKey = ABCD1234\n[log]\n showSignature = true\n",
        "\u{feff}[core] eol = lf\n[include]\n",
    ] {
        let home = profile();
        put(home.path(), ".gitconfig", text);
        assert!(!collect(home.path()).files[0].sensitive, "{text:?}");
    }
    let home = profile();
    fs::write(home.path().join(".gitconfig"), [0xff, 0xfe, 0x00]).expect("bytes");
    assert!(collect(home.path()).files[0].sensitive, "not text");
    put(home.path(), ".config/git/ignore", "https://me:abc@host\n");
    assert!(collect(home.path()).files[1].sensitive);
}

#[test]
fn includes_are_followed_only_inside_the_folder() {
    let home = profile();
    let at = |p: &str| home.path().join(p).to_string_lossy().into_owned();
    put(
        home.path(),
        ".gitconfig",
        &format!(
            "[include]\n path = ~/.config/git/work\n path = .config/git/relative\n\
             path = \"{}\"\n path = .config/git/absent\n path = other\n\
             path = ~/.config/git/../../secret\n path = ~bob/x\n path = /etc/x\n\
             path = D:/x\n path = ~/.config/git/CREDENTIALS\n\
             path = ~/.config/git/credentials.\n path = ~/.config/git/CREDEN~1\n\
             [includeIf \"gitdir:~/w/\"]\n path = .config/git/conditional\n",
            at(".config/git/absolute").replace('\\', "/")
        ),
    );
    for name in ["work", "relative", "absolute", "conditional"] {
        put(home.path(), &format!(".config/git/{name}"), "[a]\n b = 1\n");
    }
    // An included file includes, relative to itself, and back again.
    put(
        home.path(),
        ".config/git/work",
        "[include]\n path = deeper\n path = work\n token = 1\n",
    );
    put(home.path(), ".config/git/deeper", "[a]\n b = 2\n");
    put(home.path(), "other", "x");
    put(home.path(), "secret", "x");
    put(
        home.path(),
        ".config/git/credentials",
        "https://u:hunter2@host",
    );

    let found = collect(home.path());
    assert_eq!(
        paths(&found),
        [
            ".gitconfig",
            ".config/git/work",
            ".config/git/relative",
            ".config/git/absolute",
            ".config/git/conditional",
            ".config/git/deeper"
        ]
    );
    for (path, expected) in [
        (".config/git/absent", Left::Missing),
        ("other", Left::OutsideFolder),
        ("~/.config/git/../../secret", Left::OutsideFolder),
        ("~bob/x", Left::OutsideFolder),
        ("/etc/x", Left::OutsideFolder),
        ("D:/x", Left::OutsideFolder),
        ("~/.config/git/CREDENTIALS", Left::Credentials),
        ("~/.config/git/credentials.", Left::OutsideFolder),
        ("~/.config/git/CREDEN~1", Left::OutsideFolder),
    ] {
        assert_eq!(why(&found, path), Some(expected), "{path}");
    }
    assert!(found.files[1].sensitive, "the included file's own setting");
    let read = paths(&found);
    let left: Vec<&str> = found.skipped.iter().map(|s| s.path.as_str()).collect();
    assert!(left.iter().all(|path| !read.contains(path)), "{left:?}");

    // Including the main file back is nothing left out.
    put(
        home.path(),
        ".config/git/config",
        "[include]\n path = ~/.gitconfig\n path = ../../.GITCONFIG\n",
    );
    let found = collect(home.path());
    assert_eq!(why(&found, "~/.gitconfig"), None);
    assert_eq!(why(&found, "../../.GITCONFIG"), None);
}

#[test]
fn a_section_name_ends_at_any_white_space() {
    let home = profile();
    put(
        home.path(),
        ".gitconfig",
        "[includeIf\t\"gitdir:~/w/\"]\n path = .config/git/work\n",
    );
    put(home.path(), ".config/git/work", "[a]\n b = 1\n");
    assert_eq!(
        paths(&collect(home.path())),
        [".gitconfig", ".config/git/work"]
    );
}

#[test]
fn includes_stop_at_the_limit() {
    let home = profile();
    let list: String = (0..=MAX_INCLUDES)
        .map(|i| format!(" path = .config/git/{i}\n"))
        .collect();
    put(home.path(), ".gitconfig", &format!("[include]\n{list}"));
    let found = collect(home.path());
    let too_many: Vec<_> = found
        .skipped
        .iter()
        .filter(|s| s.why == Left::TooManyIncludes)
        .collect();
    assert_eq!(too_many.len(), 1);
}

#[test]
fn a_link_or_an_oversized_file_is_not_read() {
    let home = profile();
    let elsewhere = profile();
    put(elsewhere.path(), "git/config", "[a]\n b = 1\n");
    put(home.path(), ".gitconfig", "");
    fs::write(
        home.path().join(".gitconfig"),
        vec![b'#'; MAX_FILE_BYTES as usize + 1],
    )
    .expect("large");
    assert_eq!(
        why(&collect(home.path()), ".gitconfig"),
        Some(Left::TooLarge)
    );

    // A junction needs no privilege, unlike a symbolic link.
    let junction: PathBuf = home.path().join(".config");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(elsewhere.path())
        .output()
        .expect("mklink");
    assert!(made.status.success(), "{made:?}");
    let found = collect(home.path());
    assert!(found.files.is_empty());
    assert_eq!(why(&found, ".config/git/config"), Some(Left::Link));
    assert!(found.skipped.iter().all(|s| s.why != Left::NotListed));
}

#[test]
fn a_file_shows_no_content_when_printed() {
    let home = profile();
    put(home.path(), ".gitconfig", "[github]\n token = hunter2\n");
    assert!(!format!("{:?}", collect(home.path())).contains("hunter2"));
}

#[test]
fn settings_that_move_gits_files_are_reported() {
    let profile = Path::new("C:\\Users\\ada");
    let with = |set: &[(&str, &str)]| {
        redirections(
            |name| {
                set.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| (*v).to_owned())
            },
            profile,
        )
    };
    assert!(with(&[]).is_empty());
    assert!(
        with(&[
            ("HOME", "c:/users/ADA/"),
            ("HOMEDRIVE", "D:"),
            ("HOMEPATH", "\\x"),
            ("XDG_CONFIG_HOME", "C:\\Users\\ada\\.config"),
            ("GIT_CONFIG_GLOBAL", ""),
        ])
        .is_empty()
    );
    assert!(with(&[("HOMEDRIVE", "C:"), ("HOMEPATH", "\\Users\\ada")]).is_empty());
    assert_eq!(with(&[("HOME", "D:\\ada")]), ["HOME"]);
    assert_eq!(
        with(&[("HOMEDRIVE", "H:"), ("HOMEPATH", "\\")]),
        ["HOMEDRIVE and HOMEPATH"]
    );
    assert_eq!(
        with(&[("XDG_CONFIG_HOME", "D:\\cfg"), ("GIT_CONFIG_GLOBAL", "x")]),
        ["XDG_CONFIG_HOME", "GIT_CONFIG_GLOBAL"]
    );
}
