//! Verification (`Verification.dc.html` in the wizard): what the destination holds after
//! a finished job, item by item. A result is only called Passed when it was checked;
//! guided items cannot be, so they stay Unverified.

use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, Vec2, vec2};

use super::preview::NAME;
use super::progress::focused;
use super::{MigrationPage, destination_device};
use crate::application::services::workspace::{
    ItemOutcome, JobResult, Method, RunStatus, WorkspaceState, is_finished, job_results,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::table::{Col, Table};
use crate::ui::components::{surface, table, text};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Verification";
const SUBTITLE_HEAD: &str = "Post-migration checks on ";
const SUBTITLE_TAIL: &str = ". A result is only called Passed when it was actually checked.";
const NO_DESTINATION: &str = "—";
pub(super) const GATE: &str = "Run verification to see results.";
const EMPTY_TITLE: &str = "Not verified yet";
const EMPTY_TEXT: &str =
    "Verification compares files, versions and settings on the destination with the package.";
const NO_ROWS: &str = "No rows for this filter";
const BUTTON_ICON: f32 = 14.0;
/// `.g4` here: `repeat(auto-fit,minmax(150px,1fr))`, 16 apart; four stats.
const STAT_MIN: f32 = 150.0;
const STAT_GAP: f32 = SPACE_4;
const STATS: usize = 4;
/// `.row.wrap{gap:8px}` holds the chips (`.chips`, 6 apart), a `.sp`, the 180px bar and
/// its caption.
const TOOLBAR_GAP: f32 = SPACE_2;
const CHIP_GAP: f32 = 6.0;
const CHIP_HEIGHT: f32 = 26.0;
const BAR_WIDTH: f32 = 180.0;
const BAR_HEIGHT: f32 = 6.0;
const CAPTION_HEIGHT: f32 = 16.0;
/// The Detail cells' `max-width:380px`.
const DETAIL_MAX: f32 = 380.0;
const COLUMNS: [Col; 4] = [Col::AUTO, Col::AUTO, Col::AUTO, Col::AUTO.max(DETAIL_MAX)];

/// What a result is called (`VM`). A guided item is Unverified whatever it reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pass,
    Warn,
    Fail,
    Skip,
    Unver,
}

impl Kind {
    fn of(result: &JobResult) -> Self {
        if result.method == Method::Guided {
            return Self::Unver;
        }
        match result.outcome {
            ItemOutcome::Ok => Self::Pass,
            ItemOutcome::Warn => Self::Warn,
            ItemOutcome::Fail => Self::Fail,
            ItemOutcome::Skip => Self::Skip,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pass => "Passed",
            Self::Warn => "Passed with warnings",
            Self::Fail => "Failed",
            Self::Skip => "Skipped",
            Self::Unver => "Unverified",
        }
    }

    fn tone(self) -> Tone {
        match self {
            Self::Pass => Tone::Ok,
            Self::Warn => Tone::Warn,
            Self::Fail => Tone::Err,
            Self::Skip => Tone::Neutral,
            Self::Unver => Tone::Info,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Pass => Icon::Checkc,
            Self::Warn => Icon::Alert,
            Self::Fail => Icon::Xc,
            Self::Skip => Icon::Skip,
            Self::Unver => Icon::Info,
        }
    }
}

/// What a method's verification looks at (`CHK`).
fn checks_run(method: Method) -> &'static str {
    match method {
        Method::Reinstall => "Installed version, file hashes, launch probe, settings",
        Method::Export => "Config file hashes, settings applied",
        Method::Copy => "File count, SHA-256 of every file",
        Method::Dump => "Row counts, checksums, connection test",
        Method::Guided => "Cannot be checked automatically",
        Method::Skip => "Not applicable",
    }
}

/// The filter chips, in the mockup's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Only(Kind),
}

impl Filter {
    const ALL: [Self; 6] = [
        Self::All,
        Self::Only(Kind::Pass),
        Self::Only(Kind::Warn),
        Self::Only(Kind::Fail),
        Self::Only(Kind::Unver),
        Self::Only(Kind::Skip),
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Only(Kind::Pass) => "Passed",
            Self::Only(Kind::Warn) => "Warnings",
            Self::Only(Kind::Fail) => "Failed",
            Self::Only(Kind::Unver) => "Unverified",
            Self::Only(Kind::Skip) => "Skipped",
        }
    }

    fn keeps(self, kind: Kind) -> bool {
        self == Self::All || self == Self::Only(kind)
    }
}

/// The page's own state: the filter, which starts over each time the step is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VerifyView {
    filter: Filter,
}

