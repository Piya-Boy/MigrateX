//! Migration Results (`Results.dc.html` in the wizard): how the followed job ended, item
//! by item, what was not migrated, and what to do next.

use eframe::egui::{Align, Layout, Ui, vec2};

use super::diagnostics::COPIED;
use super::preview::NAME;
use super::progress::focused;
use crate::application::services::workspace::{
    ItemOutcome, JobResult, JobStatus, JobSummary, ResultCounts, WorkspaceState, format_size,
    job_results,
};
use crate::ui::components::badge::Tone;
use crate::ui::components::button::Button;
use crate::ui::components::table::{Col, Table};
use crate::ui::components::{surface, table, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Migration Results";
const ITEMS_NOTE: &str = "Status uses text and icon, not colour alone";
const SOURCE_UNTOUCHED: &str = "The source PC was never modified by this job.";
const BUTTON_ICON: f32 = 14.0;
const RETRY_ICON: f32 = 13.0;
/// `.g4` here: `repeat(auto-fit,minmax(150px,1fr))`; `.g2`: `minmax(320px,1fr)`.
const STAT_MIN: f32 = 150.0;
const CARD_MIN: f32 = 320.0;
const GRID_GAP: f32 = SPACE_4;
const TILES: usize = 5;
/// The Detail cells' `max-width:380px`.
const DETAIL_MAX: f32 = 380.0;
const COLUMNS: [Col; 5] = [
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO.max(DETAIL_MAX),
    Col::AUTO.right(),
];
/// `.card-b.col{gap:8px}`; each line a `.row{gap:10px}` after a 24px `.ico` with a 13px
/// icon.
const LINE_GAP: f32 = SPACE_2;
const LINE_ICO: f32 = 24.0;
const LINE_ICON: f32 = 13.0;
const LINE_ICO_GAP: f32 = 10.0;

/// How the job ended, for the header and the callout (`O`).
pub(super) struct Overall {
    pub label: &'static str,
    tone: Tone,
    icon: Icon,
    text: &'static str,
}

pub(super) fn overall(status: JobStatus, counts: ResultCounts) -> Overall {
    let completed = Overall {
        label: "Completed",
        tone: Tone::Ok,
        icon: Icon::Checkc,
        text: "Everything finished and was verified.",
    };
    match status {
        JobStatus::Completed => completed,
        // Items skipped by choice leave nothing to look at.
        JobStatus::CompletedWithWarnings
            if counts.fail == 0 && counts.warn == 0 && counts.skip > 0 =>
        {
            completed
        }
        JobStatus::CompletedWithWarnings => Overall {
            label: "Completed with Warnings",
            tone: Tone::Warn,
            icon: Icon::Alert,
            text: "The job finished, but some items need your attention. See the details below.",
        },
        JobStatus::Failed => Overall {
            label: "Failed",
            tone: Tone::Err,
            icon: Icon::Xc,
            text: "The job could not complete. Nothing was lost on the source. Review the items below and retry.",
        },
        JobStatus::Interrupted => Overall {
            label: "Interrupted",
            tone: Tone::Warn,
            icon: Icon::Alert,
            text: "The job is not finished. Open Recovery to resume it.",
        },
        JobStatus::Cancelled => Overall {
            label: "Cancelled",
            tone: Tone::Neutral,
            icon: Icon::Ban,
            text: "The job was cancelled.",
        },
        JobStatus::Running => Overall {
            label: "Running",
            tone: Tone::Info,
            icon: Icon::Loader,
            text: "The job is still running.",
        },
        JobStatus::Paused => Overall {
            label: "Paused",
            tone: Tone::Warn,
            icon: Icon::Pause,
            text: "The job is paused.",
        },
        JobStatus::Queued => Overall {
            label: "Queued",
            tone: Tone::Neutral,
            icon: Icon::Clock,
            text: "The job has not started.",
        },
    }
}

/// What Copy summary puts on the clipboard.
pub(super) fn summary(job: &JobSummary, counts: ResultCounts, unsupported: usize) -> String {
    format!(
        "{} {}: {} completed, {} with warnings, {} failed, {} skipped, {} unsupported. (Simulated)",
        job.id, job.title, counts.ok, counts.warn, counts.fail, counts.skip, unsupported
    )
}

pub(super) fn show(ui: &mut Ui, ws: &WorkspaceState) -> Option<Intent> {
    let Some(job) = focused(ws) else {
        surface::empty(
            ui,
            Icon::Jobs,
            Tone::Neutral,
            "No results yet",
            "Results appear when a migration has run.",
            |_| {},
        );
        return None;
    };
    let results = job_results(ws, job);
    let counts = ResultCounts::of(&results);
    let unsupported: Vec<(&str, &str)> = ws
        .items
        .iter()
        .filter(|i| i.locked())
        .map(|i| (i.name.as_str(), i.note.as_str()))
        .collect();
    let overall = overall(job.status, counts);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::mono(&job.id),
        Run::plain(" · "),
        Run::plain(&job.title),
        Run::plain(" · finished with "),
        Run::bold(overall.label),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        if Button::new("Copy summary")
            .icon(Icon::Copy, BUTTON_ICON)
            .show(ui)
            .clicked()
        {
            ui.ctx().copy_text(summary(job, counts, unsupported.len()));
            intent = Some(Intent::Inform(COPIED));
        }
        if Button::new("Open in Reports")
            .icon(Icon::Reports, BUTTON_ICON)
            .show(ui)
            .clicked()
        {
            intent = Some(Intent::Go(Route::page(Page::Reports)));
        }
        if Button::new("Finish").primary().show(ui).clicked() {
            intent = Some(Intent::Go(Route::page(Page::Dashboard)));
        }
    });
    surface::callout(ui, overall.tone, overall.icon, |ui| {
        surface::callout_text(ui, &[Run::plain(overall.text)]);
    });
    tiles(ui, counts, unsupported.len());
    if let Some(retry) = items_card(ui, job, &results) {
        intent = Some(retry);
    }
    if let Some(next) = cards(ui, &unsupported) {
        intent = Some(next);
    }
    intent
}

