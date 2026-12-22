//! Application services shared by use cases.

// The backup registry's stored file (`SPEC.md` §9, Q-003 (c)); the real shell
// wires it by item 16.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "wired into the real shell by item 16; the Backup page is a simulation until then"
    )
)]
pub mod backup_registry;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Devices page (item 16) and planning (item 6)"
    )
)]
pub mod device_registry;
// Probing paired devices (roadmap item 4). The real shell wires it by item 16.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "wired into the real shell by item 16; device status is a simulation until then"
    )
)]
pub mod connection_monitor;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "wired into the real shell by item 16; registry is a simulation until then"
    )
)]
pub mod device_store;

// mDNS advertising and scanning (`SPEC.md` §5, Q-003 2026-12-13). The real
// shell wires it by item 16; the Devices page's discovery is a simulation
// until then.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "wired into the real shell by item 16; the discovery flow is a simulation until then"
    )
)]
pub mod discovery_service;

// The folder the stores above write into (`ARCHITECTURE.md` §14). The real shell
// opens it by item 16; nothing else needs a state folder yet.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "wired into the real shell by item 16; nothing else opens a state folder yet"
    )
)]
pub mod state_folder;

// The workspace of real data (`ROADMAP.md` item 16). The app switches to it once it
// covers what the shell needs; until then only tests build it.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the app switches to it by item 16")
)]
pub mod local_workspace;
pub mod simulated_workspace;
pub mod workspace;
