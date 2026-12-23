//! User environment variables from `HKEY_CURRENT_USER\Environment`
//! (`EnvironmentVariableTarget.User`, Microsoft Learn).
//!
//! Only the user scope, as the Scanner mockup shows ("User scope. Values with secrets
//! are masked"). The persisted variables are read, not MigrateX's own process
//! environment, which also holds whatever the launching shell added.
//!
//! [`UserEnvironment`] restores variables on the destination (ADR 0005). It does not
//! notify running programs of the change (`WM_SETTINGCHANGE`); see the roadmap.

use crate::domain::entities::inventory::{
    ComponentKind, ComponentValue, EnvironmentComponent, Freshness, may_hold_secret,
};
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint};
use crate::platform::abstraction::{PlatformCapability, PlatformError, StoreError, VariableStore};

use windows_sys::Win32::System::Registry::{REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE};

use super::registry::{Hive, Key, RegistryError, View, WriteKey};
use super::{FingerprintBytes, entry_problem, platform_error};

const USER_ENVIRONMENT: &str = "Environment";

/// One variable as stored. A value that is not text cannot be checked for secrets, so it
/// is treated as sensitive: the check errs toward masking.
pub fn to_component(name: String, value: ComponentValue) -> EnvironmentComponent {
    let sensitive = match value.text() {
        Some(text) => may_hold_secret(&name, text),
        None => true,
    };
    EnvironmentComponent {
        kind: ComponentKind::EnvironmentVariable,
        // Windows variable names are case-insensitive: `Path` and `PATH` are one.
        key: name.to_lowercase(),
        name,
        version: None,
        value: Some(value),
        sensitive,
        freshness: Freshness::Current,
    }
}

/// A stored value with its registry type kept, so it can be restored as it was:
/// `REG_EXPAND_SZ` stays expandable. A string that would not read back unchanged, and
/// any other type, stays as raw data.
pub fn to_value(kind: REG_VALUE_TYPE, bytes: Vec<u8>) -> ComponentValue {
    let text = match kind {
        REG_SZ | REG_EXPAND_SZ => exact_text(&bytes),
        _ => None,
    };
    match (kind, text) {
        (REG_SZ, Some(text)) => ComponentValue::Text(text),
        (REG_EXPAND_SZ, Some(text)) => ComponentValue::Expandable(text),
        (native_type, _) => ComponentValue::Raw { native_type, bytes },
    }
}

/// The text in UTF-16LE `bytes`, only when writing it back gives the same string: an
/// even byte count, no NUL before the trailing terminators, and valid UTF-16. Anything
/// else would lose data if read as text.
fn exact_text(bytes: &[u8]) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    if units.contains(&0) {
        return None;
    }
    String::from_utf16(&units).ok()
}

/// The registry type and data for `value`, as `RegSetValueExW` stores it: UTF-16LE
/// with one terminating NUL. Text holding NUL is refused, since it would read back
/// shorter. Raw data is refused: it is kept only so nothing is reinterpreted, and
/// restoring it is not supported.
pub fn from_value(value: &ComponentValue) -> Result<(REG_VALUE_TYPE, Vec<u8>), &'static str> {
    let (kind, text) = match value {
        ComponentValue::Text(text) => (REG_SZ, text),
        ComponentValue::Expandable(text) => (REG_EXPAND_SZ, text),
        ComponentValue::Raw { .. } => return Err("a value that is not text cannot be restored"),
    };
    if text.contains('\0') {
        return Err("the value contains a NUL character");
    }
    let bytes = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    Ok((kind, bytes))
}

/// The destination's persisted user variables in `HKEY_CURRENT_USER\Environment`.
pub struct UserEnvironment {
    key: WriteKey,
    /// Tells running programs about a change: the real broadcast, or a stand-in in
    /// tests, which must never reach the user's desktop.
    notify: fn() -> bool,
}

impl UserEnvironment {
    /// Opens the user's environment key to read and set values.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by the restore flow (item 16)")
    )]
    pub fn open() -> Result<Self, StoreError> {
        match WriteKey::open_current_user(USER_ENVIRONMENT) {
            Ok(Some(key)) => Ok(Self {
                key,
                notify: super::system::broadcast_environment_change,
            }),
            Ok(None) => Err(StoreError(
                "the user environment key does not exist".to_owned(),
            )),
            Err(e) => Err(store_error("open the user environment", e)),
        }
    }

    #[cfg(test)]
    fn on(key: WriteKey, notify: fn() -> bool) -> Self {
        Self { key, notify }
    }
}

