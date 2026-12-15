//! Encryption and key derivation via established libraries (`SECURITY.md` §6).

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by package writing (item 9) once serde_json 1.0.157 is vetted"
    )
)]
pub mod package_crypto;

// Device pairing primitives (`SECURITY.md` §5, Q-003 2026-12-13). Only the
// still-gated `secure_channel` consumes `device_identity` so far; both gates
// are lifted together when the pairing session (item 4) lands.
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

// This installation's pairing identity at rest (`SECURITY.md` §5.3, §6.1). The
// pairing session (item 4) is its consumer; its gate lifts with that slice.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the pairing session (item 4) once it lands"
    )
)]
pub mod identity_store;

// Sealed application state (`SECURITY.md` 6.1, 14); the queue's persistence
// module (jobs/persistence) is its consumer.
pub mod state_crypto;
