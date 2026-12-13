//! Reports (`Reports.dc.html`): evidence of a finished job, in seven tabs — Summary,
//! Items, Verification, Inventory, Packages, Audit log and Export — generated from the
//! job records and read-only. The Job select picks whose record the page shows (it
//! follows the focused job, `focus`), and Export writes nothing: it says what it would
//! generate (item 14 owns the formats).

use eframe::egui::{Align, Layout, Sense, Ui, vec2};

use crate::application::services::workspace::{
    CatalogItem, EventKind, ItemOutcome, JobResult, JobStatus, PackageSummary, ResultCounts,
    RunStatus, Support, Validation, WorkspaceState, format_size, job_results,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::form::{self, Input, Tab};
use crate::ui::components::table::{Col, Table};
use crate::ui::components::{surface, table, text};
use crate::ui::pages::jobs;
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Reports";
const SUBTITLE: &str = "Evidence of what was migrated, verified and changed. Reports are \
     generated from job records and are never edited afterwards.";
/// The header's Job select and Export button (`size="14"` icons).
const HEADER_ICON: f32 = 14.0;
/// The seven tabs, in the mockup's order (`names`).
const TABS: [&str; 7] = [
    "Summary",
    "Items",
    "Verification",
    "Inventory",
    "Packages",
    "Audit log",
    "Export",
];
/// The summary tiles: `repeat(auto-fit,minmax(150px,1fr))`, 16 apart.
const STAT_MIN: f32 = 150.0;
const GRID_GAP: f32 = SPACE_4;
/// The job card's `.kv` label column (the mockup's default `minmax(110px,160px)`).
const KV_LABEL: f32 = 110.0;
/// The Items table's Detail cells (`max-width:340px`).
const DETAIL_MAX: f32 = 340.0;
/// The Verification rows: a 26px tile with a 14px glyph, 12 apart from the text.
const CHECK_ICO: f32 = 26.0;
const CHECK_ICON: f32 = 14.0;
const CHECK_GAP: f32 = 12.0;
/// A verification row pads 10px above and below, with a border below.
const CHECK_PAD: f32 = 10.0;
/// The audit log's search box (`width:260px`) and its 12px lead to the caption.
const SEARCH_WIDTH: f32 = 260.0;
/// The timeline rows' tile: a 12px glyph in its 26px disc.
const TL_ICON: f32 = 12.0;
/// The export card's body is `max-width:560px`.
const EXPORT_MAX: f32 = 560.0;
/// The bold 13px titles of the check rows and the mockup's `.t-sub` captions.
const ROW_TITLE: TextSpec = typography::T_BODY13;
const NOTE_GAP: f32 = 2.0;

/// The export formats (`Format`).
const FORMATS: [&str; 4] = ["PDF", "HTML", "JSON", "CSV (items only)"];
/// What an export can include, in the mockup's `INC` order.
const INCLUDES: [&str; 4] = [
    "Item results",
    "Verification evidence",
    "Source inventory snapshot",
    "Audit log entries",
];

/// The page's view state: the tab (`st.tab`), the audit filter (`st.q`), the export
/// format (`st.fmt`) and what to include (`st.inc`). The mockup remounts the component
/// on every visit, so it starts over; `pages::show` resets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportsView {
    pub tab: usize,
    pub query: String,
    pub format: usize,
    pub include: [bool; 4],
}

impl Default for ReportsView {
    /// `constructor`: Summary, no filter, PDF, and the mockup's initial include set.
    fn default() -> Self {
        Self {
            tab: 0,
            query: String::new(),
            format: 0,
            include: [true, true, true, false],
        }
    }
}

pub fn show(ui: &mut Ui, view: &mut ReportsView, ws: &WorkspaceState) -> Option<Intent> {
    let job = ws.jobs.iter().find(|j| j.id == ws.focus_job)?;
    let results = job_results(ws, job);
    let counts = ResultCounts::of(&results);
    let unsupported = ws.items.iter().filter(|i| i.locked()).count();
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        job_select(ui, ws, &mut intent);
        if Button::new("Export")
            .icon(Icon::Download, HEADER_ICON)
            .primary()
            .show(ui)
            .clicked()
        {
            view.tab = 6;
        }
    });
    let tabs: Vec<Tab> = TABS.iter().map(|t| Tab::new(t)).collect();
    form::tabs(ui, &mut view.tab, &tabs);
    match view.tab {
        0 => summary(ui, ws, job, &results, counts, unsupported),
        1 => items(ui, &results),
        2 => verification(ui, ws, job, &results),
        3 => inventory(ui, ws),
        4 => packages(ui, ws),
        5 => audit(ui, view, ws),
        6 => export(ui, view, job, counts, unsupported, &mut intent),
        _ => {}
    }
    intent
}

