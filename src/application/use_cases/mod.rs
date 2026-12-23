//! User-facing operations.

pub mod choose_devices;

pub mod scan_device;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the restore flow (item 16)")
)]
pub mod back_up_restore;

pub mod plan_migration;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the Plugins page (item 16)")
)]
pub mod manage_plugins;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the Results page's rollback (item 16)")
)]
pub mod roll_back_restore;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the Job Center's resume (item 16)")
)]
pub mod resume_restore;

#[cfg(test)]
mod tracked;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the receive listener's caller uses it (Q-025)")
)]
pub mod unpack_received;
