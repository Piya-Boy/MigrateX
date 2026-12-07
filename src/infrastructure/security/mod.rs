//! Encryption and key derivation via established libraries (`SECURITY.md` §6).

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by package writing (item 9) once serde_json 1.0.157 is vetted"
    )
)]
pub mod package_crypto;
