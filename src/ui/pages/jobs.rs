//! Job Center (`Jobs.dc.html`): every job on this PC, by Active, Queue and History, with
//! the actions each job's state allows and a details drawer.

use eframe::egui::{Align, Id, Layout, Sense, Ui, Vec2, vec2};

use crate::application::services::workspace::{
    DeviceSummary, JobStatus, JobSummary, WorkspaceState, job_items,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::button_name;
use crate::ui::components::form::{self, Tab};
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{BINDING, overlay, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Job Center";
const SUBTITLE: &str = "All migration jobs on this PC. Pause, resume, reorder the queue, \
     recover or retry according to each job\u{2019}s safe state.";
const PARALLEL_LABEL: &str = "Parallel jobs";
const PARALLEL: [&str; 3] = ["1 (one at a time)", "2", "3"];
const TABS: [&str; 3] = ["Active", "Queue", "History"];
const STATUS_FILTER: [&str; 6] = [
    "All",
    "Completed",
    "Completed with warnings",
    "Failed",
    "Interrupted",
    "Cancelled",
];
/// The statuses the History filter keeps, in the same order (`None` keeps all).
const FILTER_STATUS: [Option<JobStatus>; 6] = [
    None,
    Some(JobStatus::Completed),
    Some(JobStatus::CompletedWithWarnings),
    Some(JobStatus::Failed),
    Some(JobStatus::Interrupted),
    Some(JobStatus::Cancelled),
];
/// `.field` row: the label and the select 6 apart.
const FIELD_GAP: f32 = 6.0;
/// The select's own width in `.field` (`select_width` of its widest option).
const PARALLEL_WIDTH: f32 = 140.0;
/// `.select` and the History bar's row: 32px.
const SELECT_HEIGHT: f32 = 32.0;
const FILTER_ROW: f32 = SELECT_HEIGHT;
const BUTTON_ICON: f32 = 14.0;
const SORT_ICON: f32 = 13.0;
const ICON: f32 = 15.0;
/// A space between inline buttons at 13px: the whitespace the markup leaves.
const INLINE_GAP: f32 = 3.65;
/// A `.btn-s` sits 5px under the top of a 32px icon button on the same line (baseline
/// alignment), so the line is 33px high.
const BTN_DROP: f32 = 5.0;
const ACTIONS_LINE: f32 = 33.0;
const PROGRESS_MIN: f32 = 150.0;
const PCT_WIDTH: f32 = 34.0;
const PCT_GAP: f32 = 8.0;
const BAR_HEIGHT: f32 = 6.0;
const CELL_LINE: f32 = 16.0;
const COLUMNS: [Col; 7] = [
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO.min(PROGRESS_MIN),
    Col::AUTO,
    Col::AUTO.right(),
];
/// `.t-cap.t-num`: the caption with tabular figures.
const CAP_NUM: TextSpec = TextSpec {
    face: Face::Tabular,
    ..typography::T_CAP
};
/// The row button's text: 13px on the cell's 20px line, 600.
const ROW_TITLE: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
const DRAWER_HEAD: f32 = 36.0;
const DRAWER_ICO: f32 = 32.0;
/// `.icon-btn`: the close button.
const CLOSE: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
const DRAWER_ITEM_GAP: f32 = 10.0;
const DRAWER_PCT: f32 = 36.0;
const KV_LABEL: f32 = 160.0;

/// Which tab shows, the History filter and order, and the job whose details are open.
/// The tab outlives the page (`ui.jobsTab`); the rest starts over when the page is
/// shown again (the component remounts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobsView {
    pub tab: usize,
    filter: usize,
    newest: bool,
    open: Option<String>,
}

impl Default for JobsView {
    fn default() -> Self {
        Self {
            tab: 0,
            filter: 0,
            newest: true,
            open: None,
        }
    }
}

impl JobsView {
    #[cfg(test)]
    pub fn for_test(tab: usize, filter: usize, newest: bool, open: Option<&str>) -> Self {
        Self {
            tab,
            filter,
            newest,
            open: open.map(str::to_owned),
        }
    }

    /// The page was left: its component state is gone, the tab stays.
    pub fn leave(&mut self) {
        *self = Self {
            tab: self.tab,
            ..Self::default()
        };
    }
}

/// A job's badge, bar tone and icon (`SM`).
struct Look {
    tone: Tone,
    bar: Tone,
    icon: Icon,
}

fn look(status: JobStatus) -> Look {
    let (tone, bar, icon) = match status {
        JobStatus::Running => (Tone::Info, Tone::Neutral, Icon::Loader),
        JobStatus::Paused => (Tone::Warn, Tone::Warn, Icon::Pause),
        JobStatus::Queued => (Tone::Neutral, Tone::Neutral, Icon::Clock),
        JobStatus::Completed => (Tone::Ok, Tone::Ok, Icon::Checkc),
        JobStatus::CompletedWithWarnings => (Tone::Warn, Tone::Warn, Icon::Alert),
        JobStatus::Failed => (Tone::Err, Tone::Err, Icon::Xc),
        JobStatus::Interrupted => (Tone::Warn, Tone::Warn, Icon::Alert),
        JobStatus::Cancelled => (Tone::Neutral, Tone::Neutral, Icon::Ban),
    };
    Look { tone, bar, icon }
}

/// Running, paused or interrupted: the Active tab (`isActive`).
fn is_active(status: JobStatus) -> bool {
    matches!(
        status,
        JobStatus::Running | JobStatus::Paused | JobStatus::Interrupted
    )
}

/// The jobs of tab `tab`: Active, Queue or History (`sets`).
fn in_tab(tab: usize, job: &JobSummary) -> bool {
    match tab {
        0 => is_active(job.status),
        1 => job.status == JobStatus::Queued,
        _ => !is_active(job.status) && job.status != JobStatus::Queued,
    }
}

/// `nm`: a device's name, or its id when it is gone.
pub(super) fn device_name<'a>(devices: &'a [DeviceSummary], id: &'a str) -> &'a str {
    devices
        .iter()
        .find(|d| d.id == id)
        .map_or(id, |d| d.name.as_str())
}

fn route(devices: &[DeviceSummary], job: &JobSummary) -> String {
    format!(
        "{} to {}",
        device_name(devices, &job.source),
        device_name(devices, &job.destination)
    )
}

/// The rows of the tab, filtered and ordered as History asks.
fn rows<'a>(view: &JobsView, ws: &'a WorkspaceState) -> Vec<&'a JobSummary> {
    let mut rows: Vec<&JobSummary> = ws.jobs.iter().filter(|j| in_tab(view.tab, j)).collect();
    if view.tab == 2 {
        if let Some(status) = FILTER_STATUS[view.filter] {
            rows.retain(|j| j.status == status);
        }
        if !view.newest {
            rows.reverse();
        }
    }
    rows
}

