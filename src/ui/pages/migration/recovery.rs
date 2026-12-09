//! Recovery (`Recovery.dc.html`): a job that stopped short is recoverable, not finished.
//! Its last checkpoint is validated, read-only, before it resumes from it; the user may
//! instead restart the interrupted item or discard the partial data.

use eframe::egui::{Align, Frame, Layout, Margin, Ui, UiBuilder, vec2};

use super::{NAME_TEXT, RowPad, check_row, progress::round, wrapped};
use crate::application::services::workspace::{
    ItemState, JobStatus, JobSummary, RunStatus, WorkspaceState, is_recoverable, job_items,
    recovery_job,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{Button, Kind};
use crate::ui::components::{BINDING, surface, text};
use crate::ui::pages::{Confirmation, Intent, page_title};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2, SPACE_3, SPACE_4};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Recovery";
const SUBTITLE: &str = "Interrupted or failed jobs are recoverable, not finished. Validate the \
                        last checkpoint, then resume, restart an item or roll back.";
const EMPTY_TITLE: &str = "Nothing to recover";
const EMPTY_TEXT: &str = "No job is interrupted or failed with a checkpoint. Jobs that stop \
                          unexpectedly will appear here.";
const CAPTION: &str = "Recoverable jobs";
const NO_REASON: &str = "The job stopped before it finished.";
const SOURCE_SAFE: &str = " Source data was not modified.";
pub(super) const RESTART: &str =
    "Restarting the interrupted item from its last verified chunk (simulated).";
const CONSISTENT: &str = "Checkpoint is consistent. It is safe to resume.";
const HINT_DONE: &str = "Resuming continues from the validated checkpoint.";
const HINT_LOCKED: &str = "Resume unlocks after the checkpoint is validated.";

/// `.row.wrap` of the caption and the chips: 26px chips, 8px after the caption, 6px
/// between chips.
const CHIPS_HEIGHT: f32 = 26.0;
const CHIP_GAP: f32 = 6.0;
/// The callout's title and reason, `gap:2px`.
const CALLOUT_GAP: f32 = 2.0;
/// Checkpoint validation rows: `padding:10px 0`, the title over its text.
const CHECK_ROW: RowPad = RowPad {
    top: 10.0,
    bottom: 10.0,
    gap: 0.0,
};
/// The footer's row: a 32px button, an 18px `.t-sub` line, or nothing.
const FOOTER_BUTTON: f32 = 32.0;
const FOOTER_TEXT: f32 = 18.0;
/// State at interruption: `padding-top:8px`, rows `padding:9px 0` with a 26px tile.
const STATE_TOP: i8 = 8;
const STATE_PAD: f32 = 9.0;
const STATE_ICO: f32 = 26.0;
const STATE_ICON: f32 = 14.0;
/// Timeline dots hold a 12px icon; buttons a 14px one.
const DOT_ICON: f32 = 12.0;
const BUTTON_ICON: f32 = 14.0;
/// A checkpoint every 20% (`p += 20`).
const CHECKPOINT_STEP: u32 = 20;

