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

// mDNS service discovery (`SPEC.md` §5, Q-003 2026-12-13). The slice that
// wires found devices into the workspace consumes it.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the discovery wiring slice (item 4) once it lands"
    )
)]
pub mod discovery;
