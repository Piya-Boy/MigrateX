//! At-rest protection for persisted application state (`SECURITY.md` §6.1, §14):
//! AES-256-GCM under a locally generated random key. Only the `aes-gcm` and
//! `getrandom` crates do the cryptography; nothing here implements a primitive.
//!
//! The key lives in its own file next to the state file, written once and reused:
//! the sealed file carries a nonce counter, so under one key no nonce repeats, and a
//! save that fails halfway leaves the previous file whole (`persistence::write_atomic`)
//! with its counter still the highest seen. What this defends: corruption, a casual
//! hand edit, and state copied between machines (each key file is unique). It cannot
//! stop software running as the same user that rewrites both files together; a plain
//! SHA-256 would not stop even the casual edit, because anyone can recompute it.

use std::fmt;
use std::path::Path;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use zeroize::Zeroizing;

use crate::infrastructure::persistence::write_atomic;

/// A new key file starts with this version byte, then the 32 key bytes.
const KEY_FILE_VERSION: u8 = 1;
const KEY_LEN: usize = 32;
const KEY_FILE_LEN: usize = 1 + KEY_LEN;
/// The first byte of every sealed file: format version, refused on read.
pub const SEALED_VERSION: u8 = 1;
pub const NONCE_LEN: usize = 12;
/// A sealed file: version byte, 12-byte nonce, ciphertext with its tag.
pub const SEALED_HEADER_LEN: usize = 1 + NONCE_LEN;

/// Why sealing or opening failed. Never carries key material or state contents.
///
/// `PartialEq` compares the variants only: two `KeyFile` errors count as equal
/// whatever their paths said, so tests can assert on an error's kind.
#[derive(Debug)]
pub enum StateCryptoError {
    /// The system's secure random source failed.
    Random,
    /// The key file could not be read or written.
    KeyFile(std::io::Error),
    /// The key file holds another version or a length this version cannot read.
    KeyFileUnreadable,
    /// The state file to be replaced could not be read.
    StateUnreadable,
    Encrypt,
    /// Wrong key, a changed file, or a version this build does not read.
    Decrypt,
    /// The counter has reached the largest nonce under the key.
    NoncesExhausted,
}

impl PartialEq for StateCryptoError {
    fn eq(&self, other: &Self) -> bool {
        use StateCryptoError::*;
        matches!(
            (self, other),
            (Random, Random)
                | (KeyFile(_), KeyFile(_))
                | (KeyFileUnreadable, KeyFileUnreadable)
                | (StateUnreadable, StateUnreadable)
                | (Encrypt, Encrypt)
                | (Decrypt, Decrypt)
                | (NoncesExhausted, NoncesExhausted)
        )
    }
}

impl Eq for StateCryptoError {}

impl fmt::Display for StateCryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Random => "the system could not generate secure random data",
            Self::KeyFile(_) => "the state key file could not be read or written",
            Self::KeyFileUnreadable => "the state key file holds another version or a wrong length",
            Self::StateUnreadable => "the state file already there could not be read",
            Self::Encrypt => "the state could not be sealed",
            Self::Decrypt => "the state key does not match, or the state was changed",
            Self::NoncesExhausted => "the state key has no nonces left",
        })
    }
}

impl std::error::Error for StateCryptoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::KeyFile(e) => Some(e),
            _ => None,
        }
    }
}

/// The key that seals one application state file, kept clearable in memory and
/// loaded from, or written to, `path`.
pub struct StateKey {
    cipher: Aes256Gcm,
}

