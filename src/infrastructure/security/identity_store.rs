//! This installation's pairing identity at rest (`SECURITY.md` §5.3, §6.1, §15;
//! roadmap item 4, the credential-storage hand-off from the pairing session).
//!
//! One sealed file per folder, `identity.state`, holding the name, the
//! self-signed certificate DER and the PKCS#8 private key DER. The seal is the
//! same AES-256-GCM scheme as the queue's state (`state_crypto`): a locally
//! generated key file beside the state file, a nonce counter carried forward so
//! no nonce repeats under one key, and `write_atomic` so a failed save leaves
//! the previous identity whole. What that defends, and what it cannot: the key
//! file sits beside the state file, so software running as this user can open
//! both; the seal stops corruption, a casual hand edit, and a file copied to
//! another machine, and `SECURITY.md` §5.3 says no more than that.
//!
//! The private key is never logged, never in an error message and never in
//! `Debug` output. Reading back is strict, like the other stores: the version
//! must be 1, every field present, the hex fields well formed, and the parts
//! must rebuild through `DeviceIdentity::from_der_parts`; one bad part refuses
//! the whole file, which then stays in place. A stored key and certificate that
//! do not belong together are not caught here — the bytes rebuild without
//! proving the pair — and such an identity fails every handshake instead, since
//! each peer checks the session's signature against the certificate it pinned.
//! Tampering with this file can therefore break this installation's identity
//! but cannot mint one another device trusts. A refused file is never replaced
//! by a freshly generated identity behind the user's back — every peer that
//! pinned the old fingerprint would silently lose trust — so generating needs an
//! explicit step after the error is shown.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::infrastructure::persistence::write_atomic;
use crate::infrastructure::security::device_identity::{DeviceIdentity, DeviceIdentityError};
use crate::infrastructure::security::state_crypto::{StateCryptoError, StateKey};

const VERSION: u64 = 1;
const FILE_NAME: &str = "identity.state";
const KEY_FILE_NAME: &str = "identity.state.key";

/// Why the identity file cannot be used. Never carries key material or contents.
#[derive(Debug)]
pub enum IdentityStoreError {
    /// The file or the key file could not be read or written.
    Io(String),
    /// The identity file is not valid JSON.
    NotJson,
    /// The file names a version this build does not read.
    UnknownVersion(String),
    /// The key file does not match this format.
    Key(StateCryptoError),
    /// The state file is not authentic under its key.
    NotAuthentic(StateCryptoError),
    /// The file is well formed but its parts do not rebuild an identity.
    Corrupt(&'static str),
    /// A new identity could not be generated.
    Generate(String),
}

impl fmt::Display for IdentityStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the identity file cannot be used: {e}"),
            Self::NotJson => f.write_str("the identity file is not valid JSON"),
            Self::UnknownVersion(v) => write!(
                f,
                "the identity file names version {v}; this build reads version {VERSION}"
            ),
            Self::Key(e) => write!(f, "the identity key cannot be used: {e}"),
            Self::NotAuthentic(e) => {
                write!(f, "the identity file is not authentic under its key: {e}")
            }
            Self::Corrupt(why) => write!(f, "the identity file is not usable: {why}"),
            Self::Generate(e) => write!(f, "a new identity could not be generated: {e}"),
        }
    }
}

impl std::error::Error for IdentityStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Key(e) | Self::NotAuthentic(e) => Some(e),
            _ => None,
        }
    }
}

/// The identity file of one folder: a key file beside it and the sealed identity.
pub struct IdentityStore {
    path: PathBuf,
    key: StateKey,
    /// The nonce counter: the highest the loaded file used, or the last save's.
    /// Sealing never repeats a nonce under one key.
    counter: u64,
}

impl fmt::Debug for IdentityStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdentityStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl IdentityStore {
    /// Opens the store of `folder`, reading or creating its key file.
    pub fn new(folder: impl Into<PathBuf>) -> Result<Self, IdentityStoreError> {
        let path = folder.into().join(FILE_NAME);
        let (key, _) = StateKey::load_or_create(&path.with_file_name(KEY_FILE_NAME))
            .map_err(IdentityStoreError::Key)?;
        Ok(Self {
            path,
            key,
            counter: 0,
        })
    }

