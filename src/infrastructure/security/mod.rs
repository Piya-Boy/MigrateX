//! Encryption and key derivation via established libraries (`SECURITY.md` §6).

pub mod package_crypto;

// Device pairing primitives (`SECURITY.md` §5, Q-003 2026-12-13), used by the pairing
// session. What is left unused waits for presence probes and Pair device (item 4).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by presence and Pair device (item 4) once they land"
    )
)]
pub mod device_identity;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by presence and Pair device (item 4) once they land"
    )
)]
pub mod pairing;

// This installation's pairing identity at rest (`SECURITY.md` §5.3, §6.1), loaded by the
// local workspace when it starts to take pairing requests.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the rest of its interface is used only by tests")
)]
pub mod identity_store;

// Sealed application state (`SECURITY.md` 6.1, 14); the queue's persistence
// module (jobs/persistence) is its consumer.
pub mod state_crypto;