impl StateKey {
    /// Reads the key at `path`, or generates one and writes it there. `true` when a
    /// new key was created. The key file is written atomically, so a failed first
    /// write never leaves a half key behind.
    pub fn load_or_create(path: &Path) -> Result<(Self, bool), StateCryptoError> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let key = parse_key_file(&bytes)?;
                Ok((Self::from_key(key), false))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut key = Zeroizing::new([0u8; KEY_LEN]);
                getrandom::fill(key.as_mut()).map_err(|_| StateCryptoError::Random)?;
                let mut file = [0u8; KEY_FILE_LEN];
                file[0] = KEY_FILE_VERSION;
                file[1..].copy_from_slice(key.as_ref());
                write_atomic(path, &file).map_err(StateCryptoError::KeyFile)?;
                Ok((Self::from_key(key), true))
            }
            Err(e) => Err(StateCryptoError::KeyFile(e)),
        }
    }

    fn from_key(key: Zeroizing<[u8; KEY_LEN]>) -> Self {
        Self {
            cipher: Aes256Gcm::new_from_slice(key.as_ref()).expect("key length checked"),
        }
    }

    /// Seals `plaintext` as version + nonce + ciphertext. `counter` becomes the
    /// nonce; the caller passes the counter from the last load (0 for a first
    /// write) and stores the value this returns with the next save.
    pub fn seal(
        &self,
        counter: u64,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<(u64, Vec<u8>), StateCryptoError> {
        let counter = counter
            .checked_add(1)
            .ok_or(StateCryptoError::NoncesExhausted)?;
        let mut nonce = [0u8; NONCE_LEN];
        nonce[NONCE_LEN - 8..].copy_from_slice(&counter.to_be_bytes());
        let ciphertext = self
            .cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| StateCryptoError::Encrypt)?;
        let mut out = Vec::with_capacity(SEALED_HEADER_LEN + ciphertext.len());
        out.push(SEALED_VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok((counter, out))
    }

    /// Seals the next version of the file at `path`: [`Self::seal`] under a counter
    /// above both `held` and the one the file there was sealed with, so a store that
    /// saves before it loaded cannot repeat a nonce. A file there that does not open
    /// is not sealed over. A deleted file leaves nothing to count from, and two
    /// writers at once still need one owner.
    pub fn seal_over(
        &self,
        path: &Path,
        held: u64,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<(u64, Vec<u8>), StateCryptoError> {
        let there = match std::fs::read(path) {
            Ok(sealed) => self.open(aad, &sealed)?.0,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(_) => return Err(StateCryptoError::StateUnreadable),
        };
        self.seal(held.max(there), aad, plaintext)
    }

    /// Opens a file produced by [`StateKey::seal`]: returns the counter to seal
    /// under next, and the plaintext, cleared from memory when dropped.
    pub fn open(
        &self,
        aad: &[u8],
        sealed: &[u8],
    ) -> Result<(u64, Zeroizing<Vec<u8>>), StateCryptoError> {
        if sealed.first() != Some(&SEALED_VERSION) || sealed.len() < SEALED_HEADER_LEN {
            return Err(StateCryptoError::Decrypt);
        }
        let mut nonce = [0u8; NONCE_LEN];
        nonce.copy_from_slice(&sealed[1..SEALED_HEADER_LEN]);
        let mut counter_bytes = [0u8; 8];
        counter_bytes.copy_from_slice(&nonce[NONCE_LEN - 8..]);
        let counter = u64::from_be_bytes(counter_bytes);
        let plaintext = self
            .cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &sealed[SEALED_HEADER_LEN..],
                    aad,
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| StateCryptoError::Decrypt)?;
        Ok((counter, plaintext))
    }
}

impl fmt::Debug for StateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StateKey(..)")
    }
}

