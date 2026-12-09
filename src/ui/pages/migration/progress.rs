//! Migration Progress (`Progress.dc.html` in the wizard): the job the user follows
//! (`focusJob`), with its items, a log built from them, and the other active jobs.

use eframe::egui::{
    Align, CornerRadius, Frame, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};

use super::{MigrationPage, PROGRESS};
use crate::application::services::workspace::{
    ItemState, JobItem, JobStatus, JobSummary, WorkspaceState, format_size, job_items,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{Button, Kind};
use crate::ui::components::form::{self, Item};
use crate::ui::components::{DOT, Lead, button_name, focus_ring, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Confirmation, Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1_5, SPACE_4};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Migration Progress";
pub(super) const NO_ESTIMATE: &str =
    "No completion estimate is shown: the real time depends on disk and network speed.";
pub(super) const NO_OTHERS: &str = "No other active jobs.";
const READ_ONLY_LINE: &str = "· source device is read-only; no changes sent to it";
/// Icons: header buttons 14, the status badge 12, item tiles 15.
const BUTTON_ICON: f32 = 14.0;
const BADGE_ICON: f32 = 12.0;
const ITEM_ICON: f32 = 15.0;
/// The status card's `.card-b.col{gap:14px}`; its first row `.row.wrap{gap:12px}`.
const STATUS_GAP: f32 = 14.0;
const STATUS_ROW_GAP: f32 = 12.0;
/// `.g4` with `repeat(auto-fit,minmax(150px,1fr))` and its 16 gap; the speed column
/// `gap:4px`.
const STAT_MIN: f32 = 150.0;
const STAT_GAP: f32 = SPACE_4;
const SPEED_GAP: f32 = 4.0;
/// `<b style="font-size:13px">` (the stage, an item's name): Inter 600, as the mockups
/// load it.
const NAME_TEXT: TextSpec = TextSpec::new(13.0, 20.0, typography::BOLD);
/// `.t-num` at 24px 600 on the page's 20px line.
const PCT_TEXT: TextSpec = TextSpec {
    face: Face::Tabular,
    ..TextSpec::new(24.0, 20.0, 600.0)
};
/// `<b class="t-num">`: 14/20 600, tabular.
const STAT_TEXT: TextSpec = TextSpec {
    face: Face::Tabular,
    ..TextSpec::new(14.0, 20.0, typography::BOLD)
};
/// `.t-cap.t-num`.
const CAP_NUM: TextSpec = TextSpec {
    face: Face::Tabular,
    ..typography::T_CAP
};
/// Items: `.card-b{padding-top:8px}`; rows `padding:10px 0;border-bottom:1px`, their
/// 28px tile 12 from a column of the 20px name line, 4, and the bar.
const ITEMS_TOP: i8 = 8;
const ROW_PAD: f32 = 10.0;
const ROW_GAP: f32 = 12.0;
const TILE: f32 = 28.0;
const ROW_LINE: f32 = 20.0;
const ROW_BAR_GAP: f32 = 4.0;
const NAME_GAP: f32 = 8.0;
/// Other jobs: `.card-b.col{gap:6px}` of `.btn`s: 32 high, 12 padding, 6 apart inside;
/// the ID in `.t-mono` and the label in `.t-cap`, both at the button's weight.
const OTHERS_GAP: f32 = SPACE_1_5;
const OTHER_HEIGHT: f32 = 32.0;
const OTHER_PAD: f32 = 12.0;
const OTHER_INNER_GAP: f32 = 6.0;
const OTHER_ID: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(12.0, 12.0, 500.0)
};
const OTHER_LABEL: TextSpec = TextSpec::new(12.0, 16.0, 500.0);

/// What a status looks like (`SM`): its badge tone and icon. The label is the status's.
fn status_look(status: JobStatus) -> (Tone, Icon) {
    match status {
        JobStatus::Running => (Tone::Info, Icon::Loader),
        JobStatus::Paused => (Tone::Warn, Icon::Pause),
        JobStatus::Queued => (Tone::Neutral, Icon::Clock),
        JobStatus::Completed => (Tone::Ok, Icon::Checkc),
        JobStatus::CompletedWithWarnings | JobStatus::Interrupted => (Tone::Warn, Icon::Alert),
        JobStatus::Failed => (Tone::Err, Icon::Xc),
        JobStatus::Cancelled => (Tone::Neutral, Icon::Ban),
    }
}

