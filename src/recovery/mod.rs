//! Recovery: checkpoints, rollback, and resume.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used when a job is resumed from stored checkpoints (item 12, Q-003 (c))"
    )
)]
pub mod checkpoint;