/// The header's Job select: every job id and title, the focused one picked. A pick
/// asks the shell to follow that job (`focus`).
fn job_select(ui: &mut Ui, ws: &WorkspaceState, intent: &mut Option<Intent>) {
    let labels: Vec<String> = ws
        .jobs
        .iter()
        .map(|j| format!("{} \u{b7} {}", j.id, j.title))
        .collect();
    let options: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut picked = ws
        .jobs
        .iter()
        .position(|j| j.id == ws.focus_job)
        .unwrap_or(0);
    // The mockup puts the label beside the select (`flex-direction:row`), not above it.
    let p = theme::palette(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        text::text(ui, typography::T_LABEL, p.text2, "Job");
        let width = form::select_width(ui, &options);
        let response = form::select(ui, "rp-job", &mut picked, &options, Some(width), true);
        if response.changed()
            && let Some(job) = ws.jobs.get(picked)
        {
            *intent = Some(Intent::FocusJob(job.id.clone()));
        }
    });
}

/// Summary (`t.summary`): the five count tiles, the outcome callout, and the job card.
fn summary(
    ui: &mut Ui,
    ws: &WorkspaceState,
    job: &crate::application::services::workspace::JobSummary,
    results: &[JobResult],
    counts: ResultCounts,
    unsupported: usize,
) {
    let tiles: [(&str, usize, Tone); 5] = [
        ("Completed", counts.ok, Tone::Ok),
        ("With warnings", counts.warn, Tone::Warn),
        ("Failed", counts.fail, Tone::Err),
        ("Skipped", counts.skip, Tone::Neutral),
        ("Unsupported", unsupported, Tone::Info),
    ];
    surface::auto_fit(
        ui,
        "reports-tiles",
        tiles.len(),
        STAT_MIN,
        GRID_GAP,
        |i, ui, height| {
            let (label, n, tone) = tiles[i];
            surface::stat_dot(ui, tone, label, &n.to_string(), height.unwrap_or(0.0));
        },
    );
    let (tone, icon, outcome) = outcome_of(job.status);
    surface::callout(ui, tone, icon, |ui| {
        surface::callout_text(ui, &[Run::plain(outcome)]);
    });
    // The job card: route, transfer, started, duration, source changes and data.
    // The mockup only reports a size when at least one item did not skip; otherwise
    // it reads 0 B.
    let size: u64 = if results.iter().any(|r| r.outcome != ItemOutcome::Skip) {
        job.items
            .iter()
            .filter_map(|(id, _)| ws.items.iter().find(|i| &i.id == id))
            .map(|i| i.size_mb)
            .sum()
    } else {
        0
    };
    let duration = format!("{} min {} s", job.elapsed / 60, job.elapsed % 60);
    let data = format!("{} across {} items", format_size(size), job.items.len());
    let route = format!(
        "{} to {}",
        jobs::device_name(&ws.devices, &job.source),
        jobs::device_name(&ws.devices, &job.destination)
    );
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, &format!("{} \u{b7} {}", job.id, job.title));
        });
        surface::card_body(ui, false, |ui| {
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Route", &route);
                kv.text("Transfer", &job.transfer);
                kv.text("Started", &job.started);
                kv.text("Duration", &duration);
                kv.text("Source changes", "None. The source is read-only.");
                kv.text("Data", &data);
            });
        });
    });
}

/// How a job's status reads on the callout (`O`), word for word.
fn outcome_of(status: JobStatus) -> (Tone, Icon, &'static str) {
    match status {
        JobStatus::Completed => (Tone::Ok, Icon::Checkc, "Completed. Every item migrated."),
        JobStatus::CompletedWithWarnings => (
            Tone::Warn,
            Icon::Alert,
            "Completed with warnings. Review the Items tab.",
        ),
        JobStatus::Failed => (
            Tone::Err,
            Icon::Xc,
            "Failed. No item completed. See Items for the reason.",
        ),
        JobStatus::Interrupted => (
            Tone::Warn,
            Icon::Alert,
            "Interrupted. This job is not finished and is waiting for recovery.",
        ),
        JobStatus::Running => (
            Tone::Info,
            Icon::Loader,
            "Still running. Figures update as the job progresses.",
        ),
        JobStatus::Paused => (Tone::Warn, Icon::Pause, "Paused."),
        JobStatus::Queued => (
            Tone::Info,
            Icon::Clock,
            "Queued. Nothing has been migrated yet.",
        ),
        JobStatus::Cancelled => (
            Tone::Info,
            Icon::Ban,
            "Cancelled. Data written before cancellation was kept.",
        ),
    }
}

