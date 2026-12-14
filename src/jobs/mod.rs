//! Job management: lifecycle, state transitions, and checkpoints.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "driven by the Job Center and migration flow (item 16)"
    )
)]
pub mod queue;

// Sealed queue state and checkpoints (ARCHITECTURE.md 14, SECURITY.md 14). The
// recovery wiring (item 12) and the shell (item 16) consume it; the gate lifts
// when they land.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the recovery wiring (item 12) once it lands"
    )
)]
pub mod persistence;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "runs restore and transfer jobs off the UI thread (items 9, 11, 16)"
    )
)]
pub mod worker;
