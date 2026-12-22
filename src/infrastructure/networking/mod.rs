//! Network clients and servers.

// TLS 1.3 pinned-fingerprint channel configuration (`SECURITY.md` §5.2,
// Q-003 2026-12-13): presence is answered over it.
pub mod secure_channel;

// mDNS service discovery (`SPEC.md` §5, Q-003 2026-12-13), used by the
// application layer's discovery service.
pub mod discovery;

// The pairing session (`SPEC.md` §5.3, `SECURITY.md` §5.2): the local workspace
// listens while the user allows it.
pub mod pairing_session;

// Answering, and probing, a paired device over the pinned channel (roadmap item 4).
pub mod presence;

// Moving a stream to a paired device (`docs/adr/0007-lan-transfer-protocol.md`).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the receive listener and the transfer step use it in later slices"
    )
)]
pub mod transfer;
