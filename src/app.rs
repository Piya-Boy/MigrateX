//! Top-level eframe application. Owns UI state and delegates rendering to `ui`.

use eframe::egui;

use crate::ui::app_shell;

pub const APP_NAME: &str = "MigrateX";

#[derive(Default)]
pub struct MigrateXApp;

impl MigrateXApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self
    }
}

impl eframe::App for MigrateXApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        app_shell::show(ui);
    }
}
