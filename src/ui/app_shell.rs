//! Application shell: sidebar, top bar, and the active page (`design/mockups/Main.dc.html`).
//!
//! Scaffold only. Roadmap item 1 replaces this with the ported shell.

use eframe::egui;

pub fn show(ui: &mut egui::Ui) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.heading(crate::app::APP_NAME);
        ui.label("Placeholder: the UI shell is not built yet.");
    });
}
