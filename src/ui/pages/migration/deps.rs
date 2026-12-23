//! Dependencies (`Deps.dc.html` in the wizard): the runtimes and Windows features the
//! items to migrate need on the destination. Each one the destination lacks waits for
//! the user's decision; nothing is installed without approval.

use eframe::egui::{Align, Layout, Rect, Sense, Ui, Vec2, vec2};

use super::{MigrationPage, NOT_CHECKED};
use crate::application::services::workspace::{
    Decision, DepState, Dependency, WorkspaceState, needed_dependencies,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form::{self, Item};
use crate::ui::components::{surface, text};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1, SPACE_3, SPACE_4};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Dependencies";
const SUBTITLE_BEFORE: &str = "Runtimes and Windows features your selected items need on ";
const SUBTITLE_AFTER: &str = ". Review each one. Nothing is installed unless you approve it.";
const NO_DESTINATION: &str = "the destination";
pub(super) const APPROVE_ALL: &str = "Approve all required";
pub(super) const INSTALL: &str = "Install on destination";
pub(super) const SKIP: &str = "Skip";
const NO_ACTION: &str = "No action needed";
pub(super) const NONE_TITLE: &str = "No dependencies detected";
const NONE_TEXT: &str = "The selected items do not need extra runtimes. You can continue.";
const NOT_CHECKED_SUBTITLE: &str = "What your selected items need is not known yet.";
const NOT_CHECKED_TEXT: &str = "MigrateX does not work out what the selected items need yet. A runtime or Windows feature may be missing on the destination.";
const STATS: [&str; 4] = [
    "Detected",
    "Already present",
    "Need a decision",
    "Approved to install",
];
const BUTTON_ICON: f32 = 14.0;
/// `.g4{gap:16px}`: four stats, 150 wide at least, always one row from the 672 page.
const STAT_GAP: f32 = SPACE_4;
/// `.col{gap:12px}` between the cards.
const CARD_GAP: f32 = SPACE_3;
/// `.card-b.row{gap:14px}`: tile, text, decision.
const ROW_GAP: f32 = 14.0;
const TILE: f32 = 32.0;
const TILE_ICON: f32 = 16.0;
/// The text column: `gap:2px`; the name row's `.row{gap:8px}`.
const TEXT_GAP: f32 = 2.0;
const NAME_GAP: f32 = 8.0;
/// `<b style="font-size:14px">` on the row's 20px line.
const NAME_TEXT: TextSpec = TextSpec::new(14.0, 20.0, typography::BOLD);
/// "No action needed": a 13px check, 4 apart, on the caption's 16px line.
const NO_ACTION_ICON: f32 = 13.0;
const NO_ACTION_GAP: f32 = SPACE_1;

/// `map`: the label, badge, tile tone, and icon for each state.
pub(super) fn state_look(dest: DepState) -> (Tone, Icon) {
    match dest {
        DepState::Present => (Tone::Ok, Icon::Checkc),
        DepState::Missing => (Tone::Err, Icon::Xc),
        DepState::Outdated => (Tone::Warn, Icon::Alert),
    }
}

pub(super) fn show(ui: &mut Ui, page: &MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let deps = needed_dependencies(ws);
    let pending: Vec<String> = deps
        .iter()
        .filter(|(d, _)| d.pending())
        .map(|(d, _)| d.id.clone())
        .collect();
    let dest = page
        .choice
        .destination
        .as_deref()
        .and_then(|id| ws.devices.iter().find(|d| d.id == id))
        .map_or(NO_DESTINATION, |d| d.name.as_str());
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    if !ws.dependencies_checked {
        page_header(ui, TITLE, &[Run::plain(NOT_CHECKED_SUBTITLE)], |_| {});
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::Alert,
                Tone::Warn,
                NOT_CHECKED,
                NOT_CHECKED_TEXT,
                |_| {},
            );
        });
        return intent;
    }
    let subtitle = [
        Run::plain(SUBTITLE_BEFORE),
        Run::bold(dest),
        Run::plain(SUBTITLE_AFTER),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        let approve = Button::new(APPROVE_ALL)
            .icon(Icon::Check, BUTTON_ICON)
            .enabled(!pending.is_empty());
        if approve.show(ui).clicked() {
            intent = Some(Intent::ApproveDependencies(pending.clone()));
        }
    });
    let values = [
        deps.len(),
        deps.iter().filter(|(d, _)| !d.needs_decision()).count(),
        pending.len(),
        deps.iter()
            .filter(|(d, _)| d.decision == Some(Decision::Install))
            .count(),
    ];
    surface::columns(ui, STATS.len(), STAT_GAP, |i, ui| {
        surface::stat(ui, STATS[i], &values[i].to_string(), 0.0, |_| {});
    });
    if deps.is_empty() {
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::Layers,
                Tone::Neutral,
                NONE_TITLE,
                NONE_TEXT,
                |_| {},
            );
        });
        return intent;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, CARD_GAP);
        for (dep, needs) in &deps {
            if let Some(asked) = dep_card(ui, dep, &needs.join(", ")) {
                intent = Some(asked);
            }
        }
    });
    intent
}