pub fn show(ui: &mut Ui, view: &mut JobsView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let parallel = usize::from(ws.parallel_jobs).clamp(1, 3);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        let p = theme::palette(ui);
        let mut picked = parallel - 1;
        // `.field` as a row: the label and the select, centered on a 32px line.
        let label = typography::T_LABEL.galley(ui, PARALLEL_LABEL, p.text2, None);
        let field = vec2(label.size().x + FIELD_GAP + PARALLEL_WIDTH, SELECT_HEIGHT);
        ui.allocate_ui_with_layout(field, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = FIELD_GAP;
            text::text(ui, typography::T_LABEL, p.text2, PARALLEL_LABEL);
            let select = form::select(
                ui,
                "jobs-parallel",
                PARALLEL_LABEL,
                &mut picked,
                &PARALLEL,
                Some(PARALLEL_WIDTH),
                true,
            );
            if select.changed() {
                intent = Some(Intent::SetParallel(picked as u8 + 1));
            }
        });
        let new = Button::new("New Migration")
            .icon(Icon::Plus, BUTTON_ICON)
            .primary();
        if new.show(ui).clicked() {
            intent = Some(Intent::NewMigration);
        }
    });
    let counts: Vec<String> = (0..3)
        .map(|t| ws.jobs.iter().filter(|j| in_tab(t, j)).count().to_string())
        .collect();
    let tabs: Vec<Tab> = TABS
        .iter()
        .zip(&counts)
        .map(|(label, n)| Tab::new(label).count(n))
        .collect();
    form::tabs(ui, &mut view.tab, &tabs);
    if view.tab == 2 {
        history_bar(ui, view);
    }
    let running = ws.running_jobs();
    if view.tab == 1 {
        let note = format!(
            "Queue order is kept. With {parallel} parallel job{}, {running} running now.",
            if parallel == 1 { "" } else { "s" }
        );
        surface::callout(ui, Tone::Info, Icon::Info, |ui| {
            surface::callout_text(ui, &[Run::plain(&note)]);
        });
    }
    let jobs = rows(view, ws);
    if let Some(next) = table_card(ui, view, ws, &jobs, parallel) {
        intent = Some(next);
    }
    if let Some(next) = drawer(ui, view, ws) {
        intent = Some(next);
    }
    intent
}

/// History's status filter and the order button.
fn history_bar(ui: &mut Ui, view: &mut JobsView) {
    let p = theme::palette(ui);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), FILTER_ROW),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = FIELD_GAP;
            text::text(ui, typography::T_CAP, p.text, "Status");
            let width = form::select_width(ui, &STATUS_FILTER);
            form::select(
                ui,
                "jobs-filter",
                "Status",
                &mut view.filter,
                &STATUS_FILTER,
                Some(width),
                true,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, state) = if view.newest {
                    (Icon::ArrowD, "on")
                } else {
                    (Icon::ArrowU, "off")
                };
                // The count is its own flex item in the button: the runtime renders each binding as a
                // span, and the button's 6px gap falls between it and the text.
                let label = format!("Newest first:{BINDING}{state}");
                let sort = Button::new(&label).icon(icon, SORT_ICON).small();
                if sort.show(ui).clicked() {
                    view.newest = !view.newest;
                }
            });
        },
    );
}

/// The jobs table, with the empty state under its header when there are none.
fn table_card(
    ui: &mut Ui,
    view: &mut JobsView,
    ws: &WorkspaceState,
    jobs: &[&JobSummary],
    parallel: usize,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let full = ws.running_jobs() >= parallel;
    let queue = view.tab == 1;
    let mut intent = None;
    let mut open = None;
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        Table::new(&COLUMNS, jobs.len()).show(
            ui,
            |ui, c| {
                let first = if queue { "Order" } else { "ID" };
                let label = [first, "Job", "Route", "Status", "Progress", "Started", ""][c];
                if !label.is_empty() {
                    table::th(ui, label);
                }
            },
            |ui, r, c| {
                let job = jobs[r];
                match c {
                    0 => {
                        let lead = if queue {
                            format!("#{}", r + 1)
                        } else {
                            job.id.clone()
                        };
                        table::td_mono(ui, &lead);
                    }
                    1 => {
                        let title = if queue {
                            format!("{} {}", job.id, job.title)
                        } else {
                            job.title.clone()
                        };
                        if row_button(ui, &title).clicked() {
                            open = Some(job.id.clone());
                        }
                        let line = format!("{} items \u{b7} {}", job.items.len(), job.transfer);
                        text::text(ui, typography::T_CAP, p.text3, &line);
                    }
                    2 => {
                        table::td(ui, p.text2, &route(&ws.devices, job));
                    }
                    3 => {
                        let look = look(job.status);
                        table::td_badge(ui, look.tone, Some(look.icon), job.status.label());
                    }
                    4 => progress(ui, job),
                    5 => {
                        table::td(ui, p.text2, &job.started);
                    }
                    _ => {
                        if let Some(next) = actions(ui, job, full, parallel) {
                            match next {
                                Next::Intent(i) => intent = Some(i),
                                Next::Open => open = Some(job.id.clone()),
                            }
                        }
                    }
                }
            },
        );
        if jobs.is_empty() {
            let (title, sub) = empty_text(view.tab);
            surface::empty(ui, Icon::Jobs, Tone::Neutral, title, sub, |_| {});
        }
    });
    if open.is_some() {
        view.open = open;
    }
    intent
}

/// What an empty tab says (`empties`).
fn empty_text(tab: usize) -> (&'static str, &'static str) {
    match tab {
        0 => (
            "No active jobs",
            "Start a migration or resume a recoverable job.",
        ),
        1 => (
            "The queue is empty",
            "Jobs you queue appear here in the order they will run.",
        ),
        _ => (
            "No jobs match",
            "Change the status filter to see more history.",
        ),
    }
}