/// The job bar's color (`job.bar`).
fn job_bar(status: JobStatus) -> Tone {
    match status {
        JobStatus::Paused | JobStatus::Interrupted | JobStatus::CompletedWithWarnings => Tone::Warn,
        JobStatus::Failed => Tone::Err,
        JobStatus::Completed => Tone::Ok,
        _ => Tone::Neutral,
    }
}

/// What an item's state looks like (`IM`): icon, tile tone, label, bar tone.
fn item_look(state: ItemState) -> (Icon, Tone, &'static str, Tone) {
    match state {
        ItemState::Done => (Icon::Checkc, Tone::Ok, "Done", Tone::Ok),
        ItemState::Running => (Icon::Loader, Tone::Info, "Running", Tone::Neutral),
        ItemState::Paused => (Icon::Pause, Tone::Warn, "Paused", Tone::Warn),
        ItemState::Interrupted => (Icon::Alert, Tone::Warn, "Interrupted", Tone::Warn),
        ItemState::Failed => (Icon::Xc, Tone::Err, "Failed", Tone::Err),
        ItemState::Stopped => (Icon::Ban, Tone::Neutral, "Stopped", Tone::Neutral),
        ItemState::Pending => (Icon::Circle, Tone::Neutral, "Waiting", Tone::Neutral),
    }
}

fn finished(status: JobStatus) -> bool {
    matches!(
        status,
        JobStatus::Completed | JobStatus::CompletedWithWarnings | JobStatus::Failed
    )
}

/// The item in progress (`cur`).
fn current(items: &[JobItem]) -> Option<&JobItem> {
    items.iter().find(|i| {
        matches!(
            i.state,
            ItemState::Running | ItemState::Paused | ItemState::Interrupted
        )
    })
}

/// `Math.round`, for the percentages shown.
pub(super) fn round(pct: f32) -> u32 {
    (pct + 0.5).floor() as u32
}

/// What the job is doing (`stage`).
pub(super) fn stage(job: &JobSummary, items: &[JobItem]) -> String {
    if job.status == JobStatus::Queued {
        return "Waiting in the queue".to_owned();
    }
    if let Some(cur) = current(items) {
        let doing = match job.status {
            JobStatus::Running => "Restoring ",
            JobStatus::Paused => "Paused during ",
            _ => "Stopped during ",
        };
        return format!("{doing}{}", cur.name);
    }
    if finished(job.status) {
        "All items processed".to_owned()
    } else if job.status == JobStatus::Cancelled {
        "Cancelled by you".to_owned()
    } else {
        "Preparing".to_owned()
    }
}

/// The activity log (`log`): what the items did, the last checkpoint, and that the
/// source stays read-only.
pub(super) fn log_lines(job: &JobSummary, items: &[JobItem]) -> Vec<String> {
    let mut lines: Vec<String> = items
        .iter()
        .filter(|i| i.state == ItemState::Done)
        .map(|i| format!("✓ {} restored and hashed.", i.name))
        .collect();
    if let Some(cur) = current(items) {
        lines.push(format!(
            "→ {}: {} ({}%)",
            cur.name,
            cur.method.label().to_lowercase(),
            round(cur.pct)
        ));
    }
    if job.checkpoint > 0 {
        lines.push(format!(
            "· checkpoint cp-{} written at {}%",
            job.checkpoint / 5,
            job.checkpoint
        ));
    }
    lines.push(READ_ONLY_LINE.to_owned());
    lines
}

/// Where a note's button goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoteGo {
    Recovery,
    Verification,
}

