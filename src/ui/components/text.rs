//! Text blocks: a paragraph in one `TextSpec`, wrapped at the available width, with
//! optional `<b>` runs.

use eframe::egui::{Color32, Response, Sense, Ui};

use crate::ui::theme::typography::{Run, TextSpec};

/// One paragraph of plain text.
pub fn text(ui: &mut Ui, spec: TextSpec, color: Color32, text: &str) -> Response {
    rich(ui, spec, color, &[Run::plain(text)])
}

/// One paragraph of plain and bold runs, as `<span>text <b>bold</b></span>`.
pub fn rich(ui: &mut Ui, spec: TextSpec, color: Color32, runs: &[Run<'_>]) -> Response {
    let galley = spec.rich(ui, runs, color, Some(ui.available_width()));
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().galley(rect.min, galley, color);
    }
    response
}
