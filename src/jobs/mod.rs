//! Job management: lifecycle, state transitions, and checkpoints.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "driven by the Job Center and migration flow (item 16)"
    )
)]
pub mod queue;
