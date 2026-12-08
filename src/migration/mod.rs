//! Migration engine: planning, strategies, dependencies, packages, and verification.

pub mod dependencies;
pub mod engine;
pub mod packages;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the migration wizard (item 16)")
)]
pub mod strategies;
pub mod verification;
