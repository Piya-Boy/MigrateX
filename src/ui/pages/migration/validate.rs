//! Package Validation (`Validation.dc.html` in the wizard): the manifest, hashes,
//! encryption and destination fit, checked one a second by the workspace before
//! anything is previewed or restored.

use std::borrow::Cow;

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use super::{MigrationPage, RowPad, check_row, destination_device};
use crate::application::services::workspace::{
    PackageValidation, RunStatus, ValidationState, ValidationSummary, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::surface::{self, stretch_row};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{Face, Run, TextSpec};

const TITLE: &str = "Package Validation";
const SUBTITLE: &str = "Checks the package manifest, hashes, encryption and destination fit before anything is restored.";
pub(super) const GATE_IDLE: &str = "Run package validation to continue.";
pub(super) const GATE_RUNNING: &str = "Validation is running…";
pub(super) const FAILED: &str = "Validation failed. Fix the failed check before continuing.";
const VALID: &str = "The package is valid and ready for preview.";
pub(super) const VALID_WITH_WARNINGS: &str =
    "The package is intact. Warnings do not block the migration, but review them in the Preview.";
const EMPTY_TITLE: &str = "Not validated yet";
const EMPTY_TEXT: &str = "Validation is required before you can preview the migration.";
const BUTTON_ICON: f32 = 14.0;
/// `.g4` here: `repeat(auto-fit,minmax(170px,1fr))`, 16 apart; four stats.
const STAT_MIN: f32 = 170.0;
const STAT_GAP: f32 = SPACE_4;
const STATS: usize = 4;
/// The Package stat's name: `font-size:15px;line-height:30px`, ellipsis.
const NAME_VALUE: TextSpec = TextSpec {
    letter_spacing: -0.15,
    face: Face::Tabular,
    ..TextSpec::new(15.0, 30.0, 600.0)
};
/// The Result stat's badge (`margin-top:6px`) and bar (`margin-top:8px`).
const RESULT_BADGE_GAP: f32 = 6.0;
const RESULT_BAR_GAP: f32 = SPACE_2;
/// `.card-b` `padding:8px 16px 4px`; rows `padding:11px 0`, title and text 1 apart.
const BODY_TOP: f32 = SPACE_2;
const BODY_X: f32 = SPACE_4;
const BODY_BOTTOM: f32 = SPACE_1;
const ROW: RowPad = RowPad {
    top: 11.0,
    bottom: 11.0,
    gap: 1.0,
};
const RULE: f32 = 1.0;

/// The workspace's run, or none when it validated for another destination than the
/// wizard's: the destination changed since.
pub(super) fn current<'a>(
    page: &MigrationPage,
    ws: &'a WorkspaceState,
) -> Cow<'a, PackageValidation> {
    let run = &ws.validation;
    if run.status == RunStatus::Idle || run.destination == page.choice.destination {
        Cow::Borrowed(run)
    } else {
        Cow::Owned(PackageValidation {
            status: RunStatus::Idle,
            completed: 0,
            ..run.clone()
        })
    }
}

/// The step's footer gate (`stepGate('validate')`): run it, wait for it. A failed run
/// does not hold the step, as in the mockup (Q-011); Final Confirmation refuses it.
pub(super) fn blocker(page: &MigrationPage, ws: &WorkspaceState) -> Option<&'static str> {
    match current(page, ws).status {
        RunStatus::Idle | RunStatus::Blocked => Some(GATE_IDLE),
        RunStatus::Running => Some(GATE_RUNNING),
        RunStatus::Done => None,
    }
}