/// Items (`t.items`): the results table, read-only.
fn items(ui: &mut Ui, results: &[JobResult]) {
    let p = theme::palette(ui);
    const COLUMNS: [Col; 6] = [
        Col::AUTO,
        Col::AUTO,
        Col::AUTO,
        Col::NUM,
        Col::AUTO,
        Col::AUTO.max(DETAIL_MAX),
    ];
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        Table::new(&COLUMNS, results.len()).show(
            ui,
            |ui, c| {
                table::th(
                    ui,
                    ["Item", "Category", "Method", "Size", "Status", "Detail"][c],
                );
            },
            |ui, r, c| {
                let result = &results[r];
                match c {
                    0 => {
                        text::text(ui, ROW_TITLE.with_weight(600.0), p.text, &result.name);
                    }
                    1 => {
                        table::td(ui, p.text2, &result.category);
                    }
                    2 => {
                        table::td(ui, p.text2, result.method.label());
                    }
                    3 => {
                        table::td(ui, p.text2, &format_size(result.size_mb));
                    }
                    4 => {
                        let (label, tone, icon) = status_look(result.outcome);
                        table::td_badge(ui, tone, Some(icon), label);
                    }
                    _ => {
                        table::td(ui, p.text2, result.message);
                    }
                }
            },
        );
    });
}

/// An item's status label, tone and icon (Results' `status_look`).
fn status_look(outcome: ItemOutcome) -> (&'static str, Tone, Icon) {
    match outcome {
        ItemOutcome::Ok => ("Completed", Tone::Ok, Icon::Checkc),
        ItemOutcome::Warn => ("Completed with warnings", Tone::Warn, Icon::Alert),
        ItemOutcome::Fail => ("Failed", Tone::Err, Icon::Xc),
        ItemOutcome::Skip => ("Skipped", Tone::Neutral, Icon::Skip),
    }
}

/// Verification (`t.verify`): the badge, one evidence row per result, or the not-run
/// note.
fn verification(
    ui: &mut Ui,
    ws: &WorkspaceState,
    job: &crate::application::services::workspace::JobSummary,
    results: &[JobResult],
) {
    let p = theme::palette(ui);
    let (status, _) = ws.verification.of(&job.id);
    let done = status == RunStatus::Done;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Verification evidence");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if done {
                    badge::badge(ui, Tone::Ok, None, "Verified");
                } else {
                    badge::badge(ui, Tone::Warn, None, "Not verified");
                }
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if done {
                for result in results {
                    let (tone, icon) = verify_look(result);
                    check_row(ui, result, tone, icon);
                }
            } else {
                ui.add_space(8.0);
                text::text(
                    ui,
                    typography::T_SUB,
                    p.text2,
                    "Verification has not run for this job. Open Verification from the \
                     migration workflow to run it.",
                );
            }
        });
    });
}

/// The tile a verification row carries (`ST`): the guided method reads Info, and a
/// skipped item has no status tone.
fn verify_look(result: &JobResult) -> (Tone, Icon) {
    if result.method == crate::application::services::workspace::Method::Guided {
        return (Tone::Info, Icon::Info);
    }
    match result.outcome {
        ItemOutcome::Ok => (Tone::Ok, Icon::Checkc),
        ItemOutcome::Warn => (Tone::Warn, Icon::Alert),
        ItemOutcome::Fail => (Tone::Err, Icon::Xc),
        ItemOutcome::Skip => (Tone::Neutral, Icon::Skip),
    }
}

/// One verification row: the toned tile, the item's bold name, its message, a 10px
/// pad above and below and a border below (`t.verify`).
fn check_row(ui: &mut Ui, result: &JobResult, tone: Tone, icon: Icon) {
    let p = theme::palette(ui);
    ui.add_space(CHECK_PAD);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = CHECK_GAP;
            ui.set_min_height(CHECK_ICO);
            surface::ico(ui, tone, icon, CHECK_ICO, CHECK_ICON);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = NOTE_GAP;
                text::text(ui, ROW_TITLE.with_weight(600.0), p.text, &result.name);
                text::text(ui, typography::T_SUB, p.text2, result.message);
            });
        });
    });
    ui.add_space(CHECK_PAD);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        eframe::epaint::Stroke::new(1.0, p.border),
    );
}