    /// The state file's path, for messages and the wiring.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl From<std::io::Error> for IdentityStoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl IdentityStore {
    /// Seals and writes `identity` atomically, replacing any earlier file.
    pub fn save(&mut self, identity: &DeviceIdentity) -> Result<(), IdentityStoreError> {
        let file = serde_json::json!({
            "version": VERSION,
            "name": identity.name(),
            "certificate_der": hex_encode(identity.certificate_der()),
            "key_pkcs8": hex_encode(&identity.private_key_pkcs8()),
        });
        let (counter, sealed) = self
            .key
            .seal_over(
                &self.path,
                self.counter,
                FILE_NAME.as_bytes(),
                file.to_string().as_bytes(),
            )
            .map_err(IdentityStoreError::NotAuthentic)?;
        self.counter = counter;
        write_atomic(&self.path, &sealed)?;
        Ok(())
    }

    /// Reads the file: `Ok(None)` on the first run, when it does not exist. A
    /// file that does not open or parse stays in place and is reported.
    pub fn load(&mut self) -> Result<Option<DeviceIdentity>, IdentityStoreError> {
        let sealed = match std::fs::read(&self.path) {
            Ok(sealed) => sealed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let (counter, plain) = self
            .key
            .open(FILE_NAME.as_bytes(), &sealed)
            .map_err(IdentityStoreError::NotAuthentic)?;
        self.counter = counter;
        decode(&plain).map(Some)
    }

    /// The identity for this installation: the stored one when the file exists,
    /// otherwise a freshly generated identity saved under `name`. A file that
    /// exists but is refused is reported, never replaced: a new identity would
    /// silently drop every peer's pinned trust, so replacing is the user's
    /// explicit step after the error is shown.
    pub fn load_or_create(
        &mut self,
        name: impl Into<String>,
    ) -> Result<DeviceIdentity, IdentityStoreError> {
        match self.load()? {
            Some(identity) => Ok(identity),
            None => {
                let identity = DeviceIdentity::generate(name).map_err(|e| match e {
                    DeviceIdentityError::EmptyName => {
                        IdentityStoreError::Corrupt("the identity name is empty")
                    }
                    other => IdentityStoreError::Generate(other.to_string()),
                })?;
                self.save(&identity)?;
                Ok(identity)
            }
        }
    }
}

// --- encoding ---

fn decode(plain: &[u8]) -> Result<DeviceIdentity, IdentityStoreError> {
    let file: serde_json::Value =
        serde_json::from_slice(plain).map_err(|_| IdentityStoreError::NotJson)?;
    if file.get("version").and_then(serde_json::Value::as_u64) != Some(VERSION) {
        let shown = match file.get("version") {
            Some(serde_json::Value::Number(n)) => n.to_string(),
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "nothing".to_owned(),
        };
        return Err(IdentityStoreError::UnknownVersion(shown));
    }
    let name =
        file.get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or(IdentityStoreError::Corrupt(
                "the name is missing or not text",
            ))?;
    let certificate_der = file
        .get("certificate_der")
        .and_then(serde_json::Value::as_str)
        .ok_or(IdentityStoreError::Corrupt(
            "the certificate is missing or not text",
        ))
        .and_then(|text| {
            hex_decode(text).ok_or(IdentityStoreError::Corrupt("the certificate is not hex"))
        })?;
    let key_pkcs8 = file
        .get("key_pkcs8")
        .and_then(serde_json::Value::as_str)
        .ok_or(IdentityStoreError::Corrupt(
            "the key is missing or not text",
        ))
        .and_then(|text| {
            hex_decode(text).ok_or(IdentityStoreError::Corrupt("the key is not hex"))
        })?;
    DeviceIdentity::from_der_parts(name, key_pkcs8, certificate_der).map_err(|e| match e {
        DeviceIdentityError::EmptyName => IdentityStoreError::Corrupt("the identity name is empty"),
        other => IdentityStoreError::Corrupt(leak_reason(&other)),
    })
}

/// The `&'static str` reasons `from_der_parts` can produce, as stable text. The
/// error itself carries no key bytes (`device_identity`), so this is a mapping,
/// not a filter.
fn leak_reason(e: &DeviceIdentityError) -> &'static str {
    match e {
        DeviceIdentityError::EmptyName => "the identity name is empty",
        DeviceIdentityError::Key(_) => "the private key does not load",
        DeviceIdentityError::Certificate(_) => "the certificate does not load",
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks_exact(2) {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        out.push((high << 4) | low);
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, IdentityStore) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = IdentityStore::new(dir.path()).expect("store");
        (dir, store)
    }

