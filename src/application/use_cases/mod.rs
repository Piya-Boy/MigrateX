//! User-facing operations.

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

#[cfg(test)]
mod tracked;