impl VariableStore for UserEnvironment {
    fn read_variable(&self, name: &str) -> Result<Option<ComponentValue>, StoreError> {
        let value = self
            .key
            .value(name)
            .map_err(|e| store_error("read the variable", e))?;
        Ok(value.map(|(kind, bytes)| to_value(kind, bytes)))
    }

    fn write_variable(&mut self, name: &str, value: &ComponentValue) -> Result<(), StoreError> {
        let (kind, bytes) = from_value(value).map_err(|e| StoreError(e.to_owned()))?;
        self.key
            .set(name, kind, &bytes)
            .map_err(|e| store_error("write the variable", e))
    }

    fn remove_variable(&mut self, name: &str) -> Result<(), StoreError> {
        self.key
            .delete(name)
            .map_err(|e| store_error("remove the variable", e))
    }

    fn announce_changes(&mut self) -> Result<(), StoreError> {
        if (self.notify)() {
            Ok(())
        } else {
            Err(StoreError(
                "running programs were not told about the change".to_owned(),
            ))
        }
    }
}

/// A message naming the action and the cause, never the value (`SECURITY.md` §15).
fn store_error(action: &str, e: RegistryError) -> StoreError {
    let cause = match e {
        RegistryError::Win32(code) => format!("Windows error {code}"),
        RegistryError::TooLarge => "the value is too large".to_owned(),
        RegistryError::InvalidName => "the name is empty or contains a NUL character".to_owned(),
    };
    StoreError(format!("could not {action}: {cause}"))
}

/// Reads every user variable, unexpanded (`%USERPROFILE%` stays as written), with its
/// value type. Failing to open or list the key fails the whole read; a variable that
/// cannot be read is reported as unreadable.
pub fn user_environment() -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
    let error = |e| platform_error(PlatformCapability::InspectEnvironment, e);
    let Some(key) = Key::open(Hive::CurrentUser, USER_ENVIRONMENT, View::Bits64).map_err(error)?
    else {
        return Ok(Findings::complete(Vec::new()));
    };
    let mut components = Vec::new();
    let mut unreadable = Vec::new();
    for raw in key.value_names().map_err(error)? {
        // The unnamed default value is not a variable.
        if raw.is_empty() {
            continue;
        }
        // A name that is not valid UTF-16 cannot be recreated as written.
        let read = String::from_utf16(&raw)
            .map_err(|_| RegistryError::InvalidName)
            .and_then(|name| Ok((name, key.value_named(&raw)?)));
        match read {
            Ok((name, Some((kind, bytes)))) => {
                components.push(to_component(name, to_value(kind, bytes)));
            }
            // Deleted since it was listed: no longer a variable.
            Ok((_, None)) => {}
            Err(e) => unreadable.push(entry_problem("a user variable", e)),
        }
    }
    Ok(Findings {
        found: components,
        unreadable,
    })
}

