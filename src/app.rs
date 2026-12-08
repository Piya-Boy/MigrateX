//! Top-level eframe application. Owns UI state and delegates rendering to `ui`.

use eframe::egui::{self, ThemePreference};

use crate::ui::app_shell::Shell;
use crate::ui::theme;

pub const APP_NAME: &str = "MigrateX";

/// Storage key for the theme preference (`DESIGN.md` §2: remember UI preferences).
///
/// egui memory also persists its theme preference, but its default is System and the memory
/// blob may be discarded. A key of our own keeps the mockup's first-run default (Light).
const THEME_KEY: &str = "theme";

pub struct MigrateXApp {
    ctx: egui::Context,
    shell: Shell,
}

impl MigrateXApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx, load_theme(cc.storage));
        Self {
            ctx: cc.egui_ctx.clone(),
            shell: Shell::default(),
        }
    }
}

impl eframe::App for MigrateXApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        save_theme(storage, self.ctx.options(|opt| opt.theme_preference));
    }
}

/// Stored theme preference, or the default when missing or unreadable.
fn load_theme(storage: Option<&dyn eframe::Storage>) -> ThemePreference {
    storage
        .and_then(|s| s.get_string(THEME_KEY))
        .and_then(|v| theme::parse_preference(&v))
        .unwrap_or(theme::DEFAULT_PREFERENCE)
}

fn save_theme(storage: &mut dyn eframe::Storage, preference: ThemePreference) {
    storage.set_string(THEME_KEY, theme::preference_key(preference).to_owned());
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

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
}