/// The checks a checkpoint validation runs (`CH`): a title, and what it found.
fn checks(cp_n: u32) -> [(&'static str, String); 5] {
    [
        (
            "Manifest and checkpoint index",
            format!("cp-{cp_n} is listed and signed."),
        ),
        (
            "Hash of the last written chunk",
            "Chunk hash matches. The final partial chunk is discarded and re-sent.".to_owned(),
        ),
        (
            "Partial files on the destination",
            "Found in a staging folder. No file has replaced a destination original yet."
                .to_owned(),
        ),
        (
            "Destination reachable and agent version",
            "Agent v0.9.2 responds. Same protocol as the original job.".to_owned(),
        ),
        (
            "Free space for the remaining items",
            "Enough space remains. Backups from this job are intact.".to_owned(),
        ),
    ]
}

/// A check's look while the validation stands at `completed` checks of `status`: its
/// tile, icon and text (`checks`). A finished run has completed all five.
fn check_look(i: usize, status: RunStatus, completed: usize, found: &str) -> (Tone, Icon, &str) {
    if i < completed {
        (Tone::Ok, Icon::Checkc, found)
    } else if status == RunStatus::Running && i == completed {
        (Tone::Neutral, Icon::Loader, "Checking…")
    } else {
        (Tone::Neutral, Icon::Circle, "Not checked yet")
    }
}

/// The validation's badge (`val.label`, `val.bcls`).
fn validation_badge(status: RunStatus) -> (Tone, &'static str) {
    match status {
        RunStatus::Done => (Tone::Ok, "Valid"),
        RunStatus::Running | RunStatus::Blocked => (Tone::Info, "Validating"),
        RunStatus::Idle => (Tone::Warn, "Not validated"),
    }
}

/// A chip's label (`jobs[].label`).
fn chip_label(job: &JobSummary) -> String {
    let state = if job.status == JobStatus::Failed {
        "Failed"
    } else {
        "Interrupted"
    };
    format!("{state} {}%", round(job.pct))
}

/// The checkpoints written, every 20% up to the job's (`cps`): a title, a caption, and
/// whether it is the one recovery uses.
fn checkpoints(cp: u32) -> Vec<(String, &'static str, bool)> {
    (CHECKPOINT_STEP..=cp)
        .step_by(CHECKPOINT_STEP as usize)
        .map(|p| {
            let latest = p == cp;
            let caption = if latest {
                "Latest checkpoint. Used for recovery."
            } else {
                "Older checkpoint"
            };
            (format!("cp-{} at {p}%", p / 5), caption, latest)
        })
        .collect()
}

/// An item's state when the job stopped (`items[].state`): its tile, icon and caption.
fn item_look(state: ItemState, pct: f32) -> (Tone, Icon, String) {
    match state {
        ItemState::Done => (Tone::Ok, Icon::Checkc, "Complete".to_owned()),
        ItemState::Pending => (Tone::Neutral, Icon::Circle, "Not started".to_owned()),
        _ => (
            Tone::Warn,
            Icon::Alert,
            format!("Partial ({}%)", round(pct)),
        ),
    }
}

pub(super) fn show(ui: &mut Ui, ws: &WorkspaceState) -> Option<Intent> {
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_title(ui, TITLE, &[Run::plain(SUBTITLE)]);
    let Some(job) = recovery_job(ws) else {
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::Shieldcheck,
                Tone::Ok,
                EMPTY_TITLE,
                EMPTY_TEXT,
                |_| {},
            );
        });
        return None;
    };
    let intent = chips(ui, ws, job);
    surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
        let title = format!("{} · {}", job.id, job.title);
        surface::callout_text(ui, &[Run::bold(&title)]);
        ui.add_space(CALLOUT_GAP);
        let reason = job.reason.as_deref().unwrap_or(NO_REASON);
        surface::callout_text(ui, &[Run::plain(reason), Run::plain(SOURCE_SAFE)]);
    });
    let (status, completed) = ws.checkpoint_validation.of(&job.id);
    let (mut main, mut aside) = (None, None);
    super::split(
        ui,
        "recovery",
        SPACE_4,
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_4);
            main = validation_card(ui, job, status, completed);
            state_card(ui, ws, job);
        },
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_4);
            checkpoints_card(ui, job.checkpoint);
            aside = actions_card(ui, job, status);
        },
    );
    main.or(aside).or(intent)
}