/// Completed, Completed with warnings, Failed, Skipped and Unsupported, each led by a
/// dot.
fn tiles(ui: &mut Ui, counts: ResultCounts, unsupported: usize) {
    let tiles: [(&str, usize, Tone); TILES] = [
        ("Completed", counts.ok, Tone::Ok),
        ("Completed with warnings", counts.warn, Tone::Warn),
        ("Failed", counts.fail, Tone::Err),
        ("Skipped", counts.skip, Tone::Neutral),
        ("Unsupported", unsupported, Tone::Info),
    ];
    surface::auto_fit(
        ui,
        "results-tiles",
        TILES,
        STAT_MIN,
        GRID_GAP,
        |i, ui, height| {
            let (label, n, tone) = tiles[i];
            surface::stat_dot(ui, tone, label, &n.to_string(), height.unwrap_or(0.0));
        },
    );
}

/// The items table with a Retry on each failed one.
fn items_card(ui: &mut Ui, job: &JobSummary, results: &[JobResult]) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Items");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                text::text(ui, typography::T_CAP, p.text3, ITEMS_NOTE);
            });
        });
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        Table::new(&COLUMNS, results.len()).show(
            ui,
            |ui, c| {
                let label = ["Item", "Method", "Status", "Detail", ""][c];
                if !label.is_empty() {
                    table::th(ui, label);
                }
            },
            |ui, r, c| {
                let result = &results[r];
                match c {
                    0 => {
                        text::text(ui, NAME, p.text, &result.name);
                        let line = format!("{} · {}", result.category, format_size(result.size_mb));
                        text::text(ui, typography::T_CAP, p.text3, &line);
                    }
                    1 => {
                        table::td(ui, p.text2, result.method.label());
                    }
                    2 => {
                        let (label, tone, icon) = status_look(result.outcome);
                        table::td_badge(ui, tone, Some(icon), label);
                    }
                    3 => {
                        table::td(ui, p.text2, result.message);
                    }
                    _ => {
                        if result.outcome == ItemOutcome::Fail {
                            let retry = Button::new("Retry")
                                .icon(Icon::Refresh, RETRY_ICON)
                                .small()
                                .show(ui);
                            if retry.clicked() {
                                intent = Some(Intent::RetryItem {
                                    job: job.id.clone(),
                                    item: result.id.clone(),
                                });
                            }
                        }
                    }
                }
            },
        );
    });
    intent
}