/// The callout over the job (`note`): tone, icon, text, and a button.
pub(super) struct Note {
    pub tone: Tone,
    pub icon: Icon,
    pub text: String,
    pub button: Option<(&'static str, NoteGo)>,
}

pub(super) fn note(job: &JobSummary) -> Option<Note> {
    let verify = Some(("Continue to Verification", NoteGo::Verification));
    let (tone, icon, text, button) = match job.status {
        JobStatus::Interrupted => (
            Tone::Warn,
            Icon::Alert,
            format!(
                "{} This is not a completed migration. Validate the checkpoint before \
                 resuming.",
                job.reason.as_deref().unwrap_or("The job was interrupted.")
            ),
            Some(("Open Recovery", NoteGo::Recovery)),
        ),
        JobStatus::Paused => (
            Tone::Warn,
            Icon::Pause,
            format!(
                "Paused. Checkpoint cp-{} is saved. Resume to continue from here.",
                job.checkpoint / 5
            ),
            None,
        ),
        JobStatus::Completed => (
            Tone::Ok,
            Icon::Checkc,
            "All items finished. Verify the destination to confirm the result.".to_owned(),
            verify,
        ),
        JobStatus::CompletedWithWarnings => (
            Tone::Warn,
            Icon::Alert,
            "Finished with warnings on some items. Verification shows which ones need your \
             attention."
                .to_owned(),
            verify,
        ),
        JobStatus::Failed => (
            Tone::Err,
            Icon::Xc,
            job.reason
                .clone()
                .unwrap_or_else(|| "Every item failed. Review the report and retry.".to_owned()),
            verify,
        ),
        JobStatus::Cancelled => (
            Tone::Info,
            Icon::Ban,
            "The job was cancelled. Data already written to the destination is kept; the \
             source was never changed."
                .to_owned(),
            None,
        ),
        JobStatus::Running | JobStatus::Queued => return None,
    };
    Some(Note {
        tone,
        icon,
        text,
        button,
    })
}

/// `m:ss` (`fmtT`).
pub(super) fn elapsed(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The simulated throughput while the job runs (`rate`).
pub(super) fn rate(job: &JobSummary, tick: u64) -> String {
    if job.status == JobStatus::Running {
        format!("{} MB/s", 55 + (tick * 7) % 48)
    } else {
        "—".to_owned()
    }
}

/// The other jobs worth following (`others`): running, paused or interrupted.
pub(super) fn others<'a>(ws: &'a WorkspaceState, focus: &str) -> Vec<&'a JobSummary> {
    ws.jobs
        .iter()
        .filter(|j| {
            j.id != focus
                && matches!(
                    j.status,
                    JobStatus::Running | JobStatus::Paused | JobStatus::Interrupted
                )
        })
        .collect()
}

/// The job Migration Progress follows (`job`: `focusJob`, or the first job).
pub(super) fn focused(ws: &WorkspaceState) -> Option<&JobSummary> {
    ws.jobs
        .iter()
        .find(|j| j.id == ws.focus_job)
        .or_else(|| ws.jobs.first())
}

