//! MigrateX desktop entry point.

// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod application;
mod domain;
mod infrastructure;
mod jobs;
mod migration;
mod notifications;
mod platform;
mod plugins;
mod recovery;
mod reporting;
mod ui;

use eframe::egui;

/// Initial window size: the app board size in `design/mockups/canvas.json`.
const INITIAL_WINDOW_SIZE: [f32; 2] = [1440.0, 900.0];
/// Minimum window size. Height from the `Main.dc.html` mockup (640px); width is provisional.
const MIN_WINDOW_SIZE: [f32; 2] = [960.0, 640.0];

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // The name stays for the taskbar and Alt+Tab; no frame is drawn around the
            // window, so the top bar moves it (`ui::app_shell`).
            .with_title(app::APP_NAME)
            .with_decorations(false)
            .with_inner_size(INITIAL_WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE),
        persist_window: true,
        ..Default::default()
    };

    eframe::run_native(
        app::APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::MigrateXApp::new(cc)))),
    )
}