fn parse_key_file(bytes: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, StateCryptoError> {
    if bytes.len() != KEY_FILE_LEN || bytes[0] != KEY_FILE_VERSION {
        return Err(StateCryptoError::KeyFileUnreadable);
    }
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    key.copy_from_slice(&bytes[1..]);
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_file(dir: &std::path::Path) -> std::path::PathBuf {
        dir.join("state.key")
    }

    #[test]
    fn sealing_over_a_file_never_repeats_its_nonce() {
        let dir = tempfile::tempdir().expect("dir");
        let (key, _) = StateKey::load_or_create(&key_file(dir.path())).expect("key");
        let file = dir.path().join("state");
        // Nothing there yet.
        let (counter, sealed) = key.seal_over(&file, 0, b"a", b"one").expect("sealed");
        assert_eq!(counter, 1);
        std::fs::write(&file, &sealed).expect("file");
        // A caller that never loaded, and one that is ahead of the file.
        assert_eq!(key.seal_over(&file, 0, b"a", b"two").expect("sealed").0, 2);
        assert_eq!(key.seal_over(&file, 7, b"a", b"two").expect("sealed").0, 8);
        // Not sealed over: a file that is not this key's, or cannot be read.
        assert_eq!(
            key.seal_over(&file, 0, b"b", b"two"),
            Err(StateCryptoError::Decrypt)
        );
        assert_eq!(
            key.seal_over(dir.path(), 0, b"a", b"two"),
            Err(StateCryptoError::StateUnreadable)
        );
    }

    #[test]
    fn a_key_is_created_once_and_reused() {
        let dir = tempfile::tempdir().expect("dir");
        let path = key_file(dir.path());
        let (first, created) = StateKey::load_or_create(&path).expect("created");
        assert!(created);
        let (second, created) = StateKey::load_or_create(&path).expect("loaded");
        assert!(!created);
        let sealed = first.seal(0, b"jobs.state", b"value").expect("sealed");
        // The same key file opens what the first load sealed.
        second.open(b"jobs.state", &sealed.1).expect("opened");
        // The file holds the version byte and 32 key bytes, nothing else.
        let bytes = std::fs::read(&path).expect("read");
        assert_eq!(bytes.len(), KEY_FILE_LEN);
        assert_eq!(bytes[0], KEY_FILE_VERSION);
    }

    #[test]
    fn a_key_file_of_another_shape_is_refused() {
        let dir = tempfile::tempdir().expect("dir");
        let path = key_file(dir.path());
        for bytes in [
            vec![0u8; KEY_FILE_LEN],
            vec![KEY_FILE_VERSION],
            vec![KEY_FILE_VERSION, 1, 2, 3],
            Vec::new(),
        ] {
            std::fs::write(&path, &bytes).expect("write");
            assert!(
                matches!(
                    StateKey::load_or_create(&path),
                    Err(StateCryptoError::KeyFileUnreadable)
                ),
                "length {}",
                bytes.len()
            );
        }
    }

    #[test]
    fn sealed_state_opens_with_its_counter() {
        let dir = tempfile::tempdir().expect("dir");
        let (key, _) = StateKey::load_or_create(&key_file(dir.path())).expect("key");
        let (next, sealed) = key.seal(0, b"a", b"state bytes").expect("sealed");
        assert_eq!(next, 1);
        assert_eq!(sealed[0], SEALED_VERSION);
        assert_ne!(&sealed[SEALED_HEADER_LEN..], b"state bytes");
        let (again, plain) = key.open(b"a", &sealed).expect("opened");
        assert_eq!(again, 1);
        assert_eq!(plain.as_slice(), b"state bytes");
        // The counter advances under one key, so no nonce repeats.
        let (_, second) = key.seal(next, b"a", b"state bytes").expect("sealed");
        assert_ne!(sealed[1..SEALED_HEADER_LEN], second[1..SEALED_HEADER_LEN]);
    }

    #[test]
    fn a_changed_misbound_or_foreign_state_does_not_open() {
        let dir = tempfile::tempdir().expect("dir");
        let (key, _) = StateKey::load_or_create(&key_file(dir.path())).expect("key");
        let (_, sealed) = key.seal(0, b"jobs.state", b"state bytes").expect("sealed");

        let mut flipped = sealed.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 1;
        assert_eq!(
            key.open(b"jobs.state", &flipped),
            Err(StateCryptoError::Decrypt)
        );

        assert_eq!(
            key.open(b"other.state", &sealed),
            Err(StateCryptoError::Decrypt)
        );

        let mut old_version = sealed.clone();
        old_version[0] = 9;
        assert_eq!(
            key.open(b"jobs.state", &old_version),
            Err(StateCryptoError::Decrypt)
        );

        let truncated = sealed[..sealed.len() - 1].to_vec();
        assert_eq!(
            key.open(b"jobs.state", &truncated),
            Err(StateCryptoError::Decrypt)
        );

        let header_only = sealed[..SEALED_HEADER_LEN].to_vec();
        assert_eq!(
            key.open(b"jobs.state", &header_only),
            Err(StateCryptoError::Decrypt)
        );
    }

    #[test]
    fn a_state_sealed_by_another_key_does_not_open() {
        let one_dir = tempfile::tempdir().expect("dir");
        let (one, _) = StateKey::load_or_create(&key_file(one_dir.path())).expect("key");
        let other_dir = tempfile::tempdir().expect("dir");
        let (two, _) = StateKey::load_or_create(&key_file(other_dir.path())).expect("key");
        let (_, sealed) = one.seal(0, b"jobs.state", b"state bytes").expect("sealed");
        assert_eq!(
            two.open(b"jobs.state", &sealed),
            Err(StateCryptoError::Decrypt)
        );
    }

    #[test]
    fn counters_and_versions_are_exact() {
        let dir = tempfile::tempdir().expect("dir");
        let (key, _) = StateKey::load_or_create(&key_file(dir.path())).expect("key");
        // An empty sealed file and one that is only a version byte are refused.
        assert_eq!(key.open(b"a", &[]), Err(StateCryptoError::Decrypt));
        assert_eq!(
            key.open(b"a", &[SEALED_VERSION]),
            Err(StateCryptoError::Decrypt)
        );
        // The counter cannot pass the largest nonce.
        assert_eq!(
            key.seal(u64::MAX, b"a", b"x"),
            Err(StateCryptoError::NoncesExhausted)
        );
    }

    #[test]
    fn debug_output_hides_the_key() {
        let dir = tempfile::tempdir().expect("dir");
        let (key, _) = StateKey::load_or_create(&key_file(dir.path())).expect("key");
        assert_eq!(format!("{key:?}"), "StateKey(..)");
    }
}
