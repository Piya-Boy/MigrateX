//! Migration Preview (`Preview.dc.html` in the wizard): a dry run of what the selection
//! would change on the destination, item by item, before conflicts are resolved and the
//! migration is confirmed. Nothing is installed, copied or overwritten here.

use std::collections::BTreeSet;

use eframe::egui::{Align, Color32, Layout, Sense, Ui, Vec2, pos2, vec2};

use super::NOT_CHECKED;
use super::{MigrationPage, destination_device};
use crate::application::services::workspace::{
    CatalogItem, Risk, WorkspaceState, conflict_count, item_size, preview_summary,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::button_name;
use crate::ui::components::form::Input;
use crate::ui::components::table::{Col, Table, Width};
use crate::ui::components::{Lead, surface, table, text};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Migration Preview";
pub(super) const SOURCE_UNCHANGED: &str = "Source unchanged";
pub(super) const NO_MATCH: &str = "No planned actions match the filter";
pub(super) const NO_RESTART: &str = "No restart is planned.";
const RESTART_NOT_CHECKED: &str =
    "Not checked whether a restart is needed: dependencies were not worked out.";
pub(super) const RESTART: &str =
    "WSL 2 is enabled. Windows restarts once when the migration finishes.";
pub(super) const BACKED_UP: &str =
    "Overwritten destination files are backed up first (see Backup Configuration).";
pub(super) const NOT_BACKED_UP: &str =
    "Overwritten destination files are not backed up: backups are off (see Backup Configuration).";
const CREDENTIALS: &str =
    // Detection is a heuristic, so the promise is only for what it finds (deviation).
    "Credentials and private keys that MigrateX detects are not written unless you included them in the package.";
pub(super) const GUIDED: &str =
    "Guided items need your action on the destination after the job finishes.";
/// `.g4` here: `repeat(auto-fit,minmax(170px,1fr))`; `.g2`: `minmax(320px,1fr)`.
const STAT_MIN: f32 = 170.0;
const CARD_MIN: f32 = 320.0;
const GRID_GAP: f32 = SPACE_4;
/// `.row.wrap{gap:8px}`: the search, then the chips (`gap:6px`).
const TOOLBAR_GAP: f32 = SPACE_2;
const SEARCH_WIDTH: f32 = 260.0;
const CHIP_GAP: f32 = 6.0;
const TOOLBAR_HEIGHT: f32 = 32.0;
/// The row's `.icon-btn` at `width:24px;height:24px` with a 14px chevron.
const CHEVRON: f32 = 14.0;
const CHEVRON_BOX: f32 = 24.0;
/// The first column's `width:32px`; its 24px button and padding make it 48.
const COLUMNS: [Col; 6] = [
    Col::AUTO.width(Width::Px(32.0)),
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
];
/// The item's name: `<b style="font-weight:600;font-size:13px">` on the cell's 20px line.
pub(super) const NAME: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
/// The open row's steps: `.col{gap:4px;padding:8px 0 2px}`, each step a `.row{gap:8px}`
/// at 13px with its number in an 18px `.t-cap`, and the note `margin-top:4px`.
const STEPS_TOP: f32 = SPACE_2;
const STEPS_GAP: f32 = SPACE_1;
const STEPS_BOTTOM: f32 = 2.0;
const STEP_NUMBER: f32 = 18.0;
const STEP_GAP: f32 = SPACE_2;
const NOTE_GAP: f32 = SPACE_1;
/// `.card-b.col{gap:8px}`; each line a `.row{gap:10px}` after a 24px `.ico` with a 13px
/// icon.
const LINE_GAP: f32 = SPACE_2;
const LINE_ICO: f32 = 24.0;
const LINE_ICON: f32 = 13.0;
const LINE_ICO_GAP: f32 = 10.0;

/// The step's own view state (`Preview` component state): the filter, the risk chip and
/// the rows open on their steps. It starts over each time the step is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewView {
    pub query: String,
    /// The risk chip picked; `None` is All.
    pub risk: Option<Risk>,
    /// Ids of the items whose steps are open.
    pub open: BTreeSet<String>,
}