/// Why Continue is disabled on Migration Progress (`stepGate`'s `progress`).
pub(super) fn blocker(page: &MigrationPage, ws: &WorkspaceState) -> Option<&'static str> {
    if !page.started {
        return Some("No migration is running. Start one from Final Confirmation.");
    }
    match focused(ws)?.status {
        JobStatus::Running => Some("The job is running. Continue when it finishes."),
        JobStatus::Paused => Some("The job is paused. Continue when it finishes."),
        JobStatus::Interrupted => {
            Some("The job was interrupted. Open Recovery to resume it safely.")
        }
        JobStatus::Cancelled => Some("The job was cancelled."),
        _ => None,
    }
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let job = focused(ws)?;
    let items = job_items(ws, job);
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::mono(&job.id),
        Run::plain(" · "),
        Run::plain(&job.title),
        Run::plain(" · "),
        Run::plain(&job.transfer),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        badge::sim_badge(ui, None, "Simulated");
        let id = || job.id.clone();
        if job.status == JobStatus::Running {
            let pause = Button::new("Pause").icon(Icon::Pause, BUTTON_ICON);
            if pause.show(ui).clicked() {
                intent = Some(Intent::SetPaused {
                    job: id(),
                    paused: true,
                });
            }
        }
        if job.status == JobStatus::Paused {
            let resume = Button::new("Resume")
                .icon(Icon::Play, BUTTON_ICON)
                .primary();
            if resume.show(ui).clicked() {
                intent = Some(Intent::SetPaused {
                    job: id(),
                    paused: false,
                });
            }
        }
        if job.status == JobStatus::Running {
            let interrupt = Button::new("Simulate interruption").icon(Icon::Zap, BUTTON_ICON);
            if interrupt.show(ui).clicked() {
                intent = Some(Intent::InterruptJob(id()));
            }
        }
        if job.status.is_active() {
            let cancel = Button::new("Cancel job")
                .icon(Icon::Stop, BUTTON_ICON)
                .kind(Kind::Danger);
            if cancel.show(ui).clicked() {
                intent = Some(Intent::Confirm(Confirmation::CancelJob));
            }
        }
    });
    if let Some(n) = note(job) {
        surface::callout(ui, n.tone, n.icon, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1_5);
            surface::callout_text(ui, &[Run::plain(&n.text)]);
            if let Some((label, to)) = n.button
                && Button::new(label).small().primary().show(ui).clicked()
            {
                intent = Some(match to {
                    NoteGo::Recovery => Intent::Go(Route::new(Page::Migration, "recovery")),
                    NoteGo::Verification => page.go(PROGRESS + 1),
                });
            }
        });
    }
    if let Some(i) = status_card(ui, job, ws) {
        intent = Some(i);
    }
    let mut picked = None;
    super::split(
        ui,
        "progress",
        SPACE_4,
        |ui| items_card(ui, &items),
        |ui| picked = aside(ui, job, &items, ws),
    );
    picked.or(intent)
}

/// The job card: status, stage and percentage, the thick bar, the four figures, and why
/// no estimate is shown.
fn status_card(ui: &mut Ui, job: &JobSummary, ws: &WorkspaceState) -> Option<Intent> {
    let p = theme::palette(ui);
    let items = job_items(ws, job);
    let (tone, icon) = status_look(job.status);
    let pct = round(job.pct);
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, STATUS_GAP);
            surface::row(ui, ROW_LINE, STATUS_ROW_GAP, |ui| {
                badge::badge(
                    ui,
                    tone,
                    Some(Lead::Icon(icon, BADGE_ICON)),
                    job.status.label(),
                );
                text::text(ui, NAME_TEXT, p.text, &stage(job, &items));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text::text(ui, PCT_TEXT, p.text, &format!("{pct}%"));
                });
            });
            surface::bar(ui, job.pct, job_bar(job.status), true);
            let figures = [
                ("Elapsed", elapsed(job.elapsed)),
                ("Throughput (simulated)", rate(job, ws.tick)),
                (
                    "Last checkpoint",
                    format!("{}% · cp-{}", job.checkpoint, job.checkpoint / 5),
                ),
            ];
            surface::auto_fit(ui, "progress-figures", 4, STAT_MIN, STAT_GAP, |i, ui, _| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if let Some((label, value)) = figures.get(i) {
                    text::text(ui, typography::T_CAP, p.text3, label);
                    text::text(ui, STAT_TEXT, p.text, value);
                } else {
                    text::text(ui, typography::T_CAP, p.text3, "Simulation speed");
                    ui.add_space(SPEED_GAP);
                    let mut speed = usize::from(ws.speed == 4);
                    let items = [Item::new("1×"), Item::new("4×")];
                    if form::seg_stretched(ui, &mut speed, &items).changed() {
                        intent = Some(Intent::SetSpeed(if speed == 1 { 4 } else { 1 }));
                    }
                }
            });
            text::text(ui, typography::T_CAP, p.text3, NO_ESTIMATE);
        });
    });
    intent
}

