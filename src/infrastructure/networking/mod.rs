//! Network clients and servers.

// TLS 1.3 pinned-fingerprint channel configuration (`SECURITY.md` §5.2,
// Q-003 2026-12-13). The pairing session slice (item 4) builds the sockets
// and protocol on top of these configurations.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the pairing session slice (item 4) once it lands"
    )
)]
pub mod secure_channel;

// mDNS service discovery (`SPEC.md` §5, Q-003 2026-12-13), used by the
// application layer's discovery service.
pub mod discovery;

// The pairing session (`SPEC.md` §5.3, `SECURITY.md` §5.2): the local workspace
// listens while the user allows it.
pub mod pairing_session;

// Probing a paired device over the pinned channel (roadmap item 4), used by the
// application layer's connection monitor.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "wired into the real shell by item 16")
)]
pub mod presence;
