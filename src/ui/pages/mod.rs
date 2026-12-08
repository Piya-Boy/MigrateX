//! One module per application page.

pub mod dashboard;

use eframe::egui::Ui;

use crate::application::services::workspace::WorkspaceState;
use crate::ui::components::badge::Tone;
use crate::ui::components::surface;
use crate::ui::navigation::{Page, Route};

/// What a page asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Go(Route),
    /// Start the wizard over (`newMigration`).
    NewMigration,
    SetPaused {
        job: String,
        paused: bool,
    },
    /// A PLACEHOLDER control was used: say what is not built yet.
    NotBuilt(&'static str),
}

/// The pages' view state, kept while the user moves between them.
#[derive(Default)]
pub struct Pages {
    pub dashboard: dashboard::DashboardPage,
}

/// Draws the page for `route` in the shell's `.page` column.
pub fn show(ui: &mut Ui, route: Route, pages: &mut Pages, ws: &WorkspaceState) -> Option<Intent> {
    match route.page {
        Page::Dashboard => dashboard::show(ui, &mut pages.dashboard, ws),
        _ => {
            placeholder(ui, route);
            None
        }
    }
}

/// PLACEHOLDER for the pages not ported yet (roadmap item 1, one slice per mockup): a
/// marked empty state.
fn placeholder(ui: &mut Ui, route: Route) {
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
