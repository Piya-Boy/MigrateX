//! Package payload encryption (`SECURITY.md` §6.1, §6.3): AES-256-GCM with a key derived
//! from the user's passphrase by Argon2id. Only the `aes-gcm` and `argon2` crates do the
//! cryptography; nothing here implements a primitive.
//!
//! One key per package: every new package gets a fresh random salt, so its key is new.
//! Nonces come from a counter under that key, so no nonce repeats. Only a
//! [`SealingKey`] encrypts, and it exists only for a fresh salt; a key re-derived for an
//! existing package is an [`OpeningKey`] and can only decrypt. Each entry's path is
//! authenticated with it, so an entry moved to another path fails to open.

use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

/// The approved Package step's settings: 64 MiB memory, 3 passes, 4 lanes.
pub const ARGON2_MEMORY_KIB: u32 = 64 * 1024;
pub const ARGON2_PASSES: u32 = 3;
pub const ARGON2_LANES: u32 = 4;
const KEY_LEN: usize = 32;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
/// The approved Package step's minimum passphrase length, in characters.
pub const MIN_PASSPHRASE_CHARS: usize = 12;

/// Why encryption or decryption failed. Never carries a passphrase, key, or payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    PassphraseTooShort,
    /// The system's secure random source failed.
    Random,
    KeyDerivation,
    /// The key has sealed as many entries as its nonce counter allows.
    NoncesExhausted,
    Encrypt,
    /// Wrong passphrase, or the entry was changed or moved.
    Decrypt,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::PassphraseTooShort => "the passphrase must have at least 12 characters",
            Self::Random => "the system could not generate secure random data",
            Self::KeyDerivation => "the package key could not be derived",
            Self::NoncesExhausted => "the package has too many encrypted entries",
            Self::Encrypt => "an entry could not be encrypted",
            Self::Decrypt => "the passphrase is wrong, or the package was changed",
        })
    }
}

impl std::error::Error for CryptoError {}

/// The user's passphrase. Cleared from memory when dropped; `Debug` hides it.
pub struct Passphrase(Zeroizing<String>);

impl Passphrase {
    pub fn new(text: String) -> Result<Self, CryptoError> {
        let text = Zeroizing::new(text);
        if text.chars().count() < MIN_PASSPHRASE_CHARS {
            return Err(CryptoError::PassphraseTooShort);
        }
        Ok(Self(text))
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Passphrase(..)")
    }
}

/// Letters and digits that cannot be mistaken for one another (no 0/o, 1/l/i).
const GENERATED_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
/// Five groups of five, hyphen-joined: 25 symbols of log2(31) bits, about 124 bits.
const GENERATED_GROUPS: usize = 5;
const GENERATED_GROUP_LEN: usize = 5;

/// A random passphrase such as `k7mq2-x9frt-…`, from the operating system's secure
/// generator. Each symbol is drawn by rejection sampling, so none is more likely than
/// another. The buffers are cleared when dropped.
pub fn generate_passphrase() -> Result<Zeroizing<String>, CryptoError> {
    let symbols = GENERATED_ALPHABET.len();
    // The largest multiple of the alphabet size a byte can hold: bytes at or above it
    // would favour the first symbols, so they are drawn again.
    let limit = 256 - 256 % symbols;
    let wanted = GENERATED_GROUPS * GENERATED_GROUP_LEN;
    let mut out = Zeroizing::new(String::with_capacity(wanted + GENERATED_GROUPS));
    let mut drawn = 0;
    let mut bytes = Zeroizing::new([0u8; 64]);
    while drawn < wanted {
        getrandom::fill(&mut bytes[..]).map_err(|_| CryptoError::Random)?;
        for &b in bytes.iter().filter(|&&b| usize::from(b) < limit) {
            if drawn == wanted {
                break;
            }
            if drawn > 0 && drawn % GENERATED_GROUP_LEN == 0 {
                out.push('-');
            }
            out.push(char::from(GENERATED_ALPHABET[usize::from(b) % symbols]));
            drawn += 1;
        }
    }
    Ok(out)
}

/// An encrypted entry: the nonce it was sealed with and the ciphertext with its tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: Vec<u8>,
}

/// Encrypts the entries of one new package. The cipher clears its key when dropped.
pub struct SealingKey {
    cipher: Aes256Gcm,
    salt: [u8; SALT_LEN],
    next_nonce: u64,
}

impl SealingKey {
    /// A key for a new package, from a fresh random salt.
    pub fn for_new_package(passphrase: &Passphrase) -> Result<Self, CryptoError> {
        let mut salt = [0u8; SALT_LEN];
        getrandom::fill(&mut salt).map_err(|_| CryptoError::Random)?;
        Ok(Self {
            cipher: derive(passphrase, &salt)?,
            salt,
            next_nonce: 0,
        })
    }

