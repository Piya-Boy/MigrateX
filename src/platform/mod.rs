//! Platform layer: OS-specific code behind an abstraction. Core logic never depends on one OS.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used once diagnostics and scanning (item 5) land")
)]
pub mod abstraction;
#[cfg(windows)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used once the Windows adapter implements PlatformAdapter"
    )
)]
pub mod windows;
