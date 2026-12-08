//! Migration orchestration.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "driven by the migration flow (item 16)")
)]
pub mod restore;