/// An item's status (`map` in `jobResults`): label, tone and icon.
fn status_look(outcome: ItemOutcome) -> (&'static str, Tone, Icon) {
    match outcome {
        ItemOutcome::Ok => ("Completed", Tone::Ok, Icon::Checkc),
        ItemOutcome::Warn => ("Completed with warnings", Tone::Warn, Icon::Alert),
        ItemOutcome::Fail => ("Failed", Tone::Err, Icon::Xc),
        ItemOutcome::Skip => ("Skipped", Tone::Neutral, Icon::Skip),
    }
}

/// Not migrated, and Next steps.
fn cards(ui: &mut Ui, unsupported: &[(&str, &str)]) -> Option<Intent> {
    let p = theme::palette(ui);
    let mut intent = None;
    surface::auto_fit(
        ui,
        "results-cards",
        2,
        CARD_MIN,
        GRID_GAP,
        |i, ui, height| {
            surface::card(ui, |ui| {
                if let Some(height) = height {
                    ui.set_min_height(height - 2.0);
                }
                let title = if i == 0 {
                    "Not migrated (unsupported)"
                } else {
                    "Next steps"
                };
                surface::card_header(ui, 20.0, |ui| surface::card_title(ui, title));
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, LINE_GAP);
                    if i == 0 {
                        for (name, note) in unsupported {
                            line(ui, name, note);
                        }
                        return;
                    }
                    let steps = [
                        (
                            "Roll back destination changes",
                            Icon::Undo,
                            Intent::Confirm(Confirmation::RollBack),
                        ),
                        ("Start another migration", Icon::Plus, Intent::NewMigration),
                        (
                            "Open Job Center",
                            Icon::Jobs,
                            Intent::Go(Route::page(Page::Jobs)),
                        ),
                    ];
                    for (label, icon, next) in steps {
                        let b = Button::new(label)
                            .icon(icon, BUTTON_ICON)
                            .align_start()
                            .full_width();
                        if b.show(ui).clicked() {
                            intent = Some(next);
                        }
                    }
                    text::text(ui, typography::T_CAP, p.text3, SOURCE_UNTOUCHED);
                });
            });
        },
    );
    intent
}

/// One unsupported item: an error tile, its name, and the note under it.
fn line(ui: &mut Ui, name: &str, note: &str) {
    let p = theme::palette(ui);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(LINE_ICO_GAP, 0.0);
        surface::ico(ui, Tone::Err, Icon::Ban, LINE_ICO, LINE_ICON);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            text::rich(ui, typography::T_BODY13, p.text, &[Run::bold(name)]);
            text::rich(ui, typography::T_BODY13, p.text2, &[Run::plain(note)]);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: ResultCounts = ResultCounts {
        ok: 0,
        warn: 0,
        fail: 0,
        skip: 0,
    };

    /// `overall`: the job's status picks the callout, except that a job which only
    /// warned because items were skipped by choice reads Completed.
    #[test]
    fn the_status_picks_the_callout() {
        let label = |status, counts| overall(status, counts).label;
        assert_eq!(label(JobStatus::Completed, NONE), "Completed");
        assert_eq!(
            label(JobStatus::CompletedWithWarnings, NONE),
            "Completed with Warnings"
        );
        let skipped = ResultCounts { skip: 1, ..NONE };
        assert_eq!(
            label(JobStatus::CompletedWithWarnings, skipped),
            "Completed"
        );
        for counts in [
            ResultCounts { warn: 1, ..skipped },
            ResultCounts { fail: 1, ..skipped },
        ] {
            assert_eq!(
                label(JobStatus::CompletedWithWarnings, counts),
                "Completed with Warnings"
            );
        }
        // Only a warning job is reread; a failed one stays failed.
        assert_eq!(label(JobStatus::Failed, skipped), "Failed");
        let tones = [
            (JobStatus::Completed, Tone::Ok),
            (JobStatus::CompletedWithWarnings, Tone::Warn),
            (JobStatus::Failed, Tone::Err),
            (JobStatus::Interrupted, Tone::Warn),
            (JobStatus::Cancelled, Tone::Neutral),
            (JobStatus::Running, Tone::Info),
            (JobStatus::Paused, Tone::Warn),
            (JobStatus::Queued, Tone::Neutral),
        ];
        for (status, tone) in tones {
            assert_eq!(overall(status, NONE).tone, tone, "{status:?}");
        }
    }
}