/// Inventory (`t.inventory`): the snapshot's applications with their support.
fn inventory(ui: &mut Ui, ws: &WorkspaceState) {
    let p = theme::palette(ui);
    const COLUMNS: [Col; 5] = [Col::AUTO, Col::AUTO, Col::AUTO, Col::NUM, Col::AUTO];
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Source inventory snapshot");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                text::text(ui, typography::T_CAP, p.text3, &snapshot(ws));
            });
        });
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        Table::new(&COLUMNS, ws.items.len()).show(
            ui,
            |ui, c| {
                table::th(
                    ui,
                    [
                        "Application or data",
                        "Version",
                        "Publisher",
                        "Size",
                        "Support",
                    ][c],
                );
            },
            |ui, r, c| {
                let item = &ws.items[r];
                match c {
                    0 => {
                        text::text(ui, ROW_TITLE.with_weight(500.0), p.text, &item.name);
                    }
                    1 => {
                        table::td(ui, p.text2, &item.version);
                    }
                    2 => {
                        table::td(ui, p.text2, &item.publisher);
                    }
                    3 => {
                        table::td(ui, p.text2, &format_size(item.size_mb));
                    }
                    _ => support_badge(ui, item),
                }
            },
        );
    });
}

/// The snapshot's caption (`SNAP-0412 · read-only`), or a dash before a scan.
fn snapshot(ws: &WorkspaceState) -> String {
    if ws.scan.snapshot.is_empty() {
        "\u{2014}".to_owned()
    } else {
        format!("{} \u{b7} read-only", ws.scan.snapshot)
    }
}

fn support_badge(ui: &mut Ui, item: &CatalogItem) {
    let (label, tone) = match item.support {
        Support::Full => ("Supported", Tone::Ok),
        Support::Partial => ("Partial", Tone::Warn),
        Support::None => ("Unsupported", Tone::Err),
    };
    table::td_badge(ui, tone, None, label);
}

/// Packages (`t.packages`): every package with its last validation.
fn packages(ui: &mut Ui, ws: &WorkspaceState) {
    let p = theme::palette(ui);
    const COLUMNS: [Col; 5] = [Col::AUTO, Col::AUTO, Col::NUM, Col::AUTO, Col::AUTO];
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        Table::new(&COLUMNS, ws.packages.len()).show(
            ui,
            |ui, c| {
                table::th(
                    ui,
                    ["Package", "Source", "Size", "Created", "Validation"][c],
                );
            },
            |ui, r, c| {
                let package = &ws.packages[r];
                match c {
                    0 => {
                        text::text(ui, ROW_TITLE.with_weight(600.0), p.text, &package.name);
                    }
                    1 => {
                        table::td(ui, p.text2, &package.source);
                    }
                    2 => {
                        table::td(ui, p.text2, &format_size(package.size_mb));
                    }
                    3 => {
                        table::td(ui, p.text2, &package.created);
                    }
                    _ => validation_badge(ui, package),
                }
            },
        );
    });
}

fn validation_badge(ui: &mut Ui, package: &PackageSummary) {
    let (label, tone) = match package.validation {
        Validation::Valid => ("Valid", Tone::Ok),
        Validation::Unverified => ("Unverified", Tone::Warn),
        Validation::Failed => ("Failed check", Tone::Err),
    };
    table::td_badge(ui, tone, None, label);
}

/// Audit log (`t.audit`): the activity list filtered by the search, as a timeline.
fn audit(ui: &mut Ui, view: &mut ReportsView, ws: &WorkspaceState) {
    let p = theme::palette(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        Input::new(&mut view.query)
            .placeholder("Filter the audit log")
            .search()
            .width(SEARCH_WIDTH)
            .show(ui);
        text::text(
            ui,
            typography::T_CAP,
            p.text3,
            "Credentials, tokens and key material are never written to this log.",
        );
    });
    let q = view.query.trim().to_lowercase();
    let entries: Vec<(EventKind, String, String)> = ws
        .activity
        .iter()
        .filter(|e| {
            q.is_empty()
                || format!("{} {}", e.text, e.reference)
                    .to_lowercase()
                    .contains(&q)
        })
        .map(|e| {
            (
                e.kind,
                e.text.clone(),
                format!("{} \u{b7} {}", e.time, e.reference),
            )
        })
        .collect();
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            if entries.is_empty() {
                text::text(ui, typography::T_SUB, p.text3, "No entries match.");
                return;
            }
            for (i, (kind, entry, caption)) in entries.iter().enumerate() {
                let (tone, icon) = event_look(*kind);
                let last = i + 1 == entries.len();
                surface::timeline_item(ui, tone, icon, TL_ICON, last, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    text::text(ui, ROW_TITLE.with_weight(600.0), p.text, entry);
                    text::text(ui, typography::T_CAP, p.text3, caption);
                });
            }
        });
    });
}