    /// The salt to store with the package, needed to derive the key again.
    pub fn salt(&self) -> [u8; SALT_LEN] {
        self.salt
    }

    /// Encrypt `plaintext` as the entry at `path`.
    pub fn seal(&mut self, path: &str, plaintext: &[u8]) -> Result<Sealed, CryptoError> {
        let counter = self.next_nonce;
        self.next_nonce = counter.checked_add(1).ok_or(CryptoError::NoncesExhausted)?;
        let mut nonce = [0u8; NONCE_LEN];
        nonce[NONCE_LEN - 8..].copy_from_slice(&counter.to_be_bytes());
        let payload = Payload {
            msg: plaintext,
            aad: path.as_bytes(),
        };
        let ciphertext = self
            .cipher
            .encrypt(&Nonce::from(nonce), payload)
            .map_err(|_| CryptoError::Encrypt)?;
        Ok(Sealed { nonce, ciphertext })
    }
}

impl fmt::Debug for SealingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealingKey(..)")
    }
}

/// Decrypts the entries of an existing package. It cannot encrypt, so a re-derived key
/// never reuses a nonce.
pub struct OpeningKey {
    cipher: Aes256Gcm,
}

impl OpeningKey {
    pub fn derive(passphrase: &Passphrase, salt: &[u8; SALT_LEN]) -> Result<Self, CryptoError> {
        Ok(Self {
            cipher: derive(passphrase, salt)?,
        })
    }

    /// The plaintext of the entry at `path`. Cleared from memory when dropped.
    pub fn open(&self, path: &str, sealed: &Sealed) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let payload = Payload {
            msg: &sealed.ciphertext,
            aad: path.as_bytes(),
        };
        self.cipher
            .decrypt(&Nonce::from(sealed.nonce), payload)
            .map(Zeroizing::new)
            .map_err(|_| CryptoError::Decrypt)
    }
}

impl fmt::Debug for OpeningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OpeningKey(..)")
    }
}

