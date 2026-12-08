//! One module per application page.

use eframe::egui::Ui;

use crate::ui::components::badge::Tone;
use crate::ui::components::surface;
use crate::ui::navigation::Route;

/// Draws the page for `route` in the shell's `.page` column.
///
/// PLACEHOLDER: no page is ported yet (roadmap item 1, one slice per mockup). Each
/// screen shows a marked empty state until its slice lands.
pub fn show(ui: &mut Ui, route: Route) {
    surface::card(ui, |ui| {
        surface::empty(
            ui,
            route.page.icon(),
            Tone::Neutral,
            route.title(),
            "Placeholder: this screen is not built yet.",
            |_| {},
        );
    });
}