/// `rcls`: the risk badge's tone.
fn risk_tone(risk: Risk) -> Tone {
    match risk {
        Risk::High => Tone::Err,
        Risk::Medium => Tone::Warn,
        Risk::Low => Tone::Ok,
    }
}

/// The selected items the filters let through, in catalog order: the risk chip, and the
/// query against the name only.
pub(super) fn visible<'a>(items: &'a [CatalogItem], view: &PreviewView) -> Vec<&'a CatalogItem> {
    let query = view.query.trim().to_lowercase();
    items
        .iter()
        .filter(|i| i.selected)
        .filter(|i| view.risk.is_none_or(|r| i.risk == Some(r)))
        .filter(|i| query.is_empty() || i.name.to_lowercase().contains(&query))
        .collect()
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let p = theme::palette(ui);
    let summary = preview_summary(ws);
    let dest = destination_device(page, ws).map_or("the destination", |d| d.name.as_str());
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::plain("Exactly what would change on "),
        Run::bold(dest),
        Run::plain(". This is a dry run: nothing has been installed, copied or overwritten yet."),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        badge::badge(
            ui,
            Tone::Ok,
            Some(Lead::Icon(Icon::Shieldcheck, 12.0)),
            SOURCE_UNCHANGED,
        );
    });
    let stats = [
        ("Items to restore", summary.items.to_string()),
        ("Data to write", summary.size.clone()),
        ("Installs / reinstalls", summary.installs.to_string()),
        (
            "Destination changes",
            // A dependency would be one more, and none were worked out.
            if ws.dependencies_checked {
                summary.changes.to_string()
            } else {
                format!("at least {}", summary.changes)
            },
        ),
    ];
    surface::auto_fit(
        ui,
        "preview-stats",
        stats.len(),
        STAT_MIN,
        GRID_GAP,
        |i, ui, height| {
            let (label, value) = &stats[i];
            surface::stat(ui, label, value, height.unwrap_or(0.0), |_| {});
        },
    );
    let view = &mut page.preview;
    toolbar(ui, view, &ws.items);
    table_card(ui, view, ws);
    let restart = ws.dependencies_checked.then_some(summary.restart);
    let effects = effects(restart, page.backup.overwrite, summary.guided);
    let unselected = format!(
        "{} scanned items you did not select stay out of the package.",
        summary.unselected
    );
    let unsupported: Vec<(String, String)> = ws
        .items
        .iter()
        .filter(|i| i.locked())
        .map(|i| (i.name.clone(), format!("Unsupported. {}", i.note)))
        .collect();
    surface::auto_fit(
        ui,
        "preview-cards",
        2,
        CARD_MIN,
        GRID_GAP,
        |i, ui, height| {
            surface::card(ui, |ui| {
                // The grid stretches the shorter card to the row (`align-items:stretch`).
                if let Some(height) = height {
                    ui.set_min_height(height - 2.0);
                }
                let title = if i == 0 {
                    "System-level effects"
                } else {
                    "Not migrated"
                };
                surface::card_header(ui, 20.0, |ui| surface::card_title(ui, title));
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, LINE_GAP);
                    if i == 0 {
                        for &(icon, tone, line) in &effects {
                            effect_line(ui, icon, tone, &[Run::plain(line)]);
                        }
                    } else {
                        for (name, note) in &unsupported {
                            let runs = [
                                Run::bold(name),
                                Run::plain(" "),
                                Run::colored(note, p.text2),
                            ];
                            effect_line(ui, Icon::Ban, Tone::Err, &runs);
                        }
                        let runs = [
                            Run::bold("Unselected items"),
                            Run::plain(" "),
                            Run::colored(&unselected, p.text2),
                        ];
                        effect_line(ui, Icon::Minus, Tone::Neutral, &runs);
                    }
                });
            });
        },
    );
    None
}