/// The Items card: one row per item restored, with its share of the job.
fn items_card(ui: &mut Ui, items: &[JobItem]) {
    let p = theme::palette(ui);
    let done = items.iter().filter(|i| i.state == ItemState::Done).count();
    surface::card(ui, |ui| {
        surface::card_header(ui, ROW_LINE, |ui| {
            surface::card_title(ui, "Items");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let caption = format!("{done} of {} done", items.len());
                text::text(ui, typography::T_CAP, p.text3, &caption);
            });
        });
        Frame::new()
            .inner_margin(Margin {
                top: ITEMS_TOP,
                ..Margin::same(surface::CARD_PADDING)
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for item in items {
                    item_row(ui, item);
                }
            });
    });
}

fn item_row(ui: &mut Ui, item: &JobItem) {
    let p = theme::palette(ui);
    let (icon, tone, label, bar) = item_look(item.state);
    let pct = round(item.pct);
    ui.add_space(ROW_PAD);
    surface::row(ui, ROW_LINE + ROW_BAR_GAP + 6.0, ROW_GAP, |ui| {
        surface::ico(ui, tone, icon, TILE, ITEM_ICON);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, ROW_BAR_GAP);
            surface::row(ui, ROW_LINE, NAME_GAP, |ui| {
                text::text(ui, NAME_TEXT, p.text, &item.name);
                let method = format!("{} · {}", item.method.label(), format_size(item.size_mb));
                text::text(ui, typography::T_CAP, p.text3, &method);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text::text(ui, CAP_NUM, p.text3, &format!("{pct}% · {label}"));
                });
            });
            surface::bar(ui, item.pct, bar, false);
        });
    });
    ui.add_space(ROW_PAD);
    surface::hr(ui);
}

/// The aside: the activity log, then the other active jobs.
fn aside(ui: &mut Ui, job: &JobSummary, items: &[JobItem], ws: &WorkspaceState) -> Option<Intent> {
    let p = theme::palette(ui);
    let lines = log_lines(job, items);
    surface::card(ui, |ui| {
        surface::card_header(ui, ROW_LINE, |ui| {
            surface::card_title(ui, "Activity log");
        });
        surface::card_body(ui, false, |ui| {
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            surface::log(ui, &lines);
        });
    });
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, ROW_LINE, |ui| {
            surface::card_title(ui, "Other jobs");
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, OTHERS_GAP);
            let others = others(ws, &job.id);
            for o in &others {
                if other_job(ui, o).clicked() {
                    intent = Some(Intent::FocusJob(o.id.clone()));
                }
            }
            if others.is_empty() {
                text::text(ui, typography::T_CAP, p.text3, NO_OTHERS);
            }
        });
    });
    intent
}

/// A `.btn` across the card (`justify-content:flex-start`): the status dot, the ID,
/// and at the end the status with the percentage.
fn other_job(ui: &mut Ui, job: &JobSummary) -> eframe::egui::Response {
    let p = theme::palette(ui);
    let label = format!("{} · {}%", job.status.label(), round(job.pct));
    let dot = if job.status == JobStatus::Running {
        Tone::Info
    } else {
        Tone::Warn
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), OTHER_HEIGHT), Sense::click());
    button_name(&response, &format!("{} {label}", job.id));
    let c = Kind::Default.colors(p, response.hovered());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(7),
        c.fill,
        Stroke::new(1.0, c.border),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + 1.0 + OTHER_PAD;
    let y = rect.center().y;
    painter.circle_filled(pos2(x + DOT / 2.0, y), DOT / 2.0, dot.solid(p));
    x += DOT + OTHER_INNER_GAP;
    let id = OTHER_ID.galley(ui, &job.id, c.content, None);
    painter.galley(pos2(x, y - id.size().y / 2.0), id, c.content);
    let cap = OTHER_LABEL.galley(ui, &label, p.text3, None);
    let at = pos2(
        rect.right() - 1.0 - OTHER_PAD - cap.size().x,
        y - cap.size().y / 2.0,
    );
    painter.galley(at, cap, p.text3);
    if response.has_focus() {
        focus_ring(painter, Rect::from_min_max(rect.min, rect.max), 7);
    }
    response
}