/// What the environment scan depends on: whether the key exists, the time it or any of
/// its values was last modified (`RegQueryInfoKeyW`), and its value names, so an added
/// or deleted variable changes the fingerprint even if the time did not. Any read
/// failure fails the fingerprint, and the area is then rescanned.
pub fn fingerprint() -> Result<Fingerprint, PlatformError> {
    let error = |e| platform_error(PlatformCapability::InspectEnvironment, e);
    let mut bytes = FingerprintBytes::default();
    let Some(key) = Key::open(Hive::CurrentUser, USER_ENVIRONMENT, View::Bits64).map_err(error)?
    else {
        bytes.missing();
        return Ok(bytes.finish());
    };
    let time = key.stamp().map_err(error)?.written;
    let names = key.value_names().map_err(error)?;
    bytes.present(names.len());
    bytes.time(time);
    for name in names {
        bytes.name(&name);
    }
    Ok(bytes.finish())
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Registry::{REG_BINARY, REG_DWORD, REG_MULTI_SZ};

    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn text(value: &str) -> ComponentValue {
        ComponentValue::Text(value.to_owned())
    }

    /// A store on a private hive in a temporary folder, never the user's registry.
    /// Fields drop in declaration order, so the hive is unloaded before its folder is
    /// removed; a folder removed first would fail on the loaded files and stay behind.
    struct Fixture {
        store: UserEnvironment,
        _dir: tempfile::TempDir,
    }

    fn fixture_store() -> Fixture {
        let dir = tempfile::tempdir().expect("temp dir");
        let key = WriteKey::private_hive(&dir.path().join("environment.hive")).expect("hive");
        Fixture {
            store: UserEnvironment::on(key, || true),
            _dir: dir,
        }
    }

    /// What this marks is refused without authorization and sealed in the package.
    #[test]
    fn a_token_under_a_harmless_name_is_sensitive() {
        let value = ComponentValue::Text("ghp_x".to_owned());
        assert!(to_component("GH".to_owned(), value).sensitive);
    }

    #[test]
    fn values_are_written_and_read_back_with_their_type() {
        let mut fixture = fixture_store();
        let store = &mut fixture.store;
        assert_eq!(store.read_variable("EDITOR"), Ok(None));
        let path = ComponentValue::Expandable(r"%USERPROFILE%\bin;C:\Tools".to_owned());
        for (name, value) in [
            ("Path", path),
            ("EDITOR", text("code")),
            ("EMPTY", text("")),
        ] {
            store.write_variable(name, &value).expect("written");
            assert_eq!(store.read_variable(name), Ok(Some(value)), "{name}");
        }
        // Names match without regard to case, as Windows matches them.
        assert_eq!(store.read_variable("editor"), Ok(Some(text("code"))));
        store
            .write_variable("editor", &text("vim"))
            .expect("written");
        assert_eq!(store.read_variable("EDITOR"), Ok(Some(text("vim"))));
    }

    #[test]
    fn variables_are_removed_for_rollback() {
        let mut fixture = fixture_store();
        let store = &mut fixture.store;
        store
            .write_variable("EDITOR", &text("code"))
            .expect("written");
        store.write_variable("LANG", &text("th")).expect("written");
        store.remove_variable("editor").expect("removed");
        assert_eq!(store.read_variable("EDITOR"), Ok(None));
        assert_eq!(store.read_variable("LANG"), Ok(Some(text("th"))));
        // Removing a variable that is not set is not an error.
        store.remove_variable("EDITOR").expect("already absent");
        let error = store.remove_variable("").expect_err("default value");
        assert_eq!(
            error.0,
            "could not remove the variable: the name is empty or contains a NUL character"
        );
    }

    #[test]
    fn values_that_cannot_be_stored_exactly_are_refused() {
        let mut fixture = fixture_store();
        let store = &mut fixture.store;
        let raw = ComponentValue::Raw {
            native_type: REG_DWORD,
            bytes: vec![1, 0, 0, 0],
        };
        for value in [raw, text("a\0b")] {
            assert!(store.write_variable("X", &value).is_err());
        }
        let long = text(&"x".repeat(40 * 1024));
        let error = store
            .write_variable("X", &long)
            .expect_err("over the size cap");
        assert_eq!(
            error.0,
            "could not write the variable: the value is too large"
        );
        assert!(store.write_variable("A\0B", &text("v")).is_err());
        assert_eq!(store.read_variable("X"), Ok(None));
        // Windows refuses a value name over 16,383 characters; the error is reported.
        let name = "N".repeat(20_000);
        let error = store
            .write_variable(&name, &text("v"))
            .expect_err("refused");
        assert!(
            error
                .0
                .starts_with("could not write the variable: Windows error"),
            "{error}"
        );
    }

    /// Opens the real user key with the store's rights and only reads: no elevation is
    /// needed. Run by hand with `--ignored`; it never writes.
    #[test]
    #[ignore = "reads the host registry"]
    fn host_user_environment_opens_without_elevation() {
        let store = UserEnvironment::open().expect("opened with query and set-value rights");
        store.read_variable("PATH").expect("readable");
    }

    #[test]
    fn a_failed_broadcast_is_reported() {
        let dir = tempfile::tempdir().expect("temp dir");
        let key = WriteKey::private_hive(&dir.path().join("environment.hive")).expect("hive");
        let mut store = UserEnvironment::on(key, || false);
        assert_eq!(
            store.announce_changes(),
            Err(StoreError(
                "running programs were not told about the change".to_owned()
            ))
        );
        drop(store);
        let mut fixture = fixture_store();
        assert_eq!(fixture.store.announce_changes(), Ok(()));
    }

    /// Sends the real `WM_SETTINGCHANGE` broadcast, as the Environment Variables
    /// dialog does on OK. It changes no value. Run by hand with `--ignored`.
    #[test]
    #[ignore = "broadcasts to the host desktop"]
    fn host_environment_change_is_broadcast() {
        assert!(super::super::system::broadcast_environment_change());
    }

    #[test]
    fn stored_text_ends_with_one_terminator() {
        assert_eq!(
            from_value(&text("ab")),
            Ok((REG_SZ, vec![b'a', 0, b'b', 0, 0, 0]))
        );
        assert_eq!(
            from_value(&ComponentValue::Expandable("%A%".to_owned())).map(|(k, _)| k),
            Ok(REG_EXPAND_SZ)
        );
        assert_eq!(from_value(&text("")), Ok((REG_SZ, vec![0, 0])));
    }

    #[test]
    fn variable_keys_ignore_case() {
        let path = to_component("Path".to_owned(), text(r"C:\Tools"));
        let upper = to_component("PATH".to_owned(), text(r"C:\Tools"));
        assert_eq!(path.key, upper.key);
        assert_eq!(path.name, "Path");
    }

    #[test]
    fn variables_are_masked_by_name_or_value() {
        let path = to_component("Path".to_owned(), text(r"C:\Tools"));
        assert!(!path.sensitive);
        assert_eq!(path.display_value(), Some(r"C:\Tools"));
        assert_eq!(path.kind, ComponentKind::EnvironmentVariable);

        let token = to_component("GITHUB_TOKEN".to_owned(), text("fixture"));
        assert!(token.sensitive);
        assert_eq!(token.display_value(), None);

        let url = to_component("DATABASE_URL".to_owned(), text("postgres://u:p@db/app"));
        assert!(url.sensitive);
    }

    #[test]
    fn value_types_are_kept() {
        let path = r"%USERPROFILE%\bin";
        assert_eq!(to_value(REG_SZ, utf16(path)), text(path));
        assert_eq!(
            to_value(REG_EXPAND_SZ, utf16(path)),
            ComponentValue::Expandable(path.to_owned())
        );
        for kind in [REG_DWORD, REG_BINARY, REG_MULTI_SZ] {
            assert_eq!(
                to_value(kind, vec![1, 0, 0, 0]),
                ComponentValue::Raw {
                    native_type: kind,
                    bytes: vec![1, 0, 0, 0]
                }
            );
        }
    }

    #[test]
    fn strings_that_would_not_read_back_unchanged_stay_raw() {
        let raw = |kind, bytes: Vec<u8>| ComponentValue::Raw {
            native_type: kind,
            bytes,
        };
        // A normal value with its terminator is text.
        let mut terminated = utf16(r"C:\Tools");
        terminated.extend([0, 0]);
        assert_eq!(to_value(REG_SZ, terminated), text(r"C:\Tools"));
        // A lone surrogate is not valid UTF-16.
        let surrogate = vec![0x00, 0xD8, 0x41, 0x00];
        assert_eq!(to_value(REG_SZ, surrogate.clone()), raw(REG_SZ, surrogate));
        // Text after an embedded NUL would be cut off.
        let mut embedded = utf16("a");
        embedded.extend([0, 0]);
        embedded.extend(utf16("hidden"));
        assert_eq!(
            to_value(REG_EXPAND_SZ, embedded.clone()),
            raw(REG_EXPAND_SZ, embedded)
        );
        // An odd byte count would drop the last byte.
        let odd = vec![0x41, 0x00, 0x42];
        assert_eq!(to_value(REG_SZ, odd.clone()), raw(REG_SZ, odd));
    }

    #[test]
    fn data_that_is_not_text_is_kept_and_masked() {
        let raw = to_component("Odd".to_owned(), to_value(REG_BINARY, vec![7, 8]));
        assert_eq!(raw.name, "Odd");
        assert!(raw.sensitive);
        assert_eq!(raw.display_value(), None);
        assert!(raw.value.is_some());
    }

    /// Reads the real registry, so it never runs by default. Run by hand:
    /// `cargo test host_environment -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the host registry"]
    fn host_environment_lists_user_variables() {
        let findings = user_environment().expect("read user environment");
        assert!(findings.unreadable.is_empty());
        let variables = findings.found;
        assert!(variables.iter().all(|v| !v.name.is_empty()));
        let count = |f: fn(&ComponentValue) -> bool| {
            variables
                .iter()
                .filter(|v| v.value.as_ref().is_some_and(f))
                .count()
        };
        eprintln!(
            "{} user variables, {} masked; {} text, {} expandable, {} raw",
            variables.len(),
            variables.iter().filter(|v| v.sensitive).count(),
            count(|v| matches!(v, ComponentValue::Text(_))),
            count(|v| matches!(v, ComponentValue::Expandable(_))),
            count(|v| matches!(v, ComponentValue::Raw { .. })),
        );
    }
}