    /// Writes `json` sealed under the store's own key, as a previous build might.
    fn write_sealed(dir: &tempfile::TempDir, json: &str) {
        let key_path = dir.path().join(KEY_FILE_NAME);
        let (key, _) = StateKey::load_or_create(&key_path).expect("key");
        let (_, sealed) = key
            .seal(0, FILE_NAME.as_bytes(), json.as_bytes())
            .expect("seal");
        std::fs::write(dir.path().join(FILE_NAME), sealed).expect("write");
    }

    #[test]
    fn the_identity_survives_a_reopen_including_its_private_key() {
        let (dir, mut store) = store();
        let created = store.load_or_create("This PC").expect("create");

        let mut reopened = IdentityStore::new(dir.path()).expect("store");
        let read = reopened.load().expect("load").expect("stored");
        assert_eq!(read.device_id(), created.device_id());
        assert_eq!(read.fingerprint_hex(), created.fingerprint_hex());
        assert_eq!(read.private_key_pkcs8(), created.private_key_pkcs8());
    }

    #[test]
    fn a_first_run_with_no_file_returns_none_and_leaves_nothing_behind() {
        let (dir, mut store) = store();
        assert!(store.path().ends_with(FILE_NAME));
        assert!(store.load().expect("load").is_none());
        assert!(!dir.path().join(FILE_NAME).exists());
    }

    #[test]
    fn a_refused_file_stays_in_place_and_is_not_replaced() {
        let (dir, mut store) = store();
        store.load_or_create("This PC").expect("create");
        let path = dir.path().join(FILE_NAME);

        // One flipped byte: the seal no longer opens.
        let mut sealed = std::fs::read(&path).expect("read");
        let last = sealed.len() - 1;
        sealed[last] ^= 0xff;
        std::fs::write(&path, &sealed).expect("write");

        let mut reopened = IdentityStore::new(dir.path()).expect("store");
        assert!(matches!(
            reopened.load(),
            Err(IdentityStoreError::NotAuthentic(_))
        ));
        // `load_or_create` reports the refusal instead of generating a new
        // identity that would drop every peer's pinned trust.
        assert!(reopened.load_or_create("This PC").is_err());
        assert_eq!(std::fs::read(&path).expect("read"), sealed);
    }

    #[test]
    fn an_unknown_version_is_refused_by_name() {
        let (dir, mut store) = store();
        write_sealed(&dir, r#"{"version": 9, "name": "x"}"#);
        match store.load() {
            Err(IdentityStoreError::UnknownVersion(shown)) => assert_eq!(shown, "9"),
            other => panic!("expected UnknownVersion, got {other:?}"),
        }
    }

    #[test]
    fn a_file_without_text_parts_is_refused() {
        let (dir, mut store) = store();
        write_sealed(&dir, r#"{"version": 1, "name": "x"}"#);
        match store.load() {
            Err(IdentityStoreError::Corrupt(reason)) => {
                assert!(reason.contains("certificate"), "{reason}");
            }
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn the_debug_form_shows_the_path_and_nothing_secret() {
        let (_dir, store) = store();
        let shown = format!("{store:?}");
        assert!(shown.contains("identity.state"), "{shown}");
        assert!(shown.contains(".."), "{shown}");
        assert!(!shown.contains("counter"), "{shown}");
    }
}