/// One dependency: its state tile, name and badge, info, who needs it (and the warning
/// when skipped), then the decision or "No action needed".
fn dep_card(ui: &mut Ui, dep: &Dependency, needs: &str) -> Option<Intent> {
    let p = theme::palette(ui);
    let (tone, icon) = state_look(dep.dest);
    let mut intent = None;
    let items = [Item::new(INSTALL), Item::new(SKIP)];
    let decision_width = if dep.needs_decision() {
        form::seg_width(ui, &items)
    } else {
        no_action_width(ui)
    };
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            // `flex-wrap:wrap` with a 240px text column: the 672 page leaves it 386, so
            // the row never wraps.
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                surface::ico(ui, tone, icon, TILE, TILE_ICON);
                ui.add_space(ROW_GAP);
                let column = ui.available_width() - ROW_GAP - decision_width;
                ui.allocate_ui_with_layout(vec2(column, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(column);
                    ui.spacing_mut().item_spacing = vec2(0.0, TEXT_GAP);
                    surface::row(ui, 20.0, NAME_GAP, |ui| {
                        text::text(ui, NAME_TEXT, p.text, &dep.name);
                        badge::badge(ui, tone, None, dep.dest.label());
                    });
                    text::text(ui, typography::T_SUB, p.text2, &dep.info);
                    let needed = format!("Needed by: {needs}");
                    text::text(ui, typography::T_CAP, p.text3, &needed);
                    if dep.decision == Some(Decision::Skip) {
                        let warning = format!(
                            "If skipped, these items may fail or run with limits: {needs}."
                        );
                        text::text(ui, typography::T_CAP, p.warn, &warning);
                    }
                });
                ui.add_space(ROW_GAP);
                if dep.needs_decision() {
                    let mut picked = match dep.decision {
                        Some(Decision::Install) => 0,
                        Some(Decision::Skip) => 1,
                        None => usize::MAX,
                    };
                    if form::seg(ui, &mut picked, &items).changed() {
                        let decision = [Decision::Install, Decision::Skip][picked];
                        intent = Some(Intent::SetDependency(dep.id.clone(), decision));
                    }
                } else {
                    no_action(ui);
                }
            });
        });
    });
    intent
}

/// The width of "No action needed" with its check.
pub(super) fn no_action_width(ui: &Ui) -> f32 {
    let g = typography::T_CAP.galley(ui, NO_ACTION, theme::palette(ui).text3, None);
    NO_ACTION_ICON + NO_ACTION_GAP + g.size().x
}

/// `<span class="t-cap row" style="gap:4px">`: a check and "No action needed".
fn no_action(ui: &mut Ui) {
    let p = theme::palette(ui);
    let g = typography::T_CAP.galley(ui, NO_ACTION, p.text3, None);
    let size = vec2(no_action_width(ui), g.size().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let icon = Rect::from_center_size(
        rect.left_center() + vec2(NO_ACTION_ICON / 2.0, 0.0),
        Vec2::splat(NO_ACTION_ICON),
    );
    icons::paint(ui.painter(), icon, Icon::Check, p.text3);
    let x = rect.left() + NO_ACTION_ICON + NO_ACTION_GAP;
    ui.painter()
        .galley(eframe::egui::pos2(x, rect.top()), g, p.text3);
}
