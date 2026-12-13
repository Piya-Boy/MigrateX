//! Top-level eframe application. Owns UI state and delegates rendering to `ui`.

use std::time::Duration;

use eframe::egui::{self, ThemePreference};

use crate::application::services::simulated_workspace::SimulatedWorkspace;
use crate::application::services::workspace::{Settings, Workspace};
use crate::ui::app_shell::Shell;
use crate::ui::pages::dashboard::layout::Layout;
use crate::ui::theme;

pub const APP_NAME: &str = "MigrateX";

/// Storage key for the theme preference (`DESIGN.md` §2: remember UI preferences).
///
/// egui memory also persists its theme preference, but its default is System and the memory
/// blob may be discarded. A key of our own keeps the mockup's first-run default (Light).
const THEME_KEY: &str = "theme";
/// Storage key for the Dashboard's widget layout (`DESIGN.md` §6.2: saved automatically).
const DASHBOARD_KEY: &str = "dashboard";
/// Storage key for the Settings page's preferences ("saved on this PC").
const SETTINGS_KEY: &str = "settings";
/// Seed of the simulated metrics' jitter.
const SIMULATION_SEED: u64 = 0x4D58_2041;

pub struct MigrateXApp {
    ctx: egui::Context,
    shell: Shell,
    /// ADR 0001: fixture data behind the application-layer trait, labeled simulated.
    workspace: Box<dyn Workspace>,
}

impl MigrateXApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx, load_theme(cc.storage));
        let mut shell = Shell::default();
        shell.set_dashboard_layout(load_layout(cc.storage));
        let mut workspace = SimulatedWorkspace::new(SIMULATION_SEED);
        workspace.restore_settings(load_settings(cc.storage));
        Self {
            ctx: cc.egui_ctx.clone(),
            shell,
            workspace: Box::new(workspace),
        }
    }
}

impl eframe::App for MigrateXApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The data moves on once a second of app time (`setInterval(tick, 1000)`).
        let now = ui.input(|i| i.time);
        let due = (now as u64).saturating_sub(self.workspace.state().tick);
        if due > 0 {
            let notices = self.workspace.advance(due);
            self.shell.tick(due, notices);
        }
        self.shell.show(ui, self.workspace.as_mut());
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(1.0 - now.fract()));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        save_theme(storage, self.ctx.options(|opt| opt.theme_preference));
        save_layout(storage, self.shell.dashboard_layout());
        save_settings(storage, &self.workspace.state().settings);
    }
}

/// Stored theme preference, or the default when missing or unreadable.
fn load_theme(storage: Option<&dyn eframe::Storage>) -> ThemePreference {
    storage
        .and_then(|s| s.get_string(THEME_KEY))
        .and_then(|v| theme::parse_preference(&v))
        .unwrap_or(theme::DEFAULT_PREFERENCE)
}

/// Stored Dashboard layout, or the default when missing or not a complete layout.
fn load_layout(storage: Option<&dyn eframe::Storage>) -> Layout {
    storage
        .and_then(|s| s.get_string(DASHBOARD_KEY))
        .and_then(|v| Layout::decode(&v))
        .unwrap_or_default()
}

fn save_layout(storage: &mut dyn eframe::Storage, layout: &Layout) {
    storage.set_string(DASHBOARD_KEY, layout.encode());
}

fn save_theme(storage: &mut dyn eframe::Storage, preference: ThemePreference) {
    storage.set_string(THEME_KEY, theme::preference_key(preference).to_owned());
}

/// Stored Settings preferences, or the defaults when missing or unreadable.
fn load_settings(storage: Option<&dyn eframe::Storage>) -> Settings {
    storage
        .and_then(|s| s.get_string(SETTINGS_KEY))
        .and_then(|v| Settings::decode(&v))
        .unwrap_or_default()
}

fn save_settings(storage: &mut dyn eframe::Storage, settings: &Settings) {
    storage.set_string(SETTINGS_KEY, settings.encode());
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::ui::pages::dashboard::layout::{Visibility, WidgetId};

    #[derive(Default)]
    struct MemoryStorage(HashMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn theme_defaults_to_light_without_storage_or_value() {
        assert_eq!(load_theme(None), ThemePreference::Light);
        assert_eq!(
            load_theme(Some(&MemoryStorage::default())),
            ThemePreference::Light
        );
    }

    #[test]
    fn theme_round_trips_through_storage() {
        for preference in [ThemePreference::Dark, ThemePreference::System] {
            let mut storage = MemoryStorage::default();
            save_theme(&mut storage, preference);
            assert_eq!(load_theme(Some(&storage)), preference);
        }
    }

    #[test]
    fn unreadable_theme_falls_back_to_default() {
        let mut storage = MemoryStorage::default();
        storage
            .0
            .insert(THEME_KEY.to_owned(), "<script>".to_owned());
        assert_eq!(load_theme(Some(&storage)), ThemePreference::Light);
    }

    #[test]
    fn dashboard_layout_round_trips_through_storage() {
        assert_eq!(load_layout(None), Layout::default());
        let mut storage = MemoryStorage::default();
        assert_eq!(load_layout(Some(&storage)), Layout::default());
        let mut layout = Layout::default();
        layout.set_visibility(WidgetId::Attention, Visibility::Shown);
        layout.set_visibility(WidgetId::Quick, Visibility::Hidden);
        save_layout(&mut storage, &layout);
        assert_eq!(load_layout(Some(&storage)), layout);
    }

    /// Anything but a complete layout (every widget once, known keys) gives the default.
    #[test]
    fn unreadable_dashboard_layout_falls_back_to_default() {
        let mut storage = MemoryStorage::default();
        let shown = Layout::default().encode();
        let duplicated = shown.replacen("devices:", "overview:", 1);
        for value in ["<script>", "", duplicated.as_str()] {
            storage.0.insert(DASHBOARD_KEY.to_owned(), value.to_owned());
            assert_eq!(load_layout(Some(&storage)), Layout::default(), "{value}");
        }
    }

    #[test]
    fn settings_round_trip_through_storage() {
        assert_eq!(load_settings(None), Settings::default());
        let mut storage = MemoryStorage::default();
        assert_eq!(load_settings(Some(&storage)), Settings::default());
        let mut settings = Settings::default();
        settings.set_flag(
            crate::application::services::workspace::SettingFlag::Cloud,
            true,
        );
        settings.set(
            crate::application::services::workspace::Setting::LogLevel,
            "Debug",
        );
        save_settings(&mut storage, &settings);
        assert_eq!(load_settings(Some(&storage)), settings);
    }

    #[test]
    fn unreadable_settings_fall_back_to_default() {
        let mut storage = MemoryStorage::default();
        storage
            .0
            .insert(SETTINGS_KEY.to_owned(), "<script>".to_owned());
        assert_eq!(load_settings(Some(&storage)), Settings::default());
    }
}
