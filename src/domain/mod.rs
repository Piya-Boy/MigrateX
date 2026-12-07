//! Domain layer: core models and rules. Must not depend on egui, OS APIs, networking, or plugin runtimes.

// Unconditional: some items have no caller even in tests until items 4 and 6.
#[expect(
    dead_code,
    reason = "used from device management (item 4) and migration planning (item 6)"
)]
pub mod entities;
pub mod errors;
pub mod models;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used once job management (roadmap item 12) lands")
)]
pub mod value_objects;
