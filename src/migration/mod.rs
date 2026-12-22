//! Migration engine: planning, strategies, dependencies, packages, and verification.

pub mod dependencies;
pub mod engine;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "driven by the migration flow (item 16)")
)]
pub mod packages;
pub mod strategies;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "driven by the migration flow (item 16)")
)]
pub mod verification;
