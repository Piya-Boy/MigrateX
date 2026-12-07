//! Transfer provider implementations.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "run by the migration job (item 12) from the Transfer step (item 16)"
    )
)]
pub mod storage;
