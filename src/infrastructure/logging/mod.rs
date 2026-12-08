//! Logging setup and redaction (`SECURITY.md` §15).

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "recorded by package validation, restore and the Plugins page (items 9, 13, 16)"
    )
)]
pub mod audit;
