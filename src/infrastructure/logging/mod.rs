//! Logging setup and redaction (`SECURITY.md` §15).

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "recorded by package validation and restore (items 9, 13)"
    )
)]
pub mod audit;