/// The Result stat's badge, the tone of its bar, and the result callout.
struct Verdict {
    label: &'static str,
    tone: Tone,
    bar: Tone,
    callout: Option<(Tone, Icon, &'static str)>,
}

fn verdict(status: RunStatus, summary: ValidationSummary) -> Verdict {
    let (label, tone, callout) = match status {
        RunStatus::Idle | RunStatus::Blocked => ("Not run", Tone::Neutral, None),
        RunStatus::Running => ("Running", Tone::Info, None),
        RunStatus::Done if summary.failed > 0 => {
            ("Failed", Tone::Err, Some((Tone::Err, Icon::Xc, FAILED)))
        }
        RunStatus::Done if summary.warnings > 0 => (
            "Passed with warnings",
            Tone::Warn,
            Some((Tone::Warn, Icon::Alert, VALID_WITH_WARNINGS)),
        ),
        RunStatus::Done => ("Passed", Tone::Ok, Some((Tone::Ok, Icon::Checkc, VALID))),
    };
    let bar = if status == RunStatus::Done {
        tone
    } else {
        Tone::Neutral
    };
    Verdict {
        label,
        tone,
        bar,
        callout,
    }
}

pub(super) fn show(ui: &mut Ui, page: &MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let p = theme::palette(ui);
    let run = current(page, ws);
    let summary = run.summary();
    let verdict = verdict(run.status, summary);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        let start = || Intent::StartValidation(destination_device(page, ws).map(|d| d.id.clone()));
        match run.status {
            RunStatus::Idle | RunStatus::Blocked => {
                let b = Button::new("Validate package")
                    .icon(Icon::Shieldcheck, BUTTON_ICON)
                    .primary();
                if b.show(ui).clicked() {
                    intent = Some(start());
                }
            }
            RunStatus::Done => {
                let again = Button::new("Validate again").icon(Icon::Refresh, BUTTON_ICON);
                if again.show(ui).clicked() {
                    intent = Some(start());
                }
            }
            RunStatus::Running => {}
        }
    });
    let name = page.package.name.trim();
    stats(
        ui,
        if name.is_empty() { "—" } else { name },
        summary,
        &verdict,
    );
    if let Some((tone, icon, message)) = verdict.callout {
        surface::callout(ui, tone, icon, |ui| {
            surface::callout_text(ui, &[Run::plain(message)]);
        });
    }
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Checks");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge::sim_badge(ui, None, "Simulated");
            });
        });
        surface::card_body(ui, true, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(BODY_TOP);
            let inner = ui.available_width() - 2.0 * BODY_X;
            ui.horizontal(|ui| {
                ui.add_space(BODY_X);
                ui.vertical(|ui| {
                    ui.set_width(inner);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if run.status == RunStatus::Idle {
                        surface::empty(
                            ui,
                            Icon::Shieldcheck,
                            Tone::Neutral,
                            EMPTY_TITLE,
                            EMPTY_TEXT,
                            |_| {},
                        );
                    }
                    for (check, state) in run.checks.iter().zip(run.states()) {
                        let detail = check.detail.as_str();
                        // Pending and running rows keep a plain tile; a running badge is
                        // `b-info`.
                        let (tile, badge_tone, icon, label, detail) = match state {
                            ValidationState::Pending => (
                                Tone::Neutral,
                                Tone::Neutral,
                                Icon::Circle,
                                "Pending",
                                "Waiting",
                            ),
                            ValidationState::Running => (
                                Tone::Neutral,
                                Tone::Info,
                                Icon::Loader,
                                "Running",
                                "Checking…",
                            ),
                            ValidationState::Passed => {
                                (Tone::Ok, Tone::Ok, Icon::Checkc, "Passed", detail)
                            }
                            ValidationState::Warning => {
                                (Tone::Warn, Tone::Warn, Icon::Alert, "Warning", detail)
                            }
                            ValidationState::Failed => {
                                (Tone::Err, Tone::Err, Icon::Xc, "Failed", detail)
                            }
                        };
                        check_row(ui, ROW, tile, icon, &check.title, detail, |ui| {
                            badge::badge(ui, badge_tone, None, label);
                        });
                        let (rule, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), RULE), Sense::hover());
                        ui.painter().rect_filled(rule, 0, p.border);
                    }
                });
            });
            ui.add_space(BODY_BOTTOM);
        });
    });
    intent
}

/// Package, Passed, Warnings and Result in `minmax(170px,1fr)` columns (four at 1152,
/// three and one at 672), each row as tall as its tallest.
fn stats(ui: &mut Ui, name: &str, summary: ValidationSummary, verdict: &Verdict) {
    let width = ui.available_width();
    let columns = (((width + STAT_GAP) / (STAT_MIN + STAT_GAP)).floor() as usize).clamp(1, STATS);
    let cell = (width - (columns - 1) as f32 * STAT_GAP) / columns as f32;
    let passed = summary.passed.to_string();
    let warnings = summary.warnings.to_string();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, STAT_GAP);
        for (row, first) in (0..STATS).step_by(columns).enumerate() {
            let count = columns.min(STATS - first);
            let cells: Vec<(f32, f32)> = (0..count)
                .map(|i| (i as f32 * (cell + STAT_GAP), cell))
                .collect();
            stretch_row(ui, ("validate-stats", row), &cells, |i, ui, height| {
                let min_height = height.unwrap_or(0.0);
                match first + i {
                    0 => surface::stat_with(ui, "Package", min_height, |ui| {
                        let p = theme::palette(ui);
                        let g = NAME_VALUE.truncated(ui, name, p.text, ui.available_width());
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), g.size().y),
                            Sense::hover(),
                        );
                        ui.painter().galley(rect.min, g, p.text);
                    }),
                    1 => surface::stat(ui, "Passed", &passed, min_height, |_| {}),
                    2 => surface::stat(ui, "Warnings", &warnings, min_height, |_| {}),
                    _ => surface::stat_with(ui, "Result", min_height, |ui| {
                        ui.add_space(RESULT_BADGE_GAP);
                        ui.horizontal(|ui| badge::badge(ui, verdict.tone, None, verdict.label));
                        ui.add_space(RESULT_BAR_GAP);
                        // The bar takes the result's color once it is done (`sum.bar`).
                        surface::bar(ui, summary.percent as f32, verdict.bar, false);
                    }),
                };
            });
        }
    });
}