/// `.rowbtn` with the job's title: a borderless button that wraps like text.
fn row_button(ui: &mut Ui, label: &str) -> eframe::egui::Response {
    let p = theme::palette(ui);
    let g = ROW_TITLE.galley(ui, label, p.text, Some(ui.available_width()));
    let (rect, response) = ui.allocate_exact_size(g.size(), Sense::click());
    button_name(&response, label);
    ui.painter().galley(rect.min, g, p.text);
    if response.has_focus() {
        crate::ui::components::focus_ring(ui.painter(), rect, 0);
    }
    response.on_hover_cursor(eframe::egui::CursorIcon::PointingHand)
}

/// `.row{gap:8px}`: the bar and its percentage, 34px wide and right-aligned. The bar
/// grows, so the cell is as wide as the percentage until the column gives it room.
fn progress(ui: &mut Ui, job: &JobSummary) {
    let p = theme::palette(ui);
    let width = table::fill_width(ui, PCT_GAP + PCT_WIDTH);
    ui.allocate_ui_with_layout(
        vec2(width, CELL_LINE),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = PCT_GAP;
            let bar = (width - PCT_GAP - PCT_WIDTH).max(0.0);
            ui.allocate_ui_with_layout(
                vec2(bar, BAR_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    surface::bar(ui, job.pct.round(), look(job.status).bar, false);
                },
            );
            ui.allocate_ui_with_layout(
                vec2(PCT_WIDTH, CELL_LINE),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let label = format!("{}%", job.pct.round());
                    text::text(ui, CAP_NUM, p.text3, &label);
                },
            );
        },
    );
}

enum Next {
    Intent(Intent),
    /// The details drawer.
    Open,
}

/// The row's buttons, in the markup's order: Pause or Resume, Recover, Start now with
/// the two move buttons, Retry, Cancel, and Details.
fn actions(ui: &mut Ui, job: &JobSummary, full: bool, parallel: usize) -> Option<Next> {
    let mut next = None;
    let id = &job.id;
    let status = job.status;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ACTIONS_LINE),
        Layout::left_to_right(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(INLINE_GAP, 0.0);
            if status == JobStatus::Running
                && icon(ui, Icon::Pause, &format!("Pause {id}")).clicked()
            {
                let paused = Intent::SetPaused {
                    job: id.clone(),
                    paused: true,
                };
                next = Some(Next::Intent(paused));
            }
            if status == JobStatus::Paused
                && icon(ui, Icon::Play, &format!("Resume {id}")).clicked()
            {
                let resumed = Intent::SetPaused {
                    job: id.clone(),
                    paused: false,
                };
                next = Some(Next::Intent(resumed));
            }
            if status == JobStatus::Interrupted && small(ui, "Recover", true).clicked() {
                let open = Intent::OpenJob {
                    job: id.clone(),
                    sub: "recovery",
                };
                next = Some(Next::Intent(open));
            }
            if status == JobStatus::Queued {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // The mockup's `title`: the reason while the limit holds the job back.
                    let start = small(ui, "Start now", !full);
                    // A disabled `Button` still senses hover, so `on_hover_text` shows it.
                    let start = if full {
                        start.on_hover_text(limit_reached(parallel))
                    } else {
                        start.on_hover_text(START_NOW)
                    };
                    if start.clicked() {
                        next = Some(Next::Intent(Intent::StartQueued(id.clone())));
                    }
                    for (icon_, later, label) in [
                        (Icon::ArrowU, false, "earlier"),
                        (Icon::ArrowD, true, "later"),
                    ] {
                        if icon(ui, icon_, &format!("Move {id} {label}")).clicked() {
                            let moved = Intent::MoveQueued {
                                job: id.clone(),
                                later,
                            };
                            next = Some(Next::Intent(moved));
                        }
                    }
                });
            }
            if status == JobStatus::Failed && small(ui, "Retry", true).clicked() {
                next = Some(Next::Intent(Intent::RetryJob(id.clone())));
            }
            if matches!(
                status,
                JobStatus::Running | JobStatus::Paused | JobStatus::Queued
            ) && icon(ui, Icon::Stop, &format!("Cancel {id}")).clicked()
            {
                let cancel = Intent::Confirm(Confirmation::CancelListed(id.clone()));
                next = Some(Next::Intent(cancel));
            }
            if icon(ui, Icon::ChevR, &format!("Details for {id}")).clicked() {
                next = Some(Next::Open);
            }
        },
    );
    next
}

const START_NOW: &str = "Start this job now";

/// Start now's `title` while every slot is taken.
fn limit_reached(parallel: usize) -> String {
    format!(
        "Parallel limit reached ({parallel}). Pause or finish a running job, or raise the limit."
    )
}

/// A 32px `.icon-btn` named for screen readers (`aria-label`).
fn icon(ui: &mut Ui, icon: Icon, name: &str) -> eframe::egui::Response {
    use eframe::egui::{Role, WidgetInfo};
    let response = button::icon_button(ui, icon, ICON);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    response
}

/// A `.btn-s`, dropped to the baseline it shares with the icon buttons.
fn small(ui: &mut Ui, label: &str, enabled: bool) -> eframe::egui::Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(BTN_DROP);
        Button::new(label).small().enabled(enabled).show(ui)
    })
    .inner
}

/// The details of `view.open` in a drawer over a scrim.
fn drawer(ui: &mut Ui, view: &mut JobsView, ws: &WorkspaceState) -> Option<Intent> {
    let job = view
        .open
        .as_deref()
        .and_then(|id| ws.jobs.iter().find(|j| j.id == id))?;
    let look = look(job.status);
    let mut close = false;
    let mut progress = false;
    let response = overlay::drawer(ui.ctx(), Id::unique("job-details"), |ui| {
        let p = theme::palette(ui);
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            surface::ico(ui, Tone::Neutral, Icon::Jobs, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - CLOSE;
            ui.allocate_ui_with_layout(
                vec2(width, DRAWER_HEAD),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::rich(ui, typography::T_BODY, p.text, &[Run::bold(&job.id)]);
                    text::text(ui, typography::T_CAP, p.text3, &job.title);
                },
            );
            let x = button::icon_button(ui, Icon::X, DRAWER_ICON);
            button_name(&x, "Close");
            if x.clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            let pct = format!("{}%", job.pct.round());
            surface::row(ui, 20.0, SPACE_2, |ui| {
                badge::badge(ui, look.tone, None, job.status.label());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let spec = TextSpec {
                        face: Face::Tabular,
                        ..typography::T_BODY.with_weight(600.0)
                    };
                    text::text(ui, spec, p.text, &pct);
                });
            });
            surface::bar(ui, job.pct.round(), look.bar, true);
            if let Some(reason) = &job.reason {
                surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
                    surface::callout_text(ui, &[Run::plain(reason)]);
                });
            }
            let route = route(&ws.devices, job);
            let checkpoint = format!("{}%", job.checkpoint);
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Route", &route);
                kv.text("Transfer", &job.transfer);
                kv.text("Started", &job.started);
                kv.text("Last checkpoint", &checkpoint);
            });
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            text::rich(
                ui,
                TextSpec::new(13.0, 20.0, typography::BOLD),
                p.text,
                &[Run::bold("Items")],
            );
            ui.add_space(6.0);
            for item in job_items(ws, job) {
                item_line(ui, &item.name, item.method.label(), item.pct);
            }
        });
        overlay::drawer_footer(ui, |ui| {
            if Button::new("Close").show(ui).clicked() {
                close = true;
            }
            let label = if job.status == JobStatus::Interrupted {
                "Open Recovery"
            } else {
                "Open progress"
            };
            if Button::new(label).primary().show(ui).clicked() {
                progress = true;
            }
        });
    });
    if close || response.should_close() {
        view.open = None;
    }
    progress.then(|| {
        let sub = if job.status == JobStatus::Interrupted {
            "recovery"
        } else {
            "progress"
        };
        view.open = None;
        Intent::OpenJob {
            job: job.id.clone(),
            sub,
        }
    })
}

