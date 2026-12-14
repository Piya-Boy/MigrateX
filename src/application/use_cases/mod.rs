//! User-facing operations.

pub mod choose_devices;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the Scanner page (item 16)")
)]
pub mod scan_device;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the migration wizard (item 16)")
)]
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