/// Recoverable jobs: the caption, then the chips on its line, 8px after it and 6px
/// apart. When they do not fit beside it, `.chips` wraps under it, 8px below, and the
/// chips wrap 6px apart (`.row.wrap`, `.chips`).
fn chips(ui: &mut Ui, ws: &WorkspaceState, job: &JobSummary) -> Option<Intent> {
    let p = theme::palette(ui);
    let jobs: Vec<&JobSummary> = ws.jobs.iter().filter(|j| is_recoverable(j)).collect();
    let labels: Vec<String> = jobs.iter().map(|j| chip_label(j)).collect();
    let mut intent = None;
    let mut chip = |ui: &mut Ui, i: usize| {
        let other = jobs[i];
        if badge::chip_id(ui, &other.id, &labels[i], other.id == job.id).clicked() {
            intent = Some(Intent::PickRecovery(other.id.clone()));
        }
    };
    let caption = typography::T_CAP
        .galley(ui, CAPTION, p.text3, None)
        .size()
        .x;
    let mut measure = ui.new_child(
        UiBuilder::new()
            .id_salt("recovery-chips-measure")
            .layout(Layout::left_to_right(Align::Center))
            .invisible(),
    );
    measure.spacing_mut().item_spacing.x = CHIP_GAP;
    (0..jobs.len()).for_each(|i| chip(&mut measure, i));
    let natural = measure.min_rect().width();
    if caption + SPACE_2 + natural <= ui.available_width() {
        surface::row(ui, CHIPS_HEIGHT, SPACE_2, |ui| {
            text::text(ui, typography::T_CAP, p.text3, CAPTION);
            // egui adds the spacing in force when the item before is placed: 8px after
            // the caption, then 6px between chips.
            ui.spacing_mut().item_spacing.x = CHIP_GAP;
            (0..jobs.len()).for_each(|i| chip(ui, i));
        });
    } else {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = SPACE_2;
            text::text(ui, typography::T_CAP, p.text3, CAPTION);
            surface::wrap_row(ui, CHIP_GAP, jobs.len(), |i, ui| chip(ui, i));
        });
    }
    intent
}

/// Checkpoint validation: its badge, the five checks, and Validate or the verdict.
fn validation_card(
    ui: &mut Ui,
    job: &JobSummary,
    status: RunStatus,
    completed: usize,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let cp_n = job.checkpoint / 5;
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Checkpoint validation");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (tone, label) = validation_badge(status);
                badge::badge(ui, tone, None, label);
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (i, (title, found)) in checks(cp_n).iter().enumerate() {
                let (tone, icon, body) = check_look(i, status, completed, found);
                check_row(ui, CHECK_ROW, tone, icon, title, body, |_| {});
                surface::hr(ui);
            }
        });
        let height = match status {
            RunStatus::Idle => FOOTER_BUTTON,
            RunStatus::Done => FOOTER_TEXT,
            RunStatus::Running | RunStatus::Blocked => 0.0,
        };
        surface::card_footer(ui, height, |ui| match status {
            RunStatus::Idle => {
                // `cp-{{cpN}}`: the binding is its own flex item, 6px on.
                let label = format!("Validate checkpoint cp-{BINDING}{cp_n}");
                let validate = Button::new(&label)
                    .icon(Icon::Shieldcheck, BUTTON_ICON)
                    .primary();
                if validate.show(ui).clicked() {
                    intent = Some(Intent::ValidateCheckpoint(job.id.clone()));
                }
            }
            RunStatus::Done => {
                text::text(ui, typography::T_SUB, p.text2, CONSISTENT);
            }
            RunStatus::Running | RunStatus::Blocked => {}
        });
    });
    intent
}

/// State at interruption: each item, complete, partial or not started.
fn state_card(ui: &mut Ui, ws: &WorkspaceState, job: &JobSummary) {
    let p = theme::palette(ui);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "State at interruption");
        });
        Frame::new()
            .inner_margin(Margin {
                top: STATE_TOP,
                ..Margin::same(surface::CARD_PADDING)
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for item in job_items(ws, job) {
                    let (tone, icon, caption) = item_look(item.state, item.pct);
                    ui.add_space(STATE_PAD);
                    surface::row(ui, STATE_ICO, SPACE_3, |ui| {
                        surface::ico(ui, tone, icon, STATE_ICO, STATE_ICON);
                        text::text(ui, NAME_TEXT, p.text, &item.name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            text::text(ui, typography::T_CAP, p.text3, &caption);
                        });
                    });
                    ui.add_space(STATE_PAD);
                    surface::hr(ui);
                }
            });
    });
}