/// One item of the drawer: its name, method and share, 10px apart under a rule.
fn item_line(ui: &mut Ui, name: &str, method: &str, pct: f32) {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 37.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        eframe::egui::Stroke::new(1.0, p.border),
    );
    let mut line = ui.new_child(
        eframe::egui::UiBuilder::new()
            // The row is centered above its 1px rule.
            .max_rect(rect.with_max_y(rect.bottom() - 1.0))
            .layout(Layout::left_to_right(Align::Center)),
    );
    line.spacing_mut().item_spacing.x = DRAWER_ITEM_GAP;
    let tail = DRAWER_PCT + DRAWER_ITEM_GAP;
    let method_g = typography::T_CAP.galley(&line, method, p.text3, None);
    let name_width = width - tail - method_g.size().x - DRAWER_ITEM_GAP;
    line.allocate_ui_with_layout(
        vec2(name_width.max(0.0), 20.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            text::text(ui, typography::T_BODY13, p.text, name);
        },
    );
    text::text(&mut line, typography::T_CAP, p.text3, method);
    line.allocate_ui_with_layout(
        vec2(DRAWER_PCT, 16.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            let label = format!("{}%", pct.round());
            text::text(ui, CAP_NUM, p.text3, &label);
        },
    );
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2};

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (Edge: `board_probe.py Main.dc.html … 1464`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut JobsView,
        ws: &WorkspaceState,
        width: f32,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(width);
            intent = show(&mut col, view, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn shapes(view: &mut JobsView, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, width, vec![]);
        let (out, _) = run(&ctx, view, ws, width, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn view(tab: usize) -> JobsView {
        JobsView {
            tab,
            ..JobsView::default()
        }
    }

    /// `rect` is painted, to 0.1 (glyph widths drift up to 0.04 a column).
    fn has(shapes: &[Shape], rect: [f32; 4]) -> bool {
        rects(shapes).into_iter().any(|r| {
            let r = r.rect;
            [r.min.x, r.min.y, r.width(), r.height()]
                .iter()
                .zip(rect)
                .all(|(a, e)| (a - e).abs() <= 0.1)
        })
    }

    fn assert_has(shapes: &[Shape], rects: &[[f32; 4]]) {
        for &rect in rects {
            assert!(has(shapes, rect), "no rect {rect:?}");
        }
    }

    /// The last text `label` painted: the drawer's, over the table's behind it.
    fn text_at(shapes: &[Shape], label: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .rfind(|t| t.0 == label)
            .unwrap_or_else(|| panic!("no {label}"))
            .1
    }

    /// Edge at 1464 on Job Center, Active tab (`board_probe.py Main.dc.html … 1464
    /// --replace "page: 'dashboard', step: 'start'" "page: 'jobs', step: 'start'"`).
    #[test]
    fn jobs_active_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let s = shapes(&mut view(0), ws.state(), PAGE);
        // The caption counts the job's items (MX-2041 has 5, MX-2038 has 3).
        text_at(&s, "5 items · Direct PC-to-PC");
        text_at(&s, "3 items · Direct PC-to-PC");
        assert_has(
            &s,
            &[
                // Parallel jobs select and New Migration, centered on one 32px line.
                [867.58, 0.0, 140.0, 32.0],
                [1015.58, 0.0, 136.42, 32.0],
                // The counts of the three tabs, and the selected tab's line.
                [57.19, 84.0, 18.78, 14.0],
                [150.88, 84.0, 18.78, 14.0],
                [248.48, 84.0, 18.64, 14.0],
                [0.0, 108.0, 87.97, 2.0],
                [0.0, 130.0, 1152.0, 152.0],
                // Running and Interrupted.
                [594.56, 185.5, 79.11, 20.0],
                [594.56, 242.5, 96.02, 20.0],
                [724.61, 193.0, 96.53, 6.0],
                [724.61, 250.0, 96.53, 6.0],
                // Pause, Cancel, Details; then Recover, Details.
                [1035.69, 180.0, 32.0, 32.0],
                [1071.34, 180.0, 32.0, 32.0],
                [1107.0, 180.0, 32.0, 32.0],
                [1030.45, 241.5, 72.89, 28.0],
                [1107.0, 236.5, 32.0, 32.0],
            ],
        );
        let label = text_at(&s, "Parallel jobs");
        assert_near(
            &[label.min.x, label.min.y, label.width()],
            &[792.23, 6.0, 69.34],
        );
        let sub = starting(&s, "All migration jobs");
        assert_near(&[sub.min.y, sub.width()], &[36.0, 704.69]);
        let pct = text_at(&s, "43%");
        assert_near(&[pct.min.x, pct.min.y, pct.width()], &[835.8, 188.0, 27.34]);
    }

    /// Edge on the Queue tab: the note, Start now with the two move buttons, Cancel and
    /// Details.
    #[test]
    fn jobs_queue_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let s = shapes(&mut view(1), ws.state(), PAGE);
        assert_has(
            &s,
            &[
                [0.0, 130.0, 1152.0, 44.0],
                [0.0, 194.0, 1152.0, 176.0],
                [573.98, 259.5, 77.19, 20.0],
                [573.98, 328.5, 77.19, 20.0],
                [675.17, 267.0, 84.0, 6.0],
                [922.05, 258.5, 81.64, 28.0],
                [1003.69, 253.5, 32.0, 32.0],
                [1035.69, 253.5, 32.0, 32.0],
                [1071.34, 253.5, 32.0, 32.0],
                [1107.0, 253.5, 32.0, 32.0],
                [922.05, 327.5, 81.64, 28.0],
                [1003.69, 322.5, 32.0, 32.0],
            ],
        );
        let note = starting(&s, "Queue order is kept");
        assert_near(&[note.min.x, note.width()], &[41.0, 340.98]);
        text_at(
            &s,
            "Queue order is kept. With 2 parallel jobs, 1 running now.",
        );
        // Two-line titles carry the id in front, and the lead is the place in line.
        text_at(&s, "#1");
        text_at(&s, "#2");
        assert!(
            texts(&s).iter().all(|(t, _)| t != "#0"),
            "places start at 1"
        );
        starting(&s, "MX-2042 Browser profiles");
    }

    /// Edge on History: the status filter and the order button over five rows.
    #[test]
    fn jobs_history_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let s = shapes(&mut view(2), ws.state(), PAGE);
        assert_has(
            &s,
            &[
                [41.78, 130.0, 199.0, 32.0],
                [1010.33, 132.0, 141.67, 28.0],
                [0.0, 182.0, 1152.0, 359.0],
                [580.55, 239.5, 94.64, 20.0],
                [580.55, 308.5, 178.23, 20.0],
                [580.55, 377.5, 94.64, 20.0],
                [580.55, 438.5, 66.14, 20.0],
                [580.55, 499.5, 89.33, 20.0],
                [782.78, 247.0, 84.0, 6.0],
                [1048.33, 437.5, 55.02, 28.0],
                [1107.0, 234.0, 32.0, 32.0],
                [1107.0, 303.0, 32.0, 32.0],
                [1107.0, 372.0, 32.0, 32.0],
                [1107.0, 432.5, 32.0, 32.0],
                [1107.0, 494.0, 32.0, 32.0],
            ],
        );
    }

    /// Edge at 984 (the 672px page): the header wraps, the table is wider than the card
    /// and scrolls inside it (what lies past the card's edge is not painted).
    #[test]
    fn jobs_narrow_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let s = shapes(&mut view(0), ws.state(), 672.0);
        assert_has(
            &s,
            &[
                [75.34, 88.0, 140.0, 32.0],
                [223.34, 88.0, 136.42, 32.0],
                [0.0, 196.0, 672.0, 316.0],
                [289.06, 297.5, 79.11, 20.0],
                [409.08, 305.0, 84.0, 6.0],
                [649.34, 292.0, 32.0, 32.0],
                [644.11, 435.5, 72.89, 28.0],
            ],
        );
        let s = shapes(&mut view(1), ws.state(), 672.0);
        assert_has(
            &s,
            &[
                [0.0, 196.0, 672.0, 44.0],
                [0.0, 260.0, 672.0, 288.0],
                [321.23, 355.5, 77.2, 20.0],
                [644.88, 354.5, 81.66, 28.0],
            ],
        );
        let s = shapes(&mut view(2), ws.state(), 672.0);
        assert_has(
            &s,
            &[
                [530.33, 198.0, 141.67, 28.0],
                [0.0, 248.0, 672.0, 531.0],
                [317.3, 321.5, 94.64, 20.0],
            ],
        );
    }

    /// Edge with no queued job, and with no active one: the table header, then the
    /// empty state under it.
    #[test]
    fn jobs_empty_tabs_match_edge() {
        let mut state = SimulatedWorkspace::new(1).state().clone();
        for job in &mut state.jobs {
            if job.status == JobStatus::Queued {
                job.status = JobStatus::Cancelled;
            }
        }
        let s = shapes(&mut view(1), &state, PAGE);
        assert_has(
            &s,
            &[[0.0, 194.0, 1152.0, 213.0], [556.0, 272.0, 40.0, 40.0]],
        );
        let title = text_at(&s, "The queue is empty");
        // A centered paragraph is painted from its middle, to the nearest pixel.
        assert_near(&[title.min.y, title.min.x.round()], &[320.0, 576.0]);
        text_at(&s, "Jobs you queue appear here in the order they will run.");
        for job in &mut state.jobs {
            if is_active(job.status) {
                job.status = JobStatus::Completed;
            }
        }
        let s = shapes(&mut view(0), &state, PAGE);
        assert_has(
            &s,
            &[[0.0, 130.0, 1152.0, 213.0], [556.0, 208.0, 40.0, 40.0]],
        );
        let title = text_at(&s, "No active jobs");
        assert_near(&[title.min.y, title.min.x.round()], &[256.0, 576.0]);
        text_at(&s, "Start a migration or resume a recoverable job.");
        let mut filtered = view(2);
        filtered.filter = 4;
        let s = shapes(&mut filtered, &state, PAGE);
        text_at(&s, "No jobs match");
        text_at(&s, "Change the status filter to see more history.");
    }

    /// Edge's drawer for an interrupted job (`board_probe.py Jobs.dc.html … 1440
    /// --replace "open: ''" "open: 'MX-2038'"`); its left edge is 460 from the right
    /// edge, 1004 in this 1464px window against 956 in the 1416px probe.
    #[test]
    fn jobs_drawer_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let mut open = view(0);
        open.open = Some("MX-2038".into());
        let s = shapes(&mut open, ws.state(), PAGE);
        let at = |x: f32, y: f32, w: f32, h: f32| [x + 48.0, y, w, h];
        assert_has(
            &s,
            &[
                at(973.0, 16.0, 32.0, 32.0),
                at(973.0, 81.0, 80.02, 20.0),
                at(973.0, 117.0, 427.0, 10.0),
                at(973.0, 143.0, 427.0, 44.0),
                at(1209.2, footer_y(&s), 61.31, 32.0),
                at(1278.52, footer_y(&s), 121.48, 32.0),
            ],
        );
        let id = text_at(&s, "MX-2038");
        assert_near(&[id.min.x, id.min.y], &[1061.0, 14.0]);
        let reason = starting(&s, "Destination connection lost");
        assert_near(
            &[reason.min.x, reason.min.y, reason.width()],
            &[1062.0, 156.0, 331.48],
        );
        let route = text_at(&s, "WORKSTATION-OLD to STUDIO-PC");
        assert_near(&[route.min.x, route.min.y], &[1197.0, 216.0]);
        let heading = text_at(&s, "Items");
        assert_near(&[heading.min.x, heading.min.y], &[1021.0, 349.0]);
        let name = text_at(&s, "Visual Studio Code");
        assert_near(&[name.min.x, name.min.y], &[1021.0, 383.0]);
        let method = starting(&s, "Reinstall + restore settings");
        assert_near(&[method.min.y, method.width()], &[385.0, 150.31]);
        text_at(&s, "Open Recovery");
        // A queued job has no reason, and its route wraps in the value column.
        let mut queued = view(1);
        queued.open = Some("MX-2042".into());
        let s = shapes(&mut queued, ws.state(), PAGE);
        assert_has(
            &s,
            &[at(973.0, 81.0, 61.19, 20.0), at(973.0, 117.0, 427.0, 10.0)],
        );
        let route = text_at(&s, "DEV-LAPTOP-2022 to WORKSTATION-NEW");
        assert_near(&[route.min.y, route.height()], &[156.0, 40.0]);
        text_at(&s, "Open progress");
    }

    /// The top of the footer's buttons: they sit at the window's bottom.
    fn footer_y(shapes: &[Shape]) -> f32 {
        rects(shapes)
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| r.height() == 32.0 && (r.width() - 61.31).abs() < 0.1)
            .map(|r| r.min.y)
            .fold(0.0, f32::max)
    }

    fn starting(shapes: &[Shape], prefix: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .find(|t| t.0.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix}"))
            .1
    }

    fn assert_near(actual: &[f32], expected: &[f32]) {
        crate::ui::pages::test_support::assert_near(actual, expected, 0.05);
    }

    fn press(at: eframe::egui::Pos2) -> [Vec<eframe::egui::Event>; 3] {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [
            vec![Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ]
    }

    /// Clicks `at` on a settled page of `view`, and returns what the click asked for.
    fn click(view: &mut JobsView, ws: &WorkspaceState, at: eframe::egui::Pos2) -> Option<Intent> {
        let ctx = ctx();
        run(&ctx, view, ws, PAGE, vec![]);
        run(&ctx, view, ws, PAGE, vec![]);
        let [a, b, c] = press(at);
        run(&ctx, view, ws, PAGE, a);
        run(&ctx, view, ws, PAGE, b);
        run(&ctx, view, ws, PAGE, c).1
    }

    fn centre(x: f32, y: f32, w: f32, h: f32) -> eframe::egui::Pos2 {
        pos2(x + w / 2.0, y + h / 2.0)
    }

    /// The Active tab's buttons ask for what their labels say.
    #[test]
    fn the_active_row_buttons_ask_for_their_job() {
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        let mut v = view(0);
        let intent = click(&mut v, state, centre(1035.69, 180.0, 32.0, 32.0));
        let pause = Intent::SetPaused {
            job: "MX-2041".into(),
            paused: true,
        };
        assert_eq!(intent, Some(pause));
        let intent = click(&mut v, state, centre(1071.34, 180.0, 32.0, 32.0));
        let cancel = Intent::Confirm(Confirmation::CancelListed("MX-2041".into()));
        assert_eq!(intent, Some(cancel));
        let intent = click(&mut v, state, centre(1030.45, 241.5, 72.89, 28.0));
        let recover = Intent::OpenJob {
            job: "MX-2038".into(),
            sub: "recovery",
        };
        assert_eq!(intent, Some(recover));
        assert_eq!(v.open, None);
        // New Migration starts the wizard.
        let intent = click(&mut v, state, centre(1015.58, 0.0, 136.42, 32.0));
        assert_eq!(intent, Some(Intent::NewMigration));
        // The title opens the drawer too.
        let title = text_at(&texts_of(state, 0), "Dev workstation to STUDIO-PC");
        assert_eq!(click(&mut v, state, title.center()), None);
        assert_eq!(v.open.as_deref(), Some("MX-2041"));
        v.open = None;
        // Details open the drawer for that row and ask for nothing.
        assert_eq!(
            click(&mut v, state, centre(1107.0, 236.5, 32.0, 32.0)),
            None
        );
        assert_eq!(v.open.as_deref(), Some("MX-2038"));
    }

    fn texts_of(ws: &WorkspaceState, tab: usize) -> Vec<Shape> {
        shapes(&mut view(tab), ws, PAGE)
    }

    /// Each status has the badge, bar and icon of the mockup's `SM`.
    #[test]
    fn each_status_looks_as_the_mockup_says() {
        use JobStatus::*;
        let table = [
            (Running, Tone::Info, Tone::Neutral, Icon::Loader),
            (Paused, Tone::Warn, Tone::Warn, Icon::Pause),
            (Queued, Tone::Neutral, Tone::Neutral, Icon::Clock),
            (Completed, Tone::Ok, Tone::Ok, Icon::Checkc),
            (CompletedWithWarnings, Tone::Warn, Tone::Warn, Icon::Alert),
            (Failed, Tone::Err, Tone::Err, Icon::Xc),
            (Interrupted, Tone::Warn, Tone::Warn, Icon::Alert),
            (Cancelled, Tone::Neutral, Tone::Neutral, Icon::Ban),
        ];
        for (status, badge, bar, icon) in table {
            let look = look(status);
            assert_eq!(
                (look.tone, look.bar, look.icon),
                (badge, bar, icon),
                "{status:?}"
            );
        }
    }

    /// A paused job resumes, and its pause button is gone.
    #[test]
    fn a_paused_job_offers_resume() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.set_paused("MX-2041", true).expect("paused");
        let state = ws.state();
        let s = shapes(&mut view(0), state, PAGE);
        // Resume, Cancel and Details: three icon buttons, as Pause had.
        assert_has(&s, &[[1035.69, 180.0, 32.0, 32.0]]);
        let intent = click(&mut view(0), state, centre(1035.69, 180.0, 32.0, 32.0));
        let resume = Intent::SetPaused {
            job: "MX-2041".into(),
            paused: false,
        };
        assert_eq!(intent, Some(resume));
    }

    /// Queue's buttons: Start now, Earlier, Later; Start now waits for a free slot.
    #[test]
    fn the_queue_row_buttons_ask_for_their_job() {
        let mut ws = SimulatedWorkspace::new(1);
        let mut v = view(1);
        let start = centre(922.05, 258.5, 81.64, 28.0);
        let intent = click(&mut v, ws.state(), start);
        assert_eq!(intent, Some(Intent::StartQueued("MX-2042".into())));
        let later = centre(1035.69, 253.5, 32.0, 32.0);
        let intent = click(&mut v, ws.state(), later);
        let moved = Intent::MoveQueued {
            job: "MX-2042".into(),
            later: true,
        };
        assert_eq!(intent, Some(moved));
        let earlier = centre(1003.69, 322.5, 32.0, 32.0);
        let intent = click(&mut v, ws.state(), earlier);
        let moved = Intent::MoveQueued {
            job: "MX-2043".into(),
            later: false,
        };
        assert_eq!(intent, Some(moved));
        let cancel = centre(1071.34, 322.5, 32.0, 32.0);
        let intent = click(&mut v, ws.state(), cancel);
        let cancel = Intent::Confirm(Confirmation::CancelListed("MX-2043".into()));
        assert_eq!(intent, Some(cancel));
        // At the parallel limit Start now does nothing.
        ws.set_parallel(1);
        assert_eq!(click(&mut v, ws.state(), start), None);
        let s = shapes(&mut v, ws.state(), PAGE);
        text_at(
            &s,
            "Queue order is kept. With 1 parallel job, 1 running now.",
        );
    }

    /// History's Retry asks for the failed job; the sort button flips the order and the
    /// status filter keeps one status.
    #[test]
    fn history_retries_sorts_and_filters() {
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        let mut v = view(2);
        let retry = centre(1048.33, 437.5, 55.02, 28.0);
        assert_eq!(
            click(&mut v, state, retry),
            Some(Intent::RetryJob("MX-2036".into()))
        );
        let ids =
            |v: &JobsView| -> Vec<String> { rows(v, state).iter().map(|j| j.id.clone()).collect() };
        assert_eq!(
            ids(&v),
            ["MX-2040", "MX-2039", "MX-2037", "MX-2036", "MX-2035"]
        );
        assert_eq!(
            click(&mut v, state, centre(1010.33, 132.0, 141.67, 28.0)),
            None
        );
        assert!(!v.newest);
        assert_eq!(
            ids(&v),
            ["MX-2035", "MX-2036", "MX-2037", "MX-2039", "MX-2040"]
        );
        let s = shapes(&mut v, state, PAGE);
        starting(&s, "Newest first:");
        let off = texts(&s).into_iter().any(|(t, _)| t == "off");
        assert!(off, "the state is its own run");
        v.filter = 3;
        assert_eq!(ids(&v), ["MX-2036"]);
        v.filter = 2;
        assert_eq!(ids(&v), ["MX-2039"]);
        v.filter = 4;
        assert!(ids(&v).is_empty(), "no history job is interrupted");
        v.filter = 5;
        assert_eq!(ids(&v), ["MX-2035"]);
        // Active and Queue ignore the History filter and order.
        v.tab = 0;
        assert_eq!(ids(&v), ["MX-2041", "MX-2038"]);
        v.tab = 1;
        assert_eq!(ids(&v), ["MX-2042", "MX-2043"]);
    }

    /// The tabs split the jobs by status and count them.
    #[test]
    fn each_status_has_one_tab() {
        let statuses = [
            (JobStatus::Running, 0),
            (JobStatus::Paused, 0),
            (JobStatus::Interrupted, 0),
            (JobStatus::Queued, 1),
            (JobStatus::Completed, 2),
            (JobStatus::CompletedWithWarnings, 2),
            (JobStatus::Failed, 2),
            (JobStatus::Cancelled, 2),
        ];
        let ws = SimulatedWorkspace::new(1);
        let mut job = ws.state().jobs[0].clone();
        for (status, tab) in statuses {
            job.status = status;
            let tabs: Vec<usize> = (0..3).filter(|&t| in_tab(t, &job)).collect();
            assert_eq!(tabs, [tab], "{status:?}");
        }
        let s = shapes(&mut view(0), ws.state(), PAGE);
        // 2 active, 2 queued, 5 history.
        for (count, x) in [("2", 63.19), ("2", 156.88), ("5", 254.47)] {
            let hit = texts(&s)
                .into_iter()
                .any(|(t, r)| t == count && (r.min.x - x).abs() < 0.1 && r.min.y < 100.0);
            assert!(hit, "{count} at {x}");
        }
        let intent = click(&mut view(0), ws.state(), centre(185.66, 74.0, 93.44, 36.0));
        assert_eq!(intent, None);
        let mut v = view(0);
        click(&mut v, ws.state(), centre(185.66, 74.0, 93.44, 36.0));
        assert_eq!(v.tab, 2);
    }

    /// The open drawer's close button is an icon: it says "Close".
    #[test]
    fn the_drawers_controls_have_names() {
        use eframe::egui::accesskit::Action;
        let ws = SimulatedWorkspace::new(1);
        let mut v = JobsView {
            open: Some("MX-2038".into()),
            ..view(0)
        };
        let ctx = ctx();
        ctx.enable_accesskit();
        run(&ctx, &mut v, ws.state(), PAGE, vec![]);
        let (out, _) = run(&ctx, &mut v, ws.state(), PAGE, vec![]);
        let nodes = out
            .platform_output
            .accesskit_update
            .expect("accesskit")
            .nodes;
        let names: Vec<_> = nodes
            .iter()
            .filter(|(_, n)| n.supports_action(Action::Click))
            .map(|(_, n)| n.label().unwrap_or_default())
            .collect();
        assert!(names.contains(&"Close"), "{names:?}");
        assert!(!names.contains(&""), "{names:?}");
    }

    /// The drawer's buttons: Close shuts it; Open progress goes to the job's progress,
    /// Open Recovery to its recovery.
    #[test]
    fn the_drawer_closes_and_opens_the_job() {
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        let open = |job: &str| JobsView {
            open: Some(job.into()),
            ..view(0)
        };
        let ctx = ctx();
        let mut v = open("MX-2038");
        run(&ctx, &mut v, state, PAGE, vec![]);
        let (out, _) = run(&ctx, &mut v, state, PAGE, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let close = text_at(&s, "Close").center();
        let go = text_at(&s, "Open Recovery").center();
        let mut v = open("MX-2038");
        assert_eq!(click(&mut v, state, close), None);
        assert_eq!(v.open, None);
        let mut v = open("MX-2038");
        let recovery = Intent::OpenJob {
            job: "MX-2038".into(),
            sub: "recovery",
        };
        assert_eq!(click(&mut v, state, go), Some(recovery));
        assert_eq!(v.open, None);
        let mut v = open("MX-2041");
        let (out, _) = run(&ctx, &mut v, state, PAGE, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let go = text_at(&s, "Open progress").center();
        let progress = Intent::OpenJob {
            job: "MX-2041".into(),
            sub: "progress",
        };
        assert_eq!(click(&mut v, state, go), Some(progress));
        // The X in the header shuts it too.
        let mut v = open("MX-2041");
        assert_eq!(
            click(&mut v, state, pos2(1004.0 + 460.0 - 32.0, 32.0)),
            None
        );
        assert_eq!(v.open, None);
    }

    /// Leaving the page keeps the tab and drops the rest.
    #[test]
    fn leaving_keeps_only_the_tab() {
        let mut v = JobsView::for_test(2, 3, false, Some("MX-2040"));
        v.leave();
        assert_eq!(v, JobsView::for_test(2, 0, true, None));
    }

    /// A job whose device is gone is named by its id.
    #[test]
    fn a_missing_device_is_named_by_its_id() {
        let ws = SimulatedWorkspace::new(1);
        let mut state = ws.state().clone();
        state.devices.clear();
        let job = state.jobs[0].clone();
        assert_eq!(
            route(&state.devices, &job),
            format!("{} to {}", job.source, job.destination)
        );
        let ws = SimulatedWorkspace::new(1);
        assert_eq!(
            route(&ws.state().devices, &ws.state().jobs[0]),
            "WORKSTATION-OLD to STUDIO-PC"
        );
    }

    /// Parallel jobs shows the workspace's limit, and picking another asks for it.
    #[test]
    fn parallel_jobs_asks_for_the_picked_limit() {
        let ctx = ctx();
        let mut ws = SimulatedWorkspace::new(1);
        let mut v = view(0);
        let [a, b, c] = press(centre(867.58, 0.0, 140.0, 32.0));
        run(&ctx, &mut v, ws.state(), PAGE, vec![]);
        run(&ctx, &mut v, ws.state(), PAGE, a);
        run(&ctx, &mut v, ws.state(), PAGE, b);
        run(&ctx, &mut v, ws.state(), PAGE, c);
        let (out, _) = run(&ctx, &mut v, ws.state(), PAGE, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let three = texts(&s)
            .into_iter()
            .filter(|(t, _)| t == "3")
            .map(|t| t.1)
            .next_back()
            .expect("the option 3");
        let [a, b, c] = press(three.center());
        run(&ctx, &mut v, ws.state(), PAGE, a);
        run(&ctx, &mut v, ws.state(), PAGE, b);
        let (_, intent) = run(&ctx, &mut v, ws.state(), PAGE, c);
        assert_eq!(intent, Some(Intent::SetParallel(3)));
        ws.set_parallel(1);
        let s = shapes(&mut view(0), ws.state(), PAGE);
        texts(&s)
            .into_iter()
            .find(|(t, _)| t == "1 (one at a time)")
            .expect("the limit shows");
    }

    /// At 672 the table is wider than its card: a sideways wheel over it scrolls the
    /// columns, and the Actions column comes into view.
    #[test]
    fn a_wide_table_scrolls_inside_its_card() {
        use eframe::egui::{Event, MouseWheelUnit};
        let ctx = ctx();
        let ws = SimulatedWorkspace::new(1);
        let mut v = view(0);
        let width = 672.0;
        let at = pos2(300.0, 250.0);
        run(
            &ctx,
            &mut v,
            ws.state(),
            width,
            vec![Event::PointerMoved(at)],
        );
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(-90.0, 0.0),
            modifiers: eframe::egui::Modifiers::NONE,
            phase: eframe::egui::TouchPhase::Move,
            source: eframe::egui::MouseWheelSource::Wheel,
        };
        run(&ctx, &mut v, ws.state(), width, vec![wheel]);
        let mut out = run(&ctx, &mut v, ws.state(), width, vec![]).0;
        for _ in 0..30 {
            out = run(&ctx, &mut v, ws.state(), width, vec![]).0;
        }
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        // The Running badge was at 289.06: 90px of the 92px overflow went by.
        assert!(
            has(&s, [289.06 - 90.0, 297.5, 79.12, 20.0]),
            "scrolled by the wheel"
        );
    }

    /// The texts shown after the pointer rests on `at` for a while.
    fn hovered(ws: &WorkspaceState, at: eframe::egui::Pos2) -> Vec<String> {
        let ctx = ctx();
        let mut v = view(1);
        let mut shapes = Vec::new();
        for i in 0..20 {
            let events = if i == 0 {
                vec![eframe::egui::Event::PointerMoved(at)]
            } else {
                vec![]
            };
            let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE + 312.0, 3000.0));
            let input = RawInput {
                time: Some(f64::from(i) * 0.25),
                screen_rect: Some(window),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let mut col = ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 3000.0)))
                        .layout(Layout::top_down(Align::Min)),
                );
                col.set_width(PAGE);
                show(&mut col, &mut v, ws);
            });
            out.textures_delta.clear();
            shapes = out.shapes.into_iter().map(|c| c.shape).collect();
        }
        texts(&shapes).into_iter().map(|t| t.0).collect()
    }

    /// Start now says why it waits when the limit is reached, and what it does otherwise.
    #[test]
    fn start_now_explains_itself() {
        let mut ws = SimulatedWorkspace::new(1);
        let at = centre(922.05, 258.5, 81.64, 28.0);
        let shown = hovered(ws.state(), at);
        assert!(shown.iter().any(|t| t == "Start this job now"), "{shown:?}");
        ws.set_parallel(1);
        let shown = hovered(ws.state(), at);
        let reason =
            "Parallel limit reached (1). Pause or finish a running job, or raise the limit.";
        assert!(shown.iter().any(|t| t == reason), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "Start this job now"));
    }

    /// Escape shuts the drawer.
    #[test]
    fn escape_shuts_the_drawer() {
        use eframe::egui::{Event, Key, Modifiers};
        let ws = SimulatedWorkspace::new(1);
        let ctx = ctx();
        let mut v = JobsView {
            open: Some("MX-2041".into()),
            ..view(0)
        };
        run(&ctx, &mut v, ws.state(), PAGE, vec![]);
        let key = |pressed| Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(&ctx, &mut v, ws.state(), PAGE, vec![key(true)]);
        run(&ctx, &mut v, ws.state(), PAGE, vec![key(false)]);
        assert_eq!(v.open, None);
    }
}