/// Why Continue is disabled on Verification (`stepGate`'s `verify`): until the followed
/// job has been verified.
pub(super) fn blocker(ws: &WorkspaceState) -> Option<&'static str> {
    let verified = focused(ws).is_some_and(|j| ws.verification.of(&j.id).0 == RunStatus::Done);
    (!verified).then_some(GATE)
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let job = focused(ws);
    let (status, completed) = job.map_or((RunStatus::Idle, 0), |j| ws.verification.of(&j.id));
    let results = job.map_or_else(Vec::new, |j| job_results(ws, j));
    let shown = if status == RunStatus::Done {
        results.len()
    } else {
        completed.min(results.len())
    };
    let revealed: Vec<(Kind, &JobResult)> =
        results[..shown].iter().map(|r| (Kind::of(r), r)).collect();
    let count = |kind: Kind| revealed.iter().filter(|(k, _)| *k == kind).count();
    let finished = job.is_some_and(is_finished);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let destination = destination_device(page, ws).map_or(NO_DESTINATION, |d| d.name.as_str());
    let subtitle = [
        Run::plain(SUBTITLE_HEAD),
        Run::bold(destination),
        Run::plain(SUBTITLE_TAIL),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        let id = || job.map(|j| j.id.clone()).unwrap_or_default();
        match status {
            RunStatus::Idle | RunStatus::Blocked => {
                let run = Button::new("Verify destination")
                    .icon(Icon::Shieldcheck, BUTTON_ICON)
                    .primary()
                    .enabled(finished);
                if run.show(ui).clicked() {
                    intent = Some(Intent::VerifyJob(id()));
                }
            }
            RunStatus::Done => {
                if Button::new("Verify again")
                    .icon(Icon::Refresh, BUTTON_ICON)
                    .show(ui)
                    .clicked()
                {
                    intent = Some(Intent::VerifyJob(id()));
                }
            }
            RunStatus::Running => {}
        }
    });
    if let Some(job) = job.filter(|_| !finished) {
        let text = format!(
            "Job {} is {}. Verification needs a finished job.",
            job.id,
            job.status.label().to_lowercase()
        );
        surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
            surface::callout_text(ui, &[Run::plain(&text)]);
        });
    }
    stats(
        ui,
        [
            count(Kind::Pass),
            count(Kind::Warn),
            count(Kind::Fail),
            count(Kind::Skip) + count(Kind::Unver),
        ],
    );
    let counts = Filter::ALL.map(|f| match f {
        Filter::All => revealed.len(),
        Filter::Only(kind) => count(kind),
    });
    let percent = if results.is_empty() {
        0.0
    } else {
        (shown as f32 / results.len() as f32 * 100.0).round()
    };
    let progress = match status {
        RunStatus::Running => format!(
            "Checking item {} of {}",
            (shown + 1).min(results.len()),
            results.len()
        ),
        RunStatus::Done => format!("All {} items checked", results.len()),
        _ => "Not started".to_owned(),
    };
    toolbar(ui, &mut page.verify, counts, percent, &progress);
    let rows: Vec<&(Kind, &JobResult)> = revealed
        .iter()
        .filter(|(k, _)| page.verify.filter.keeps(*k))
        .collect();
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if status == RunStatus::Idle {
            surface::empty(
                ui,
                Icon::Shieldcheck,
                Tone::Neutral,
                EMPTY_TITLE,
                EMPTY_TEXT,
                |_| {},
            );
        }
        if !rows.is_empty() {
            result_table(ui, &rows);
        }
        if shown > 0 && rows.is_empty() {
            surface::empty_bare(ui, NO_ROWS, |_| {});
        }
    });
    if status == RunStatus::Done {
        let fails = count(Kind::Fail);
        let warnings = count(Kind::Warn) + count(Kind::Unver);
        let (tone, icon, message) = if fails > 0 {
            (
                Tone::Err,
                Icon::Xc,
                format!(
                    "{fails} item failed verification. Open Results to retry it or review the report."
                ),
            )
        } else if warnings > 0 {
            (
                Tone::Warn,
                Icon::Alert,
                "Verified with warnings. Unverified items need a manual check on the destination."
                    .to_owned(),
            )
        } else {
            (
                Tone::Ok,
                Icon::Checkc,
                "Everything checked passed.".to_owned(),
            )
        };
        surface::callout(ui, tone, icon, |ui| {
            surface::callout_text(ui, &[Run::plain(&message)]);
        });
    }
    intent
}

/// Passed, Passed with warnings, Failed, and Skipped / Unverified.
fn stats(ui: &mut Ui, counts: [usize; STATS]) {
    const LABELS: [&str; STATS] = [
        "Passed",
        "Passed with warnings",
        "Failed",
        "Skipped / Unverified",
    ];
    surface::auto_fit(
        ui,
        "verify-stats",
        STATS,
        STAT_MIN,
        STAT_GAP,
        |i, ui, height| {
            let value = counts[i].to_string();
            surface::stat(ui, LABELS[i], &value, height.unwrap_or(0.0), |_| {});
        },
    );
}