/// Checkpoints: one every 20% up to the job's, the latest flagged.
fn checkpoints_card(ui: &mut Ui, cp: u32) {
    let p = theme::palette(ui);
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Checkpoints");
        });
        surface::card_body(ui, false, |ui| {
            let list = checkpoints(cp);
            let last = list.len().saturating_sub(1);
            for (i, (title, caption, latest)) in list.iter().enumerate() {
                let (tone, icon) = if *latest {
                    (Tone::Warn, Icon::Flag)
                } else {
                    (Tone::Ok, Icon::Check)
                };
                surface::timeline_item(ui, tone, icon, DOT_ICON, i == last, |ui| {
                    text::text(ui, NAME_TEXT, p.text, title);
                    text::text(ui, typography::T_CAP, p.text3, caption);
                });
            }
        });
    });
}

/// Choose an action: Resume once validated, Restart the item, or Discard behind a
/// danger dialog.
fn actions_card(ui: &mut Ui, job: &JobSummary, status: RunStatus) -> Option<Intent> {
    let p = theme::palette(ui);
    let done = status == RunStatus::Done;
    let mut intent = None;
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Choose an action");
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_2);
            let resume = format!("Resume from cp-{BINDING}{}", job.checkpoint / 5);
            let resume = Button::new(&resume)
                .icon(Icon::Play, BUTTON_ICON)
                .primary()
                .full_width()
                .enabled(done);
            if resume.show(ui).clicked() {
                intent = Some(Intent::ResumeFrom(job.id.clone()));
            }
            let restart = Button::new("Restart the interrupted item")
                .icon(Icon::Refresh, BUTTON_ICON)
                .full_width();
            if restart.show(ui).clicked() {
                intent = Some(Intent::Inform(RESTART));
            }
            let discard = Button::new("Discard partial data and cancel")
                .icon(Icon::Undo, BUTTON_ICON)
                .kind(Kind::Danger)
                .full_width();
            if discard.show(ui).clicked() {
                intent = Some(Intent::Confirm(Confirmation::DiscardJob(job.id.clone())));
            }
            let hint = if done { HINT_DONE } else { HINT_LOCKED };
            wrapped(ui, typography::T_CAP, p.text3, hint);
        });
    });
    intent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_follow_the_mockup() {
        assert_eq!(
            validation_badge(RunStatus::Idle),
            (Tone::Warn, "Not validated")
        );
        assert_eq!(
            validation_badge(RunStatus::Running),
            (Tone::Info, "Validating")
        );
        assert_eq!(validation_badge(RunStatus::Done), (Tone::Ok, "Valid"));
        assert_eq!(
            item_look(ItemState::Pending, 0.0),
            (Tone::Neutral, Icon::Circle, "Not started".to_owned())
        );
        assert_eq!(
            item_look(ItemState::Failed, 49.6),
            (Tone::Warn, Icon::Alert, "Partial (50%)".to_owned())
        );
    }

    /// `p === j.cp` flags the latest; a checkpoint off the 20% grid flags none.
    #[test]
    fn checkpoints_come_every_twenty_percent() {
        let titles = |cp| {
            checkpoints(cp)
                .into_iter()
                .map(|(t, _, latest)| (t, latest))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(40),
            [
                ("cp-4 at 20%".to_owned(), false),
                ("cp-8 at 40%".to_owned(), true)
            ]
        );
        assert_eq!(
            titles(45),
            [
                ("cp-4 at 20%".to_owned(), false),
                ("cp-8 at 40%".to_owned(), false)
            ]
        );
        assert!(titles(10).is_empty());
    }
}