/// The timeline dot's tone and glyph by event kind (`KM`).
fn event_look(kind: EventKind) -> (Tone, Icon) {
    match kind {
        EventKind::Ok => (Tone::Ok, Icon::Checkc),
        EventKind::Warn => (Tone::Warn, Icon::Alert),
        EventKind::Err => (Tone::Err, Icon::Xc),
        EventKind::Info => (Tone::Info, Icon::Info),
    }
}

/// Export (`t.export`): the format, what to include, the safety note, and the two
/// buttons. Generate writes nothing: it raises the mockup's toast.
fn export(
    ui: &mut Ui,
    view: &mut ReportsView,
    job: &crate::application::services::workspace::JobSummary,
    counts: ResultCounts,
    unsupported: usize,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| surface::card_title(ui, "Export report"));
        surface::card_body(ui, false, |ui| {
            ui.set_max_width(EXPORT_MAX);
            ui.spacing_mut().item_spacing.y = 14.0;
            form::field(ui, &[Run::plain("Format")], |ui| {
                form::select(ui, "rp-fmt", &mut view.format, &FORMATS, None, true);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                text::text(ui, typography::T_CAP, p.text3, "Include");
                for (i, label) in INCLUDES.iter().enumerate() {
                    surface::row(ui, 20.0, 8.0, |ui| {
                        form::checkbox(ui, &mut view.include[i], true);
                        text::text(ui, typography::T_BODY13, p.text, label);
                    });
                }
            });
            surface::callout(ui, Tone::Info, Icon::Shield, |ui| {
                surface::callout_text(
                    ui,
                    &[Run::plain(
                        "Reports never include passwords, tokens, private keys or file \
                     contents. Paths are included.",
                    )],
                );
            });
            surface::row(ui, crate::ui::components::button::HEIGHT, SPACE_2, |ui| {
                if Button::new("Generate report")
                    .icon(Icon::Download, HEADER_ICON)
                    .primary()
                    .show(ui)
                    .clicked()
                {
                    *intent = Some(Intent::GenerateReport {
                        job: job.id.clone(),
                        format: FORMATS[view.format],
                    });
                }
                if Button::new("Copy summary")
                    .icon(Icon::Copy, HEADER_ICON)
                    .show(ui)
                    .clicked()
                {
                    ui.ctx().copy_text(copy_text(job, counts, unsupported));
                }
            });
        });
    });
}

