//! User environment variables from `HKEY_CURRENT_USER\Environment`
//! (`EnvironmentVariableTarget.User`, Microsoft Learn).
//!
//! Only the user scope, as the Scanner mockup shows ("User scope. Values with secrets
//! are masked"). The persisted variables are read, not MigrateX's own process
//! environment, which also holds whatever the launching shell added.

use crate::domain::entities::inventory::{
    ComponentKind, ComponentValue, EnvironmentComponent, Freshness, may_hold_secret,
};
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint};
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use windows_sys::Win32::System::Registry::{REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE};

use super::registry::{Hive, Key, RegistryError, View};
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
