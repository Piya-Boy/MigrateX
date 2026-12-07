//! Domain layer: core models and rules. Must not depend on egui, OS APIs, networking, or plugin runtimes.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used once device management (roadmap item 4) lands"
    )
)]
pub mod entities;
pub mod errors;
pub mod models;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used once job management (roadmap item 12) lands")
)]
pub mod value_objects;
