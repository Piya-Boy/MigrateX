//! Application services shared by use cases.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Devices page (item 16) and planning (item 6)"
    )
)]
pub mod device_registry;
pub mod simulated_workspace;
pub mod workspace;