/// `effects`: the restart, the backups, the credentials, and the guided items' line.
/// Backups that are off say so instead of promising a backup (deviation).
pub(super) fn effects(
    restart: Option<bool>,
    backups: bool,
    guided: bool,
) -> Vec<(Icon, Tone, &'static str)> {
    let mut lines = vec![
        (
            Icon::Alert,
            Tone::Warn,
            match restart {
                Some(true) => RESTART,
                Some(false) => NO_RESTART,
                None => RESTART_NOT_CHECKED,
            },
        ),
        if backups {
            (Icon::Archive, Tone::Info, BACKED_UP)
        } else {
            (Icon::Alert, Tone::Warn, NOT_BACKED_UP)
        },
        (Icon::Lock, Tone::Ok, CREDENTIALS),
    ];
    if guided {
        lines.push((Icon::Info, Tone::Info, GUIDED));
    }
    lines
}

/// One `.row` of a bottom card: the icon tile, then the text wrapping beside it.
fn effect_line(ui: &mut Ui, icon: Icon, tone: Tone, runs: &[Run<'_>]) {
    let p = theme::palette(ui);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(LINE_ICO_GAP, 0.0);
        surface::ico(ui, tone, icon, LINE_ICO, LINE_ICON);
        text::rich(ui, typography::T_BODY13, p.text, runs);
    });
}

/// The search, then the risk chips with their counts over every selected item. With no
/// item rated there is nothing to filter by, and a count of 0 would read as "no risk".
fn toolbar(ui: &mut Ui, view: &mut PreviewView, items: &[CatalogItem]) {
    let selected: Vec<&CatalogItem> = items.iter().filter(|i| i.selected).collect();
    let chips: Vec<(Option<Risk>, &str, usize)> = std::iter::once((None, "All", selected.len()))
        .chain(Risk::ALL.map(|r| {
            let n = selected.iter().filter(|i| i.risk == Some(r)).count();
            (Some(r), r.label(), n)
        }))
        .collect();
    let rated = items.iter().any(|i| i.risk.is_some());
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), TOOLBAR_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_GAP, 0.0);
            Input::new(&mut view.query, "Filter planned actions")
                .placeholder("Filter planned actions")
                .width(SEARCH_WIDTH)
                .search()
                .show(ui);
            // The search is 8 before the chips, the chips 6 apart (`.chips`).
            ui.spacing_mut().item_spacing = vec2(CHIP_GAP, 0.0);
            for (risk, label, n) in chips.into_iter().filter(|_| rated) {
                if badge::chip_tally(ui, label, &n.to_string(), view.risk == risk).clicked() {
                    view.risk = risk;
                }
            }
        },
    );
}

/// The planned actions, one row per selected item, and the empty state when the filters
/// match none.
fn table_card(ui: &mut Ui, view: &mut PreviewView, ws: &WorkspaceState) {
    let p = theme::palette(ui);
    let rows = visible(&ws.items, view);
    let mut toggle = None;
    let mut clear = false;
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let open = |r: usize| view.open.contains(&rows[r].id);
        Table::new(&COLUMNS, rows.len()).selected(&open).show(
            ui,
            |ui, c| {
                let label = [
                    "",
                    "Item",
                    "Method",
                    "Change on destination",
                    "Risk",
                    "Conflicts",
                ][c];
                if !label.is_empty() {
                    table::th(ui, label);
                }
            },
            |ui, r, c| {
                let item = rows[r];
                let is_open = view.open.contains(&item.id);
                match c {
                    0 => {
                        let icon = chevron(is_open);
                        let steps = button::icon_button_sized(ui, icon, CHEVRON, CHEVRON_BOX);
                        button_name(&steps, &format!("Show steps for {}", item.name));
                        if steps.clicked() {
                            toggle = Some(item.id.clone());
                        }
                    }
                    1 => item_cell(ui, item, is_open),
                    2 => {
                        let method = item.method.map_or("Not chosen", |m| m.label());
                        table::td(ui, p.text, method);
                    }
                    3 => {
                        let change = item.method.map_or("—", |m| m.change());
                        table::td(ui, p.text2, change);
                    }
                    4 => match item.risk {
                        Some(risk) => {
                            table::td_badge(ui, risk_tone(risk), None, risk.label());
                        }
                        None => {
                            table::td(ui, p.text2, "\u{2014}");
                        }
                    },
                    _ => {
                        let n = conflict_count(ws, &item.id);
                        let label = if !ws.conflicts_checked {
                            NOT_CHECKED.to_owned()
                        } else if n > 0 {
                            format!("{n} to resolve")
                        } else {
                            "None".to_owned()
                        };
                        table::td(ui, p.text, &label);
                    }
                }
            },
        );
        if rows.is_empty() {
            surface::empty_bare(ui, NO_MATCH, |ui| {
                if Button::new("Clear filters").small().show(ui).clicked() {
                    clear = true;
                }
            });
        }
    });
    if let Some(id) = toggle
        && !view.open.remove(&id)
    {
        view.open.insert(id);
    }
    if clear {
        view.query.clear();
        view.risk = None;
    }
}

