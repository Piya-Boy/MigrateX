//! Self-signed device identity certificates (`SECURITY.md` §5, Q-003, 2026-12-13).
//!
//! Each MigrateX install owns one identity: an ECDSA P-384 key pair with a
//! self-signed certificate (rcgen's default algorithm). The certificate's
//! SHA-256 fingerprint is the device's [`DeviceId`], so a pinned fingerprint
//! and a device id are the same bytes. Trust is established only by completed
//! pairing (`SECURITY.md` §5.2): a peer is trusted once its certificate is
//! pinned, and a session proves identity by presenting that certificate over
//! TLS.
//!
//! The local device's own identity must never be accepted as a peer: a
//! computer cannot pair with itself over its LAN address (`SPEC.md` §5).
//!
//! At-rest storage of the private key is the device-persistence slice
//! (roadmap item 4): it is sealed like package secrets and never logged
//! (`SECURITY.md` §15).

use std::fmt;

use crate::domain::entities::device::DeviceId;
use rcgen::{CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, KeyUsagePurpose};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};

/// Number of hexadecimal characters in a certificate fingerprint
/// (SHA-256 = 32 bytes = 64 hex digits).
pub const FINGERPRINT_HEX_LEN: usize = 64;

#[derive(Debug)]
pub enum DeviceIdentityError {
    /// The device name is empty.
    EmptyName,
    /// Key generation or load failed.
    Key(rcgen::Error),
    /// Certificate issue failed.
    Certificate(rcgen::Error),
}

impl fmt::Display for DeviceIdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "device name is empty"),
            Self::Key(e) => write!(f, "key generation or load failed: {e}"),
            Self::Certificate(e) => write!(f, "certificate issue failed: {e}"),
        }
    }
}

impl std::error::Error for DeviceIdentityError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EmptyName => None,
            Self::Key(e) => Some(e),
            Self::Certificate(e) => Some(e),
        }
    }
}

/// A device's pairing identity: name, self-signed certificate, private key.
///
/// The private key stays in memory; it is serialized only for the persistence
/// slice and never logged (`SECURITY.md` §15).
pub struct DeviceIdentity {
    device_id: DeviceId,
    name: String,
    cert_der: CertificateDer<'static>,
    key: KeyPair,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The key and certificate body are deliberately left out.
        f.debug_struct("DeviceIdentity")
            .field("device_id", &self.device_id)
            .field("name", &self.name)
            .field("fingerprint", &fingerprint_hex(self.cert_der.as_ref()))
            .finish()
    }
}

impl DeviceIdentity {
    /// Generates a fresh key pair and self-signed certificate for `name`.
    pub fn generate(name: impl Into<String>) -> Result<Self, DeviceIdentityError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(DeviceIdentityError::EmptyName);
        }
        let key = KeyPair::generate().map_err(DeviceIdentityError::Key)?;
        let mut params =
            CertificateParams::new(Vec::new()).map_err(DeviceIdentityError::Certificate)?;
        params
            .distinguished_name
            .push(DnType::CommonName, name.clone());
        // A device presents this certificate both as a TLS client (pairing
        // confirm) and as a TLS server (transfers), so both purposes are set.
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ClientAuth,
            ExtendedKeyUsagePurpose::ServerAuth,
        ];
        let cert = params
            .self_signed(&key)
            .map_err(DeviceIdentityError::Certificate)?;
        Ok(Self::from_parts(name, key, cert.der().clone()))
    }

    /// Rebuilds an identity from a stored PKCS#8 key DER and certificate DER,
    /// for the persistence slice (sealed at rest, `SECURITY.md` §5.3). The
    /// certificate is loaded as issued; nothing is re-signed here.
    pub fn from_der_parts(
        name: impl Into<String>,
        key_pkcs8_der: Vec<u8>,
        cert_der: Vec<u8>,
    ) -> Result<Self, DeviceIdentityError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(DeviceIdentityError::EmptyName);
        }
        let key = KeyPair::try_from(&PrivatePkcs8KeyDer::from(key_pkcs8_der))
            .map_err(DeviceIdentityError::Key)?;
        Ok(Self::from_parts(name, key, CertificateDer::from(cert_der)))
    }

    fn from_parts(name: String, key: KeyPair, cert_der: CertificateDer<'static>) -> Self {
        let fingerprint = fingerprint_hex(cert_der.as_ref());
        // The fingerprint is a 64-character hex digest, so `DeviceId::new`
        // cannot reject it; a panic here would mean SHA-256 changed.
        let device_id = DeviceId::new(fingerprint)
            .unwrap_or_else(|| unreachable!("fingerprint hex is never blank"));
        Self {
            device_id,
            name,
            cert_der,
            key,
        }
    }

    pub fn device_id(&self) -> &DeviceId {
        &self.device_id
    }

    /// The same identity, key and certificate, going by `name` when it pairs.
    pub fn named(mut self, name: &str) -> Self {
        name.clone_into(&mut self.name);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// SHA-256 of the certificate DER, lowercase hex. This is the
    /// certificate fingerprint shown on both sides during pairing and the
    /// pinned trust check for sessions (`SECURITY.md` §5.2).
    pub fn fingerprint_hex(&self) -> String {
        fingerprint_hex(self.cert_der.as_ref())
    }

    pub fn certificate_der(&self) -> &[u8] {
        self.cert_der.as_ref()
    }

    /// PKCS#8 private key DER. Sensitive: the persistence slice seals it at
    /// rest and nothing logs it (`SECURITY.md` §15).
    pub(crate) fn private_key_pkcs8(&self) -> Vec<u8> {
        self.key.serialize_der()
    }
}

