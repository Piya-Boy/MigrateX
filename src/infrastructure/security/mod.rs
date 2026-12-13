//! Encryption and key derivation via established libraries (`SECURITY.md` §6).

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by package writing (item 9) once serde_json 1.0.157 is vetted"
    )
)]
pub mod package_crypto;

// Device pairing primitives (`SECURITY.md` §5, Q-003 2026-12-13). The
// transport slice (pairing sessions, trust store) consumes these.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the pairing transport (item 4) once it lands"
    )
)]
pub mod device_identity;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the pairing transport (item 4) once it lands"
    )
)]
pub mod pairing;