/// What Copy summary puts on the clipboard (`sumText`).
fn copy_text(
    job: &crate::application::services::workspace::JobSummary,
    counts: ResultCounts,
    unsupported: usize,
) -> String {
    format!(
        "{} {}: {} completed, {} with warnings, {} failed, {} skipped, {} unsupported. \
         (Simulated)",
        job.id, job.title, counts.ok, counts.warn, counts.fail, counts.skip, unsupported
    )
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{
        Align, Context, Event, FullOutput, Layout, Modifiers, OutputCommand, PointerButton,
        RawInput, Rect, ThemePreference, UiBuilder, pos2, vec2,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{text, texts};

    /// The 1152px page at the 1440 window (`Reports.dc.html`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut ReportsView,
        ws: &WorkspaceState,
        events: Vec<Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE + 312.0, 4000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 4000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(PAGE);
            intent = show(&mut col, view, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn settle(ctx: &Context, view: &mut ReportsView, ws: &WorkspaceState) -> Vec<Shape> {
        run(ctx, view, ws, vec![]);
        let (out, _) = run(ctx, view, ws, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn texts_of(view: &mut ReportsView, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        let s = settle(&ctx, view, ws);
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    /// Clicks `at` on a settled page and returns every frame's output, so a copy
    /// command can be read after a click that raises no intent.
    fn click(
        view: &mut ReportsView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> (FullOutput, Option<Intent>) {
        let ctx = ctx();
        settle(&ctx, view, ws);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut last = run(&ctx, view, ws, vec![Event::PointerMoved(at)]);
        for events in [vec![button(true)], vec![button(false)]] {
            last = run(&ctx, view, ws, events);
            if last.1.is_some() {
                return last;
            }
        }
        last
    }

    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    // ---- the initial page --------------------------------------------------

    /// The page opens on Summary: the header, the seven tabs and the job card.
    #[test]
    fn the_page_opens_on_summary() {
        let w = ws();
        let t = texts_of(&mut ReportsView::default(), w.state());
        assert!(t.iter().any(|s| s == "Reports"));
        assert!(
            t.iter()
                .any(|s| s.starts_with("Evidence of what was migrated"))
        );
        for tab in TABS {
            assert!(t.iter().any(|s| s == tab), "missing tab: {tab}");
        }
        for label in ["Job", "Summary", "Route", "Transfer", "Data"] {
            assert!(t.iter().any(|s| s == label), "missing: {label}");
        }
        assert!(
            t.iter().any(|s| s == "None. The source is read-only."),
            "the source-read-only line is missing"
        );
    }

    /// The tabs switch the body without a remount: Audit log shows its filter.
    #[test]
    fn the_tabs_switch_the_body() {
        let w = ws();
        let state = w.state();
        let view = &mut ReportsView::default();
        let ctx = ctx();
        let s = settle(&ctx, view, state);
        let at = text(&s, "Audit log").center();
        click(view, state, at);
        assert_eq!(view.tab, 5);
        let t = texts_of(view, state);
        assert!(
            t.iter()
                .any(|s| s == "Credentials, tokens and key material are never written to this log.")
        );
    }

    /// The header's Export button opens the Export tab.
    #[test]
    fn export_opens_the_export_tab() {
        let w = ws();
        let view = &mut ReportsView::default();
        let ctx = ctx();
        let s = settle(&ctx, view, w.state());
        let at = text(&s, "Export").center();
        click(view, w.state(), at);
        assert_eq!(view.tab, 6);
        let t = texts_of(view, w.state());
        assert!(t.iter().any(|s| s == "Export report"));
        assert!(t.iter().any(|s| s == "Generate report"));
    }

    /// Generate report asks the shell for this job's report in the chosen format;
    /// nothing is written here.
    #[test]
    fn generate_asks_for_the_chosen_format() {
        let w = ws();
        let state = w.state();
        let view = &mut ReportsView {
            tab: 6,
            format: 1,
            ..ReportsView::default()
        };
        let ctx = ctx();
        let s = settle(&ctx, view, state);
        let at = text(&s, "Generate report").center();
        let (_, intent) = click(view, state, at);
        assert_eq!(
            intent,
            Some(Intent::GenerateReport {
                job: state.focus_job.clone(),
                format: "HTML",
            })
        );
    }

    /// Copy summary puts the mockup's one-line summary on the clipboard.
    #[test]
    fn copy_summary_copies_the_line() {
        let w = ws();
        let state = w.state();
        let view = &mut ReportsView {
            tab: 6,
            ..ReportsView::default()
        };
        let ctx = ctx();
        let s = settle(&ctx, view, state);
        let at = text(&s, "Copy summary").center();
        let (out, intent) = click(view, state, at);
        assert_eq!(intent, None);
        let job = state
            .jobs
            .iter()
            .find(|j| j.id == state.focus_job)
            .expect("the focused job is in the fixture");
        let results = job_results(state, job);
        let counts = ResultCounts::of(&results);
        let unsupported = state.items.iter().filter(|i| i.locked()).count();
        assert!(
            out.platform_output
                .commands
                .contains(&OutputCommand::CopyText(copy_text(
                    job,
                    counts,
                    unsupported
                )))
        );
    }

    /// A filter with no match shows the empty line; clearing it lists the log again.
    #[test]
    fn the_audit_filter_narrows_the_log() {
        let w = ws();
        let state = w.state();
        let view = &mut ReportsView {
            tab: 5,
            query: "no-such-entry".into(),
            ..ReportsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "No entries match."));
        view.query.clear();
        let t = texts_of(view, state);
        assert!(!t.iter().any(|s| s == "No entries match."));
        assert!(
            t.iter()
                .any(|s| s == "Credentials, tokens and key material are never written to this log.")
        );
    }

    /// The include checkboxes start as the mockup's: three on, the audit log off.
    #[test]
    fn export_includes_start_as_the_mockup() {
        let view = ReportsView::default();
        assert_eq!(view.format, 0);
        assert_eq!(view.include, [true, true, true, false]);
        assert_eq!(FORMATS[view.format], "PDF");
    }
}