/// Item indices of the toolbar's flex lines (`flex-wrap`): an item joins the line while
/// it fits `gap` after the one before.
fn flow(widths: &[f32], gap: f32, available: f32) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut x = 0.0;
    for (i, width) in widths.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if x + gap + width <= available => {
                line.push(i);
                x += gap + width;
            }
            _ => {
                lines.push(vec![i]);
                x = *width;
            }
        }
    }
    lines
}

/// The filter chips, then (past a `.sp` that takes the spare width) the progress bar and
/// its caption. When they do not fit on one line the flex row wraps, 8px below.
fn toolbar(ui: &mut Ui, view: &mut VerifyView, counts: [usize; 6], percent: f32, caption: &str) {
    let p = theme::palette(ui);
    let chips = |ui: &mut Ui, view: &mut VerifyView| {
        ui.spacing_mut().item_spacing.x = CHIP_GAP;
        for (filter, n) in Filter::ALL.into_iter().zip(counts) {
            let on = view.filter == filter;
            if badge::chip_tally(ui, filter.label(), &n.to_string(), on).clicked() {
                view.filter = filter;
            }
        }
    };
    let mut measure = ui.new_child(
        UiBuilder::new()
            .id_salt("verify-chips-measure")
            .layout(Layout::left_to_right(Align::Center))
            .invisible(),
    );
    chips(&mut measure, &mut VerifyView::default());
    let chips_width = measure.min_rect().width();
    let caption_width = typography::T_CAP
        .galley(ui, caption, p.text3, None)
        .size()
        .x;
    // The chips, the `.sp` (no width of its own), the bar, the caption.
    let widths = [chips_width, 0.0, BAR_WIDTH, caption_width];
    let heights = [CHIP_HEIGHT, 0.0, BAR_HEIGHT, CAPTION_HEIGHT];
    let origin = ui.cursor().min;
    let available = ui.available_width();
    let mut y = 0.0;
    for (n, line) in flow(&widths, TOOLBAR_GAP, available).iter().enumerate() {
        if n > 0 {
            y += TOOLBAR_GAP;
        }
        let height = line.iter().map(|&i| heights[i]).fold(0.0, f32::max);
        // From the `.sp` on, items sit against the right edge.
        let spacer = line.iter().position(|&i| i == 1);
        let mut left = 0.0;
        let mut places = Vec::new();
        for (k, &i) in line.iter().enumerate() {
            let x = if spacer.is_some_and(|s| k > s) {
                let rest: f32 = line[k..].iter().map(|&j| widths[j]).sum::<f32>()
                    + (line.len() - 1 - k) as f32 * TOOLBAR_GAP;
                available - rest
            } else {
                let x = left;
                left += widths[i] + TOOLBAR_GAP;
                x
            };
            places.push((i, x));
        }
        for (i, x) in places {
            if i == 1 {
                continue;
            }
            let size = vec2(widths[i], heights[i]);
            let at = origin + vec2(x, y + (height - size.y) / 2.0);
            let mut cell = ui.new_child(
                UiBuilder::new()
                    .id_salt(("verify-toolbar", i))
                    .max_rect(Rect::from_min_size(at, size))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            match i {
                0 => chips(&mut cell, view),
                2 => {
                    surface::bar(&mut cell, percent, Tone::Neutral, false);
                }
                _ => {
                    text::text(&mut cell, typography::T_CAP, p.text3, caption);
                }
            }
        }
        y += height;
    }
    ui.allocate_rect(
        Rect::from_min_size(origin, vec2(available, y)),
        Sense::hover(),
    );
}

/// The checked items: name over method, what was checked, the result, and why.
fn result_table(ui: &mut Ui, rows: &[&(Kind, &JobResult)]) {
    let p = theme::palette(ui);
    Table::new(&COLUMNS, rows.len()).show(
        ui,
        |ui, c| {
            table::th(ui, ["Item", "Checks run", "Result", "Detail"][c]);
        },
        |ui, r, c| {
            let (kind, result) = rows[r];
            match c {
                0 => {
                    text::text(ui, NAME, p.text, &result.name);
                    text::text(ui, typography::T_CAP, p.text3, result.method.label());
                }
                1 => {
                    table::td(ui, p.text2, checks_run(result.method));
                }
                2 => {
                    table::td_badge(ui, kind.tone(), Some(kind.icon()), kind.label());
                }
                _ => {
                    table::td(ui, p.text2, result.message);
                }
            }
        },
    );
}