fn derive(passphrase: &Passphrase, salt: &[u8; SALT_LEN]) -> Result<Aes256Gcm, CryptoError> {
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_PASSES,
        ARGON2_LANES,
        Some(KEY_LEN),
    )
    .map_err(|_| CryptoError::KeyDerivation)?;
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.0.as_bytes(), salt, key.as_mut())
        .map_err(|_| CryptoError::KeyDerivation)?;
    Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| CryptoError::KeyDerivation)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passphrase() -> Passphrase {
        Passphrase::new("correct horse battery".to_owned()).expect("long enough")
    }

    #[test]
    fn generated_passphrases_are_long_and_random() {
        let a = generate_passphrase().expect("random");
        let b = generate_passphrase().expect("random");
        assert_ne!(*a, *b);
        for p in [&a, &b] {
            let groups: Vec<&str> = p.split('-').collect();
            assert_eq!(groups.len(), GENERATED_GROUPS, "{}", p.len());
            assert!(groups.iter().all(|g| g.len() == GENERATED_GROUP_LEN));
            assert!(
                p.bytes()
                    .all(|c| c == b'-' || GENERATED_ALPHABET.contains(&c))
            );
            assert!(Passphrase::new(p.to_string()).is_ok());
        }
        // Every symbol turns up: none is excluded by the sampling.
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            seen.extend(generate_passphrase().expect("random").bytes());
        }
        seen.remove(&b'-');
        assert_eq!(seen.len(), GENERATED_ALPHABET.len());
    }

    /// No symbol is favoured: with a byte taken modulo 31, the first 8 symbols would
    /// come up 9/8 as often as the rest. 400,000 draws keep chance spread under 5%.
    #[test]
    fn generated_symbols_are_unbiased() {
        let mut counts = [0u32; 256];
        for _ in 0..16_000 {
            for b in generate_passphrase().expect("random").bytes() {
                counts[usize::from(b)] += 1;
            }
        }
        let used: Vec<u32> = GENERATED_ALPHABET
            .iter()
            .map(|&c| counts[usize::from(c)])
            .collect();
        let (min, max) = (used.iter().min().copied(), used.iter().max().copied());
        let (min, max) = (f64::from(min.unwrap_or(0)), f64::from(max.unwrap_or(0)));
        assert!(max / min < 1.08, "{min} .. {max}");
    }

    #[test]
    fn passphrases_need_twelve_characters() {
        assert_eq!(
            Passphrase::new("elevenchars".to_owned()).map(|_| ()),
            Err(CryptoError::PassphraseTooShort)
        );
        assert!(Passphrase::new("twelve chars".to_owned()).is_ok());
        // Characters, not bytes: 12 Thai characters are 36 bytes.
        assert!(Passphrase::new("กขคฆงจฉชซฌญฎ".to_owned()).is_ok());
        assert_eq!(
            Passphrase::new("กขคฆงจฉชซฌญ".to_owned()).map(|_| ()),
            Err(CryptoError::PassphraseTooShort)
        );
    }

    #[test]
    fn sealed_entries_open_with_the_same_passphrase() {
        let mut key = SealingKey::for_new_package(&passphrase()).expect("key");
        let sealed = key.seal("security/0.bin", b"secret value").expect("sealed");
        assert_ne!(sealed.ciphertext, b"secret value");
        let opening = OpeningKey::derive(&passphrase(), &key.salt()).expect("key");
        let plain = opening.open("security/0.bin", &sealed).expect("opened");
        assert_eq!(plain.as_slice(), b"secret value");
    }

    #[test]
    fn nonces_never_repeat_under_one_key() {
        let mut key = SealingKey::for_new_package(&passphrase()).expect("key");
        let first = key.seal("a", b"same").expect("sealed");
        let second = key.seal("a", b"same").expect("sealed");
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
    }

    #[test]
    fn each_package_has_its_own_salt_and_key() {
        let mut one = SealingKey::for_new_package(&passphrase()).expect("key");
        let mut two = SealingKey::for_new_package(&passphrase()).expect("key");
        assert_ne!(one.salt(), two.salt());
        // Same nonce counter and plaintext, different key: different ciphertext.
        let a = one.seal("a", b"same").expect("sealed");
        let b = two.seal("a", b"same").expect("sealed");
        assert_eq!(a.nonce, b.nonce);
        assert_ne!(a.ciphertext, b.ciphertext);
    }

    #[test]
    fn changed_moved_or_wrongly_keyed_entries_do_not_open() {
        let mut key = SealingKey::for_new_package(&passphrase()).expect("key");
        let sealed = key.seal("security/0.bin", b"secret value").expect("sealed");
        let opening = OpeningKey::derive(&passphrase(), &key.salt()).expect("key");

        let mut flipped = sealed.clone();
        flipped.ciphertext[0] ^= 1;
        assert_eq!(
            opening.open("security/0.bin", &flipped).map(|_| ()),
            Err(CryptoError::Decrypt)
        );

        let mut renonced = sealed.clone();
        renonced.nonce[0] ^= 1;
        assert_eq!(
            opening.open("security/0.bin", &renonced).map(|_| ()),
            Err(CryptoError::Decrypt)
        );

        assert_eq!(
            opening.open("security/1.bin", &sealed).map(|_| ()),
            Err(CryptoError::Decrypt)
        );

        let wrong = Passphrase::new("incorrect horse battery".to_owned()).expect("long enough");
        let wrong = OpeningKey::derive(&wrong, &key.salt()).expect("key");
        assert_eq!(
            wrong.open("security/0.bin", &sealed).map(|_| ()),
            Err(CryptoError::Decrypt)
        );
    }

    #[test]
    fn the_key_derivation_is_argon2id_with_the_approved_settings() {
        // The derived key must equal argon2's Argon2id output for 64 MiB, 3 passes and
        // 4 lanes, written out here, so a changed setting or algorithm fails.
        let salt = [7u8; SALT_LEN];
        let params = Params::new(65536, 3, 4, Some(32)).expect("params");
        let mut expected = [0u8; 32];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(b"correct horse battery", &salt, &mut expected)
            .expect("hash");
        let mut sealing = SealingKey {
            cipher: derive(&passphrase(), &salt).expect("key"),
            salt,
            next_nonce: 0,
        };
        let sealed = sealing.seal("a", b"x").expect("sealed");
        let reference = Aes256Gcm::new_from_slice(&expected).expect("key");
        let plain = reference
            .decrypt(
                &Nonce::from(sealed.nonce),
                Payload {
                    msg: &sealed.ciphertext,
                    aad: b"a",
                },
            )
            .expect("same key");
        assert_eq!(plain, b"x");
    }

    #[test]
    fn exhausted_nonces_are_refused() {
        let mut key = SealingKey::for_new_package(&passphrase()).expect("key");
        key.next_nonce = u64::MAX;
        assert_eq!(key.seal("a", b"x"), Err(CryptoError::NoncesExhausted));
    }

    #[test]
    fn debug_output_hides_secrets() {
        let phrase = passphrase();
        let key = SealingKey::for_new_package(&phrase).expect("key");
        assert_eq!(format!("{phrase:?}"), "Passphrase(..)");
        assert_eq!(format!("{key:?}"), "SealingKey(..)");
        let errors = format!("{:?} {}", CryptoError::Decrypt, CryptoError::Decrypt);
        assert!(!errors.contains("horse"));
    }

    #[test]
    fn keys_are_cleared_when_dropped() {
        fn clears_on_drop<T: zeroize::ZeroizeOnDrop>() {}
        clears_on_drop::<Aes256Gcm>();
    }
}