/// The row's chevron: down while its steps are open.
pub(super) fn chevron(open: bool) -> Icon {
    if open { Icon::ChevD } else { Icon::ChevR }
}

/// A step's number and text widths in a row `avail` wide: the number's 18px and the
/// text's one-line width, shrunk in proportion to them when they overflow
/// (`flex-shrink:1`), the number no narrower than its figures.
fn step_widths(avail: f32, number: f32, text: f32) -> (f32, f32) {
    let overflow = STEP_NUMBER + STEP_GAP + text - avail;
    let number_w = if overflow > 0.0 {
        (STEP_NUMBER - overflow * STEP_NUMBER / (STEP_NUMBER + text)).max(number)
    } else {
        STEP_NUMBER
    };
    (number_w, avail - number_w - STEP_GAP)
}

/// The name over its size; open, the steps on the destination and the item's note.
fn item_cell(ui: &mut Ui, item: &CatalogItem, open: bool) {
    let p = theme::palette(ui);
    // The cell's width, taken once: a line wider than it (min-content) must not widen
    // the lines after it.
    let avail = ui.available_width();
    text::text(ui, NAME, p.text, &item.name);
    text::text(ui, typography::T_CAP, p.text3, &item_size(item.size_mb));
    if !open {
        return;
    }
    ui.add_space(STEPS_TOP);
    ui.spacing_mut().item_spacing = vec2(0.0, STEPS_GAP);
    paragraph(
        ui,
        typography::T_CAP,
        p.text3,
        "Steps on the destination",
        avail,
        0.0,
    );
    let steps: &[&str] = item.method.map_or(&["—"], |m| m.steps());
    for (n, step) in steps.iter().enumerate() {
        let number = typography::T_CAP.galley(ui, &(n + 1).to_string(), p.text3, None);
        let full = typography::T_BODY13.galley(ui, step, p.text, None).size().x;
        let (number_w, text_w) = step_widths(avail, number.size().x, full);
        let body = typography::T_BODY13.galley(ui, step, p.text, Some(text_w));
        // The row's min- and max-content count the number's full 18px (its `width`);
        // only laid out does it shrink.
        let size = vec2(STEP_NUMBER + STEP_GAP + body.size().x, body.size().y);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // `align-items:center`: the number on the middle of the step's lines.
        let top = rect.center().y - number.size().y / 2.0;
        ui.painter().galley(pos2(rect.left(), top), number, p.text3);
        let left = rect.left() + number_w + STEP_GAP;
        ui.painter().galley(pos2(left, rect.top()), body, p.text);
    }
    ui.add_space(NOTE_GAP);
    // The column's 2px bottom padding is part of the note's box.
    paragraph(
        ui,
        typography::T_CAP,
        p.text3,
        &item.note,
        avail,
        STEPS_BOTTOM,
    );
}

/// Text wrapped at `width`, then `below` of space in its box.
fn paragraph(ui: &mut Ui, spec: TextSpec, color: Color32, text: &str, width: f32, below: f32) {
    let g = spec.galley(ui, text, color, Some(width));
    let (rect, _) = ui.allocate_exact_size(g.size() + vec2(0.0, below), Sense::hover());
    ui.painter().galley(rect.min, g, color);
}