/// Computes the lowercase hex SHA-256 fingerprint of a certificate's DER bytes.
pub fn fingerprint_hex(cert_der: &[u8]) -> String {
    let digest = Sha256::digest(cert_der);
    let mut hex = String::with_capacity(FINGERPRINT_HEX_LEN);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_returns_fingerprint_derived_device_id() {
        let id = DeviceIdentity::generate("Living Room PC").expect("identity");
        assert_eq!(id.device_id().as_str(), id.fingerprint_hex());
        assert_eq!(id.fingerprint_hex().len(), FINGERPRINT_HEX_LEN);
        assert!(
            id.fingerprint_hex()
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(id.name(), "Living Room PC");
    }

    #[test]
    fn each_generation_has_a_fresh_key() {
        let a = DeviceIdentity::generate("A").expect("a");
        let b = DeviceIdentity::generate("A").expect("b");
        assert_ne!(a.fingerprint_hex(), b.fingerprint_hex());
        assert_ne!(a.device_id(), b.device_id());
    }

    #[test]
    fn certificate_serializes_to_der() {
        let id = DeviceIdentity::generate("Studio PC").expect("identity");
        let der = id.certificate_der();
        assert!(!der.is_empty());
        assert!(der.starts_with(&[0x30])); // SEQUENCE
        let key = id.private_key_pkcs8();
        assert!(!key.is_empty());
    }

    #[test]
    fn round_trip_through_der_parts_keeps_fingerprint() {
        let id = DeviceIdentity::generate("Studio PC").expect("identity");
        let restored = DeviceIdentity::from_der_parts(
            id.name().to_owned(),
            id.private_key_pkcs8(),
            id.certificate_der().to_vec(),
        )
        .expect("restored identity");
        assert_eq!(restored.device_id(), id.device_id());
        assert_eq!(restored.fingerprint_hex(), id.fingerprint_hex());
        assert_eq!(restored.name(), id.name());
        assert_eq!(restored.private_key_pkcs8(), id.private_key_pkcs8());
    }

    #[test]
    fn loading_with_a_foreign_key_keeps_the_certificate_derived_id() {
        // The id is derived from the certificate, so a stored identity stays
        // the same device even if its key bytes differ.
        let id = DeviceIdentity::generate("Studio PC").expect("identity");
        let other = DeviceIdentity::generate("Other PC").expect("other");
        let loaded = DeviceIdentity::from_der_parts(
            id.name().to_owned(),
            other.private_key_pkcs8(),
            id.certificate_der().to_vec(),
        )
        .expect("loaded identity");
        assert_eq!(loaded.device_id(), id.device_id());
        assert_ne!(loaded.private_key_pkcs8(), id.private_key_pkcs8());
    }

    #[test]
    fn fingerprint_matches_sha256_of_der() {
        let id = DeviceIdentity::generate("Studio PC").expect("identity");
        assert_eq!(id.fingerprint_hex(), fingerprint_hex(id.certificate_der()));
        // Same input, same digest; different input, different digest.
        assert_ne!(fingerprint_hex(b"x"), fingerprint_hex(b"y"));
    }

    #[test]
    fn empty_name_is_rejected() {
        assert!(matches!(
            DeviceIdentity::generate("   "),
            Err(DeviceIdentityError::EmptyName)
        ));
        assert!(matches!(
            DeviceIdentity::from_der_parts(" ", Vec::new(), Vec::new()),
            Err(DeviceIdentityError::EmptyName)
        ));
    }

    #[test]
    fn debug_output_hides_certificate_and_key() {
        let id = DeviceIdentity::generate("Secretive PC").expect("identity");
        let text = format!("{id:?}");
        assert!(text.contains(&id.fingerprint_hex()));
        assert!(!text.contains("BEGIN"));
        assert!(!text.contains("private"));
    }
}
