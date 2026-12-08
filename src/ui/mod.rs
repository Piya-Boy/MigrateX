//! Presentation layer: egui rendering only. No migration business logic.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the shell and pages as they are ported (item 1)"
    )
)]
pub mod components;
pub mod dialogs;
pub mod layouts;
pub mod navigation;
pub mod pages;
pub mod theme;

pub mod app_shell;
