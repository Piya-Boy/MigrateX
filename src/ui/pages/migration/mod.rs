//! The migration wizard (`Main.dc.html` `wiz`): the stepper above each step, the
//! `.foot` bar under the content, and the steps. New Migration through Final
//! Confirmation are ported; Migration Progress, Verification and Results are
//! PLACEHOLDER cards whose Continue stays disabled, so no step is reached before the
//! ones it depends on exist (roadmap item 1).

pub(crate) mod backup;
mod confirm;
mod conflicts;
mod deps;
/// Read-only Diagnostics: the mockup shows the same component in the wizard (its
/// source) and in the Devices group (the selected device).
pub(in crate::ui) mod diagnostics;
mod items;
mod methods;
mod package;
mod preview;
mod progress;
mod recovery;
mod results;
mod scanner;
mod start;
mod transfer;
/// For the color dump, which picks the mockup's method.
#[cfg(test)]
pub use transfer::Method as TransferMethod;
mod validate;
mod verify;

pub(crate) use confirm::{approved, start_question};

use eframe::egui::{Align, Color32, Id, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use std::borrow::Cow;

use crate::application::services::workspace::{
    DeviceKind, DeviceRole, DeviceSummary, RunStatus, WorkspaceState, pending_dependencies,
    unset_methods,
};
use crate::application::use_cases::choose_devices::{DeviceChoice, SetupBlocker};
use crate::ui::components::badge::Tone;
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::form::{self, Step, StepGroup, StepState};
use crate::ui::components::{surface, text};
use crate::ui::navigation::{Page, Route, STEPS};
use crate::ui::pages::Intent;
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1_5, SPACE_3, SPACE_4, SPACE_6};
use crate::ui::theme::typography::{self, TextSpec};

/// `.foot{padding:12px 24px;gap:12px;border-top:1px}` around 32px buttons.
/// What stands where a result would be for something nothing looked at.
const NOT_CHECKED: &str = "Not checked";
const FOOT_PAD_Y: f32 = SPACE_3;
const FOOT_PAD_X: f32 = SPACE_6;
const FOOT_GAP: f32 = SPACE_3;
const FOOT_BORDER: f32 = 1.0;
/// The footer's icons, `size="14"`.
const FOOT_ICON: f32 = 14.0;
/// `.row.faint{font-size:12px}` on the inherited 20px line.
const REASON_TEXT: TextSpec = TextSpec::new(12.0, 20.0, 400.0);

const DRAFT_NOT_SAVED: &str =
    "Drafts are not saved to disk yet. Selections are kept while MigrateX is open.";
const SAVE_DRAFT_TOAST: &str =
    "Draft saved locally (simulated). Selections are kept if you leave this wizard.";
/// PLACEHOLDER: the reason Continue stays disabled on steps not ported yet.
const NOT_BUILT: &str = "This step is not built yet.";

/// The wizard's state (`w`, `maxStep`): the picks so far and the furthest step reached.
#[derive(Debug, Default)]
pub struct MigrationPage {
    pub choice: DeviceChoice,
    /// The index of the furthest step reached; later steps are locked.
    pub max_step: usize,
    /// Item Selection's filters, sort, and open drawer.
    pub items: items::ItemsView,
    /// Package Configuration's settings (`w.pkg`), passphrase included.
    pub package: package::PackageForm,
    pub backup: backup::BackupForm,
    pub transfer: transfer::TransferForm,
    /// Migration Preview's filter, risk chip and open rows.
    pub preview: preview::PreviewView,
    pub verify: verify::VerifyView,
    /// Final Confirmation's statements and typed name (`w.ack`, `w.typed`).
    pub confirm: confirm::ConfirmForm,
    /// The migration started: the steps up to Final Confirmation are locked
    /// (`started`).
    pub started: bool,
    /// Whether `choice` has its first picks (`freshW`): the first source and the first
    /// destination in the workspace.
    seeded: bool,
}

impl MigrationPage {
    /// Starts over (`newMigration`): no approval, back to the first step's picks.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Starts over with this device as the source (Device Details' Use as source,
    /// `useSrc`): the wizard resets, the first picks are made, then the source is the
    /// device the user named.
    pub fn use_as_source(&mut self, ws: &WorkspaceState, id: &str) {
        self.reset();
        self.seed(ws);
        self.choice.source = Some(id.to_owned());
    }

    /// Starts over with this device as the destination (Use as destination, `useDst`).
    pub fn use_as_destination(&mut self, ws: &WorkspaceState, id: &str) {
        self.reset();
        self.seed(ws);
        self.choice.destination = Some(id.to_owned());
    }

    /// Points the wizard at this device without starting over (Device Details' Open
    /// Application Scanner, `rescan`): the first picks, then this source.
    pub fn scan_from(&mut self, ws: &WorkspaceState, id: &str) {
        self.seed(ws);
        self.choice.source = Some(id.to_owned());
    }

    /// Catches up with the route shown: reaching a step by any route counts (`nav`
    /// raises `maxStep`), and the first picks are made once.
    fn sync(&mut self, route: Route, ws: &WorkspaceState) {
        if let Some(index) = step_index(route.sub) {
            self.max_step = self.max_step.max(index);
        }
        // The sample's name is that of its made-up machine.
        if !ws.simulated && self.package.name == package::DEFAULT_NAME {
            self.package.name = package::LOCAL_DEFAULT_NAME.to_owned();
        }
        // The step's view state starts over each time it is shown (its component
        // unmounts when the wizard leaves it).
        if route.sub != "items" {
            self.items = items::ItemsView::default();
        }
        if route.sub != "preview" {
            self.preview = preview::PreviewView::default();
        }
        if route.sub != "verify" {
            self.verify = verify::VerifyView::default();
        }
        if route.sub != "package" {
            self.package.show = false;
        }
        self.seed(ws);
    }

    fn seed(&mut self, ws: &WorkspaceState) {
        if self.seeded {
            return;
        }
        let first = |role| {
            ws.devices
                .iter()
                .find(|d| d.role == role)
                .map(|d| d.id.clone())
        };
        self.choice.source = first(DeviceRole::Source);
        self.choice.destination = first(DeviceRole::Destination);
        self.seeded = true;
    }

    /// The migration started (`startJob`): the earlier steps lock, and the wizard moves
    /// on to Migration Progress.
    pub fn start(&mut self) -> Intent {
        self.started = true;
        self.go(PROGRESS)
    }

    /// Step `index` is locked: not reached yet, or before Migration Progress once the
    /// migration started (`locked`, `lockedAfter`).
    fn locked(&self, index: usize) -> bool {
        index > self.max_step || (self.started && index < PROGRESS)
    }

    /// Goes to step `index`, which counts as reached (`A.step`, `A.next`).
    fn go(&mut self, index: usize) -> Intent {
        self.max_step = self.max_step.max(index);
        Intent::Go(Route::new(Page::Migration, STEPS[index].key))
    }
}

/// `<b style="font-size:13px">` on the 20px line: device names and row titles.
const NAME_LINE: f32 = 20.0;
const NAME_TEXT: TextSpec = TextSpec::new(13.0, NAME_LINE, typography::BOLD);
/// Check rows' tiles: 28px with a 15px icon, 12 before the text.
const CHECK_ICO: f32 = 28.0;
const CHECK_ICON: f32 = 15.0;

/// A check row's padding above and below, and the gap between its title and text.
#[derive(Clone, Copy)]
struct RowPad {
    top: f32,
    bottom: f32,
    gap: f32,
}

/// A check row (route checks, diagnostics): the 28px tile, the title over its text, and
/// `end` at the row's end, all top-aligned, inside `pad`.
fn check_row(
    ui: &mut Ui,
    pad: RowPad,
    tone: Tone,
    icon: Icon,
    title: &str,
    body: &str,
    end: impl FnOnce(&mut Ui),
) {
    let p = theme::palette(ui);
    ui.add_space(pad.top);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_3, 0.0);
        surface::ico(ui, tone, icon, CHECK_ICO, CHECK_ICON);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            end(ui);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, pad.gap);
                text::text(ui, NAME_TEXT, p.text, title);
                wrapped(ui, typography::T_SUB, p.text2, body);
            });
        });
    });
    ui.add_space(pad.bottom);
}

/// Text that wraps at the width it is given.
fn wrapped(ui: &mut Ui, spec: TextSpec, color: Color32, s: &str) {
    let g = spec.galley(ui, s, color, Some(ui.available_width()));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, color);
}

/// The index of a step key.
/// Migration Progress's index: the first step open once the migration started.
const PROGRESS: usize = 13;

pub fn step_index(key: &str) -> Option<usize> {
    STEPS.iter().position(|s| s.key == key)
}

/// The stepper shows on every step but Recovery.
/// `.split{grid-template-columns:minmax(0,1fr) 320px;gap:16px;align-items:start}`, one
/// column when the window is at most 1100 wide (`@media (max-width:1100px)`).
const ASIDE_WIDTH: f32 = 320.0;
const SPLIT_GAP: f32 = SPACE_4;
const SPLIT_MAX_WINDOW: f32 = 1100.0;

/// A `.split` grid: `main` beside the 320px `aside`, or above it in one column. Each
/// column stacks its cards `gap` apart; in one column the grid's 16 separates the two.
fn split(
    ui: &mut Ui,
    salt: &str,
    gap: f32,
    main: impl FnOnce(&mut Ui),
    aside: impl FnOnce(&mut Ui),
) {
    if ui.ctx().viewport_rect().width() > SPLIT_MAX_WINDOW {
        let width = ui.available_width();
        let main_width = width - ASIDE_WIDTH - SPLIT_GAP;
        let top = ui.cursor().min;
        let left = column(
            ui,
            (salt, "main"),
            Rect::from_min_size(top, vec2(main_width, 0.0)),
            gap,
            main,
        );
        let aside_rect = Rect::from_min_size(
            pos2(top.x + main_width + SPLIT_GAP, top.y),
            vec2(ASIDE_WIDTH, 0.0),
        );
        let right = column(ui, (salt, "aside"), aside_rect, gap, aside);
        let bottom = left.max(right);
        ui.allocate_rect(
            Rect::from_min_max(top, pos2(top.x + width, bottom)),
            Sense::hover(),
        );
    } else {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = SPLIT_GAP;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = gap;
                main(ui);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = gap;
                aside(ui);
            });
        });
    }
}

/// A column of the `.split` grid at `rect`'s width; returns its bottom.
fn column(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    rect: Rect,
    gap: f32,
    add: impl FnOnce(&mut Ui),
) -> f32 {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(salt)
            .max_rect(Rect::from_min_size(
                rect.min,
                vec2(rect.width(), f32::INFINITY),
            ))
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_width(rect.width());
    child.spacing_mut().item_spacing.y = gap;
    add(&mut child);
    child.min_rect().bottom()
}

fn has_stepper(route: Route) -> bool {
    route.sub != "recovery"
}

/// The footer shows on every step but Final Confirmation, Results, and Recovery, which
/// carry their own actions.
pub fn has_footer(route: Route) -> bool {
    route.page == Page::Migration && !matches!(route.sub, "confirm" | "results" | "recovery")
}

/// Draws the step for `route` under the stepper.
pub fn show(
    ui: &mut Ui,
    route: Route,
    page: &mut MigrationPage,
    ws: &WorkspaceState,
) -> Option<Intent> {
    page.sync(route, ws);
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let mut intent = None;
    if has_stepper(route) {
        intent = stepper(ui, route, page);
    }
    let step = match route.sub {
        "start" => start::show(ui, page, ws),
        "diagnostics" => diagnostics::show(ui, page.choice.source.as_deref(), ws, false),
        "scan" => scanner::show(ui, page, ws),
        "items" => items::show(ui, page, ws),
        "methods" => methods::show(ui, ws),
        "deps" => deps::show(ui, page, ws),
        "package" => package::show(ui, page, ws),
        "backup" => backup::show(ui, page, ws),
        "transfer" => {
            transfer::show(ui, page, ws);
            None
        }
        "validate" => validate::show(ui, page, ws),
        "preview" => preview::show(ui, page, ws),
        "conflicts" => conflicts::show(ui, page, ws),
        "confirm" => confirm::show(ui, page, ws),
        "progress" => progress::show(ui, page, ws),
        "recovery" => recovery::show(ui, ws),
        "verify" => verify::show(ui, page, ws),
        "results" => results::show(ui, ws),
        _ => {
            placeholder(ui, route);
            None
        }
    };
    step.or(intent)
}

/// `.stepper`: the steps by group; done steps show a check, steps past the furthest
/// reached are locked.
fn stepper(ui: &mut Ui, route: Route, page: &mut MigrationPage) -> Option<Intent> {
    let current = step_index(route.sub);
    let numbers: Vec<String> = (1..=STEPS.len()).map(|n| n.to_string()).collect();
    let steps: Vec<Step<'_>> = STEPS
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let state = match current {
                Some(c) if c == i => StepState::Current,
                Some(c) if i < c => StepState::Done,
                _ => StepState::Todo,
            };
            let locked = state != StepState::Current && page.locked(i);
            Step {
                n: if state == StepState::Done {
                    "✓"
                } else {
                    &numbers[i]
                },
                label: s.label,
                state,
                locked,
                title: if locked && i <= page.max_step {
                    "Locked: the migration already started"
                } else if locked {
                    "Complete earlier steps first"
                } else {
                    s.title
                },
            }
        })
        .collect();
    let mut groups: Vec<(&str, usize, usize)> = Vec::new();
    for (i, s) in STEPS.iter().enumerate() {
        match groups.last_mut() {
            Some((g, _, end)) if *g == s.group => *end = i + 1,
            _ => groups.push((s.group, i, i + 1)),
        }
    }
    let groups: Vec<StepGroup<'_>> = groups
        .iter()
        .map(|&(label, from, to)| StepGroup {
            label,
            steps: &steps[from..to],
        })
        .collect();
    let (g, s) = form::stepper(ui, &groups)?;
    let index = STEPS.iter().position(|x| x.group == groups[g].label)? + s;
    Some(page.go(index))
}

/// PLACEHOLDER for the steps not ported yet (roadmap item 1): a marked empty state.
fn placeholder(ui: &mut Ui, route: Route) {
    surface::card(ui, |ui| {
        surface::empty(
            ui,
            Page::Migration.icon(),
            Tone::Neutral,
            route.title(),
            "Placeholder: this step is not built yet.",
            |_| {},
        );
    });
}

/// Why Continue is disabled on `key`, if it is (`gate`).
fn blocked(key: &str, page: &MigrationPage, ws: &WorkspaceState) -> Option<Cow<'static, str>> {
    if key == "methods" {
        // `stepGate`, word for word: "1 selected item still need…" as in the mockup.
        let unset = unset_methods(&ws.items);
        let plural = if unset == 1 { "" } else { "s" };
        return (unset > 0).then(|| {
            Cow::Owned(format!(
                "{unset} selected item{plural} still need a migration method."
            ))
        });
    }
    if key == "deps" {
        // `stepGate`: "1 dependency needs" / "2 dependencies need".
        let pending = pending_dependencies(ws);
        return (pending > 0).then(|| {
            let (noun, verb) = if pending == 1 {
                ("dependency", "needs")
            } else {
                ("dependencies", "need")
            };
            Cow::Owned(format!("{pending} {noun} {verb} your decision."))
        });
    }
    if key == "conflicts" {
        return conflicts::blocker(page, ws).map(Cow::Owned);
    }
    fixed_blocker(key, page, ws).map(Cow::Borrowed)
}

/// The steps whose reason is fixed text.
fn fixed_blocker(key: &str, page: &MigrationPage, ws: &WorkspaceState) -> Option<&'static str> {
    match key {
        "start" => page.choice.blocker(&ws.devices).map(|b| match b {
            SetupBlocker::NotChosen => "Choose a source and a destination.",
            SetupBlocker::SameDevice => "Source and destination must be different devices.",
            SetupBlocker::SourceOffline => {
                "The source device is offline. Reconnect it to continue."
            }
            SetupBlocker::DestinationOffline => {
                "The destination device is offline. Reconnect it to continue."
            }
            SetupBlocker::AgentNotApproved => {
                "Approve starting the agent on the destination to continue."
            }
        }),
        "diagnostics" => match ws.diagnostics.of(page.choice.source.as_deref()).status {
            RunStatus::Idle => Some("Run the read-only diagnostics to continue."),
            RunStatus::Blocked => {
                Some("Permission required: grant elevation to finish diagnostics.")
            }
            RunStatus::Running => Some("Diagnostics are running…"),
            RunStatus::Done => None,
        },
        "scan" => match ws.scan.of(page.choice.source.as_deref()).status {
            RunStatus::Idle => Some("Run the source scan to continue."),
            RunStatus::Running | RunStatus::Blocked => {
                Some("Scan in progress. The source is only read, never changed.")
            }
            RunStatus::Done if ws.scan.of(page.choice.source.as_deref()).stale => {
                Some("The source changed after the snapshot. Re-validate the snapshot.")
            }
            RunStatus::Done => None,
        },
        "items" => {
            (!ws.items.iter().any(|i| i.selected)).then_some("Select at least one item to migrate.")
        }
        "package" => page.package.blocker(),
        // `stepGate` has no Backup case: its settings all have defaults.
        "backup" => None,
        "transfer" => page.transfer.blocker(),
        "validate" => validate::blocker(page, ws),
        "preview" => None,
        "progress" => progress::blocker(page, ws),
        "verify" => verify::blocker(ws),
        _ => Some(NOT_BUILT),
    }
}

/// The wizard's destination device (`s.dstDev`).
fn destination_device<'a>(
    page: &MigrationPage,
    ws: &'a WorkspaceState,
) -> Option<&'a DeviceSummary> {
    let id = page.choice.destination.as_deref()?;
    ws.devices.iter().find(|d| d.id == id)
}

/// The first storage device of `kind`: the external drive or the network share the
/// mockups look up as `d6` and `d5`.
fn storage_device(ws: &WorkspaceState, kind: DeviceKind) -> Option<&DeviceSummary> {
    ws.devices
        .iter()
        .find(|d| d.role == DeviceRole::Storage && d.kind == kind)
}

/// `footer.foot` along the bottom of `area`: Back, the reason Continue is disabled (or
/// what comes next), Save draft, and Continue. Returns its height and what was asked.
pub fn footer(
    ui: &mut Ui,
    area: Rect,
    route: Route,
    page: &mut MigrationPage,
    ws: &WorkspaceState,
) -> (f32, Option<Intent>) {
    page.sync(route, ws);
    let p = theme::palette(ui);
    let Some(index) = step_index(route.sub) else {
        return (0.0, None);
    };
    let reason = blocked(route.sub, page, ws);
    // Results, the last step, has no footer: a footer always has a next step.
    let Some(next) = STEPS.get(index + 1) else {
        return (0.0, None);
    };
    let text = reason
        .as_deref()
        .map_or_else(|| format!("Ready. Next: {}", next.title), str::to_owned);
    let next_label = format!("Continue to {}", next.label);
    // The buttons keep their width; the reason takes the rest and wraps in it.
    let inner = area.width() - 2.0 * FOOT_PAD_X;
    let widths = button_widths(ui, &next_label);
    let room = (inner - widths - 3.0 * FOOT_GAP).max(0.0);
    let icon = if reason.is_some() {
        FOOT_ICON + SPACE_1_5
    } else {
        0.0
    };
    let natural = REASON_TEXT.galley(ui, &text, p.text3, None).size().x;
    let wrap = (natural > room - icon).then_some(room - icon);
    let galley = REASON_TEXT.galley(ui, &text, p.text3, wrap);
    let row = galley.size().y.max(button::HEIGHT);
    let height = FOOT_BORDER + 2.0 * FOOT_PAD_Y + row;
    let rect = Rect::from_min_max(pos2(area.left(), area.bottom() - height), area.max);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0, p.surface);
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(rect.width(), FOOT_BORDER)),
        0,
        p.border,
    );
    let inner_rect = Rect::from_min_max(
        rect.min + vec2(FOOT_PAD_X, FOOT_BORDER + FOOT_PAD_Y),
        rect.max - vec2(FOOT_PAD_X, FOOT_PAD_Y),
    );
    let mut bar = ui.new_child(
        UiBuilder::new()
            .id_salt("wizard-foot")
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    bar.spacing_mut().item_spacing = vec2(FOOT_GAP, 0.0);
    let mut intent = None;
    let back = Button::new("Back")
        .icon(Icon::ArrowL, FOOT_ICON)
        .enabled(index > 0 && !page.locked(index - 1))
        .show(&mut bar);
    if back.clicked() {
        intent = Some(page.go(index - 1));
    }
    // `.row.grow{justify-content:center;gap:6px}`: the info icon when blocked, then the
    // reason, centered in what the buttons leave. A wrapped reason's box fills that
    // room, so it starts at the left with its lines left-aligned.
    let (slot, _) = bar.allocate_exact_size(vec2(room, row), Sense::hover());
    let content = if wrap.is_some() {
        room
    } else {
        icon + galley.size().x
    };
    let mut x = slot.center().x - content / 2.0;
    if reason.is_some() {
        let r = Rect::from_min_size(
            pos2(x, slot.center().y - FOOT_ICON / 2.0),
            vec2(FOOT_ICON, FOOT_ICON),
        );
        icons::paint(bar.painter(), r, Icon::Info, p.text3);
        x += icon;
    }
    let pos = pos2(x, slot.center().y - galley.size().y / 2.0);
    bar.painter().galley(pos, galley, p.text3);
    if Button::new("Save draft")
        .kind(Kind::Ghost)
        .show(&mut bar)
        .clicked()
    {
        // A real draft is not written anywhere.
        intent = Some(Intent::Inform(if ws.simulated {
            SAVE_DRAFT_TOAST
        } else {
            DRAFT_NOT_SAVED
        }));
    }
    let continue_ = Button::new(&next_label)
        .icon_end(Icon::ArrowR, FOOT_ICON)
        .primary()
        .enabled(reason.is_none())
        .show(&mut bar);
    if continue_.clicked() {
        intent = Some(page.go(index + 1));
    }
    // Clicks in the bar's gaps stay with the footer, not the content under it.
    ui.interact(rect, Id::unique("wizard-foot-bg"), Sense::hover());
    (height, intent)
}

/// Back, Save draft, and Continue together.
fn button_widths(ui: &mut Ui, next_label: &str) -> f32 {
    let mut total = 0.0;
    for b in [
        Button::new("Back").icon(Icon::ArrowL, FOOT_ICON),
        Button::new("Save draft").kind(Kind::Ghost),
        Button::new(next_label)
            .icon_end(Icon::ArrowR, FOOT_ICON)
            .primary(),
    ] {
        total += crate::ui::components::measure_width(ui, ("foot-measure", total as u32), |ui| {
            b.show(ui);
        });
    }
    total
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Color32, OutputCommand};
    use eframe::egui::{
        Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, ThemePreference,
    };

    use super::backup;
    use super::diagnostics::{BLOCKED_DETAIL, COPIED};
    use super::items::{CLEAR, ItemsView, NO_MATCH, RECOMMENDED, Sort, SortKey, visible};
    use super::methods::{self, method_note};
    use super::scanner::{DOES_NOT, STALE_TITLE, thousands};
    use super::transfer;
    use super::validate;
    use super::*;
    use super::{conflicts, preview, progress};
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::{
        ConflictResolution, Decision, JobRun, JobStatus, JobSummary, Method, StartBlocker,
        Workspace, job_items, start_blocker,
    };
    use crate::ui::pages::test_support::{assert_near, rects, text, texts};

    /// The 1152px page at the 1440 window (Edge: `board_probe.py Main.dc.html … 1464`).
    const PAGE: f32 = 1152.0;
    /// The narrowest page: the 984 probes.
    const NARROW: f32 = 672.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    /// One frame of `route` at the top left of a `width` page, on the fixture.
    fn run(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        width: f32,
        events: Vec<Event>,
    ) -> (FullOutput, Option<Intent>) {
        run_on(
            ctx,
            route,
            page,
            width,
            events,
            SimulatedWorkspace::new(1).state(),
        )
    }

    /// One frame on `ws`.
    fn run_on(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        width: f32,
        events: Vec<Event>,
        ws: &WorkspaceState,
    ) -> (FullOutput, Option<Intent>) {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0));
        // The window is the page plus the expanded sidebar and the page's margins, as in
        // the probes (1464 for 1152, 984 for 672); the page stays at the origin.
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width + SHELL_AROUND_PAGE, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(screen)
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(width);
            intent = show(&mut col, route, page, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn frame(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        width: f32,
        events: Vec<Event>,
    ) -> (Vec<Shape>, Option<Intent>) {
        let (out, intent) = run(ctx, route, page, width, events);
        (out.shapes.into_iter().map(|c| c.shape).collect(), intent)
    }

    fn settle(ctx: &Context, route: Route, page: &mut MigrationPage, width: f32) -> Vec<Shape> {
        frame(ctx, route, page, width, vec![]);
        frame(ctx, route, page, width, vec![]).0
    }

    fn start() -> Route {
        Route::new(Page::Migration, "start")
    }

    /// One frame of the footer along the bottom of a 1200 by 900 content area (the
    /// 1152px page and its 24px padding).
    fn foot(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        events: Vec<Event>,
    ) -> (Vec<Shape>, f32, Option<Intent>) {
        foot_at(ctx, route, page, PAGE + 48.0, events)
    }

    fn foot_at(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        width: f32,
        events: Vec<Event>,
    ) -> (Vec<Shape>, f32, Option<Intent>) {
        foot_on(
            ctx,
            route,
            page,
            width,
            events,
            SimulatedWorkspace::new(1).state(),
        )
    }

    fn foot_on(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        width: f32,
        events: Vec<Event>,
        ws: &WorkspaceState,
    ) -> (Vec<Shape>, f32, Option<Intent>) {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 900.0));
        let input = RawInput {
            screen_rect: Some(area),
            events,
            ..Default::default()
        };
        let mut result = (0.0, None);
        let mut out = ctx.run_ui(input, |ui| {
            result = footer(ui, area, route, page, ws);
        });
        out.textures_delta.clear();
        (
            out.shapes.into_iter().map(|c| c.shape).collect(),
            result.0,
            result.1,
        )
    }

    fn press(at: Pos2) -> [Vec<Event>; 3] {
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

    /// Clicks `at` on `route` at the 1152 page.
    fn click(ctx: &Context, route: Route, page: &mut MigrationPage, at: Pos2) -> Option<Intent> {
        let [a, b, c] = press(at);
        frame(ctx, route, page, PAGE, a);
        frame(ctx, route, page, PAGE, b);
        frame(ctx, route, page, PAGE, c).1
    }

    /// Clicks `at` in the footer.
    fn click_foot(
        ctx: &Context,
        route: Route,
        page: &mut MigrationPage,
        at: Pos2,
    ) -> Option<Intent> {
        let [a, b, c] = press(at);
        foot(ctx, route, page, a);
        foot(ctx, route, page, b);
        foot(ctx, route, page, c).2
    }

    fn approved() -> MigrationPage {
        let mut page = MigrationPage::default();
        page.seed(SimulatedWorkspace::new(1).state());
        page.choice.agent_approved_for = page.choice.destination.clone();
        page
    }

    fn route(key: &'static str) -> Route {
        Route::new(Page::Migration, key)
    }

    /// The text that starts with `prefix`.
    fn starting(shapes: &[Shape], prefix: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .find(|t| t.0.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix}"))
            .1
    }

    /// Some painted rect is `[x, y, width, height]`, to 0.1.
    fn assert_rect(shapes: &[Shape], expected: [f32; 4]) {
        assert_rect_within(shapes, expected, 0.1);
    }

    /// Some painted rect is `[x, y, width, height]`, to `tolerance`.
    fn assert_rect_within(shapes: &[Shape], expected: [f32; 4], tolerance: f32) {
        let found = rects(shapes).into_iter().any(|r| {
            let r = r.rect;
            [r.min.x, r.min.y, r.width(), r.height()]
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() <= tolerance)
        });
        assert!(found, "no rect {expected:?}");
    }

    /// egui lays a label's glyphs out on a 1/32px grid, Edge does not: chips in a row
    /// drift up to 0.04 each, so a row of ten ends 0.11 apart.
    const CHIP_DRIFT: f32 = 0.15;

    /// Edge, `Main.dc.html` in the wizard at 1464 (`NewMigration.dc.html` at 1176 plus
    /// the 66px stepper and the 20px gap).
    #[test]
    fn new_migration_matches_edge_at_1152() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let s = settle(&ctx, start(), &mut page, PAGE);
        // The stepper, its first group, and the header under it.
        assert_rect(&s, [0.0, 0.0, 289.89, 64.0]);
        assert_rect(&s, [0.0, 0.0, 1571.19, 66.0]);
        assert_near(&[text(&s, "New Migration").top()], &[86.0], 0.1);
        assert_rect(&s, [999.56, 86.0, 152.44, 32.0]);
        // The two cards, their badges, and the options.
        for (x, badge, width) in [(0.0, 459.97, 91.03), (584.0, 922.47, 212.53)] {
            assert_rect(&s, [x, 160.0, 568.0, 262.0]);
            assert_rect(&s, [badge, 175.0, width, 20.0]);
            assert_rect(&s, [x + 17.0, 211.0, 534.0, 84.0]);
            assert_rect(&s, [x + 32.0, 224.0, 32.0, 32.0]);
        }
        assert_rect(&s, [17.0, 303.0, 534.0, 102.0]);
        assert_near(&[text(&s, "Online").left()], &[499.83], 0.1);
        for (label, y) in [
            ("WORKSTATION-OLD", 224.0),
            ("Windows 10 Pro 22H2 · LAN · 192.168.1.24", 246.0),
            (
                "Agent: Running · v0.9.2 · Snapshot: SNAP-0412 · today 13:48",
                266.0,
            ),
            ("Offline. Reconnect this device to select it.", 376.0),
        ] {
            assert_near(
                &[text(&s, label).left(), text(&s, label).top()],
                &[76.0, y],
                0.1,
            );
        }
        // The route check: the card, the rows' tiles 59 apart, the agent button, the note.
        assert_rect(&s, [0.0, 442.0, 1152.0, 356.0]);
        for y in [503.0, 562.0, 621.0, 680.0, 743.0] {
            assert_rect(&s, [17.0, y, 28.0, 28.0]);
        }
        assert_near(&[text(&s, "Different devices").left()], &[57.0], 0.1);
        assert_rect(&s, [1077.14, 503.0, 57.86, 20.0]);
        assert_rect(&s, [1077.84, 621.0, 57.16, 20.0]);
        assert_rect(&s, [987.55, 743.0, 147.45, 28.0]);
        assert_rect(&s, [0.0, 818.0, 1152.0, 44.0]);
        let note = starting(&s, "Your choices");
        assert_near(&[note.left(), note.top()], &[41.0, 831.0], 0.1);
    }

    /// Edge at 696: one column, the header's button on its own line, rows that wrap.
    #[test]
    fn new_migration_matches_edge_at_672() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let s = settle(&ctx, start(), &mut page, 672.0);
        let sub = starting(&s, "Choose the PC");
        assert_near(&[sub.top(), sub.height()], &[122.0, 36.0], 0.1);
        assert_rect(&s, [0.0, 174.0, 152.44, 32.0]);
        assert_rect(&s, [0.0, 226.0, 672.0, 262.0]);
        assert_rect(&s, [0.0, 504.0, 672.0, 244.0]);
        assert_rect(&s, [17.0, 277.0, 638.0, 84.0]);
        for y in [829.0, 888.0, 947.0, 1024.0, 1105.0] {
            assert_rect(&s, [17.0, y, 28.0, 28.0]);
        }
        assert_rect(&s, [507.55, 1105.0, 147.45, 28.0]);
        assert_rect(&s, [0.0, 1198.0, 672.0, 62.0]);
    }

    /// Edge: `.foot` 57 high; Back, the reason centered with its icon, Save draft, and
    /// Continue, which waits for the agent's approval (`freshW`).
    #[test]
    fn footer_matches_edge_and_waits_for_the_approval() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        foot(&ctx, start(), &mut page, vec![]);
        let (s, height, _) = foot(&ctx, start(), &mut page, vec![]);
        assert_eq!(height, 57.0);
        assert_rect(&s, [24.0, 856.0, 76.7, 32.0]);
        assert_rect(&s, [880.56, 856.0, 89.19, 32.0]);
        assert_rect(&s, [981.75, 856.0, 194.25, 32.0]);
        let reason = text(
            &s,
            "Approve starting the agent on the destination to continue.",
        );
        assert_near(
            &[reason.left(), reason.width()],
            &[24.0 + 313.47, 326.31],
            0.1,
        );
        // Back on the first step and Continue while blocked do nothing.
        assert_eq!(
            click_foot(&ctx, start(), &mut page, pos2(60.0, 872.0)),
            None
        );
        assert_eq!(
            click_foot(&ctx, start(), &mut page, pos2(1070.0, 872.0)),
            None
        );
        assert_eq!(page.max_step, 0);
    }

    /// Edge at the 960 window (`Main.dc.html` at 984): the content is 720 wide, the
    /// reason wraps to two lines in its 255.86 box, and the footer grows to 65.
    #[test]
    fn footer_wraps_its_reason_at_the_minimum_window() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        foot_at(&ctx, start(), &mut page, 720.0, vec![]);
        let (s, height, _) = foot_at(&ctx, start(), &mut page, 720.0, vec![]);
        assert_eq!(height, 65.0);
        assert_rect(&s, [24.0, 852.0, 76.7, 32.0]);
        assert_rect(&s, [400.56, 852.0, 89.19, 32.0]);
        assert_rect(&s, [501.75, 852.0, 194.25, 32.0]);
        let reason = text(
            &s,
            "Approve starting the agent on the destination to continue.",
        );
        assert_near(
            &[reason.left(), reason.top(), reason.height()],
            &[24.0 + 108.7, 848.0, 40.0],
            0.1,
        );
    }

    #[test]
    fn footer_continues_once_the_agent_is_approved() {
        let ctx = ctx();
        let mut page = approved();
        let (s, _, _) = foot(&ctx, start(), &mut page, vec![]);
        text(&s, "Ready. Next: Read-only Diagnostics");
        let go = click_foot(&ctx, start(), &mut page, pos2(1070.0, 872.0));
        assert_eq!(go, Some(Intent::Go(route("diagnostics"))));
        assert_eq!(page.max_step, 1);
        assert_eq!(
            click_foot(&ctx, start(), &mut page, pos2(920.0, 872.0)),
            Some(Intent::Inform(SAVE_DRAFT_TOAST))
        );
    }

    /// PLACEHOLDER steps keep Continue disabled; Back still works.
    /// Backup has no gate: Continue goes on to Transfer with nothing to report.
    #[test]
    fn backup_can_be_continued() {
        let ctx = ctx();
        let mut page = approved();
        page.max_step = 7;
        let ws = SimulatedWorkspace::new(1);
        assert_eq!(blocked("backup", &page, ws.state()), None);
        let (s, _, _) = foot(&ctx, route("backup"), &mut page, vec![]);
        assert!(texts(&s).iter().all(|t| t.0 != NOT_BUILT));
        text(&s, "Continue to Transfer");
        assert_eq!(
            click_foot(&ctx, route("backup"), &mut page, pos2(1070.0, 872.0)),
            Some(Intent::Go(route("transfer")))
        );
    }

    #[test]
    fn transfer_can_be_continued() {
        let ctx = ctx();
        let mut page = approved();
        page.max_step = 8;
        let (s, _, _) = foot(&ctx, route("transfer"), &mut page, vec![]);
        text(&s, transfer::GATE);
        assert_eq!(
            click_foot(&ctx, route("transfer"), &mut page, pos2(1070.0, 872.0)),
            None
        );
        page.transfer.method = Some(transfer::Method::Lan);
        let (s, _, _) = foot(&ctx, route("transfer"), &mut page, vec![]);
        assert!(
            texts(&s)
                .iter()
                .all(|t| t.0 != transfer::GATE && t.0 != NOT_BUILT)
        );
        text(&s, "Continue to Validate");
        assert_eq!(
            click_foot(&ctx, route("transfer"), &mut page, pos2(1070.0, 872.0)),
            Some(Intent::Go(route("validate")))
        );
    }

    /// Verification's footer waits for the run (`stepGate`'s `verify`), then Continue
    /// opens Results, which has no footer of its own.
    #[test]
    fn verification_holds_continue_until_it_ran() {
        let ctx = ctx();
        let mut page = approved();
        page.max_step = PROGRESS + 1;
        let (s, _, _) = foot(&ctx, route("verify"), &mut page, vec![]);
        text(&s, verify::GATE);
        text(&s, "Continue to Results");
        assert_eq!(
            click_foot(&ctx, route("verify"), &mut page, pos2(1070.0, 872.0)),
            None
        );
        assert_eq!(
            click_foot(&ctx, route("verify"), &mut page, pos2(60.0, 872.0)),
            Some(Intent::Go(route("progress")))
        );
        let done = verifying("MX-2041", RunStatus::Done, 5);
        let mut ws = done.clone();
        ws.jobs[0].status = JobStatus::Completed;
        let press = |page: &mut MigrationPage| {
            let [a, b, c] = press(pos2(1070.0, 872.0));
            for e in [a, b] {
                foot_on(&ctx, route("verify"), page, PAGE + 48.0, e, &ws);
            }
            foot_on(&ctx, route("verify"), page, PAGE + 48.0, c, &ws).2
        };
        assert_eq!(press(&mut page), Some(Intent::Go(route("results"))));
        assert!(!has_footer(route("results")) && !has_footer(route("confirm")));
        assert!(!has_footer(route("recovery")) && has_footer(route("verify")));
    }

    /// `stepGate`'s `progress`: nothing started, then the job the page follows.
    #[test]
    fn progress_gate_follows_the_job() {
        let mut ws = SimulatedWorkspace::new(1);
        let mut page = approved();
        let gate = |page: &MigrationPage, ws: &SimulatedWorkspace| {
            blocked("progress", page, ws.state()).map(|r| r.into_owned())
        };
        assert_eq!(
            gate(&page, &ws).as_deref(),
            Some("No migration is running. Start one from Final Confirmation.")
        );
        page.started = true;
        let running = Some("The job is running. Continue when it finishes.");
        assert_eq!(gate(&page, &ws).as_deref(), running);
        ws.set_paused("MX-2041", true).expect("paused");
        assert_eq!(
            gate(&page, &ws).as_deref(),
            Some("The job is paused. Continue when it finishes.")
        );
        ws.cancel_job("MX-2041").expect("cancelled");
        assert_eq!(gate(&page, &ws).as_deref(), Some("The job was cancelled."));
        ws.focus_job("MX-2038");
        assert_eq!(
            gate(&page, &ws).as_deref(),
            Some("The job was interrupted. Open Recovery to resume it safely.")
        );
        for done in ["MX-2040", "MX-2039", "MX-2036"] {
            ws.focus_job(done);
            assert_eq!(gate(&page, &ws), None, "{done}");
        }
        ws.focus_job("MX-2042");
        assert_eq!(gate(&page, &ws), None, "queued: the mockup lets it through");
    }

    #[test]
    fn blocked_reasons_follow_the_choice() {
        let ws = SimulatedWorkspace::new(1);
        let mut page = approved();
        assert_eq!(blocked("start", &page, ws.state()).as_deref(), None);
        page.choice.destination = Some("d1".into());
        assert_eq!(
            blocked("start", &page, ws.state()).as_deref(),
            Some("Source and destination must be different devices.")
        );
        page.choice.source = Some("d2".into());
        page.choice.destination = Some("d3".into());
        assert_eq!(
            blocked("start", &page, ws.state()).as_deref(),
            Some("The source device is offline. Reconnect it to continue.")
        );
        page.choice.source = None;
        assert_eq!(
            blocked("start", &page, ws.state()).as_deref(),
            Some("Choose a source and a destination.")
        );
    }

    /// Edge on Diagnostics (`step: 'diagnostics'`): Devices is done, a `✓` in its 16px
    /// `.n` at 17,36; Diagnostics is current at 98.67 (110.98×26); Scan is locked.
    #[test]
    fn done_and_current_steps_match_edge() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let s = settle(&ctx, route("diagnostics"), &mut page, PAGE);
        // The fonts draw the check rather than a missing-glyph box.
        let font = eframe::egui::FontId::proportional(10.0);
        assert!(ctx.fonts_mut(|f| f.has_glyph(&font, '✓')));
        let check = text(&s, "✓");
        assert_near(&[check.center().x, check.center().y], &[25.0, 44.0], 0.6);
        assert_rect(&s, [98.67, 31.0, 110.98, 26.0]);
        assert_eq!(page.max_step, 1);
        // Scan, past the furthest step reached, fades to .45 (`.st[disabled]`).
        let color = |label: &str| {
            fn walk(s: &Shape, label: &str) -> Option<eframe::egui::Color32> {
                match s {
                    Shape::Text(t) if t.galley.text() == label => t.override_text_color,
                    Shape::Vec(v) => v.iter().find_map(|s| walk(s, label)),
                    _ => None,
                }
            }
            s.iter().find_map(|x| walk(x, label))
        };
        let text_color = crate::ui::theme::colors::LIGHT.text;
        assert_eq!(color("Devices"), Some(text_color));
        assert_eq!(color("Scan"), Some(text_color.gamma_multiply(0.45)));
    }

    /// Steps past the furthest reached are locked and named so; reached ones open.
    #[test]
    fn stepper_locks_the_steps_not_reached() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        settle(&ctx, start(), &mut page, PAGE);
        let diagnostics = pos2(150.0, 44.0);
        // Its tip says why.
        frame(
            &ctx,
            start(),
            &mut page,
            PAGE,
            vec![Event::PointerMoved(diagnostics)],
        );
        let s = frame(&ctx, start(), &mut page, PAGE, vec![]).0;
        text(&s, "Complete earlier steps first");
        assert_eq!(click(&ctx, start(), &mut page, diagnostics), None);
        page.max_step = 1;
        assert_eq!(
            click(&ctx, start(), &mut page, diagnostics),
            Some(Intent::Go(route("diagnostics")))
        );
        // On Diagnostics, Devices is done and shows a check.
        let s = settle(&ctx, route("diagnostics"), &mut page, PAGE);
        text(&s, "✓");
        assert_eq!(
            click(&ctx, route("diagnostics"), &mut page, pos2(60.0, 44.0)),
            Some(Intent::Go(start()))
        );
    }

    /// Picking another destination needs a new approval; offline devices stay unpicked.
    #[test]
    fn options_pick_devices_and_the_approval_stays_with_its_destination() {
        let ctx = ctx();
        let mut page = approved();
        settle(&ctx, start(), &mut page, PAGE);
        click(&ctx, start(), &mut page, pos2(300.0, 350.0));
        assert_eq!(page.choice.source.as_deref(), Some("d1"));
        click(&ctx, start(), &mut page, pos2(900.0, 350.0));
        assert_eq!(page.choice.destination.as_deref(), Some("d4"));
        assert!(!page.choice.agent_approved());
        click(&ctx, start(), &mut page, pos2(900.0, 250.0));
        assert!(page.choice.agent_approved());
    }

    /// `setSrc`: another source starts its diagnostics over; the same one keeps them.
    #[test]
    fn a_new_source_resets_the_diagnostics() {
        let ctx = ctx();
        let mut page = approved();
        page.choice.source = Some("d2".into());
        let s = settle(&ctx, start(), &mut page, PAGE);
        let d1 = text(&s, "WORKSTATION-OLD").center();
        assert_eq!(
            click(&ctx, start(), &mut page, d1),
            Some(Intent::SourceChanged)
        );
        assert_eq!(page.choice.source.as_deref(), Some("d1"));
        assert_eq!(click(&ctx, start(), &mut page, d1), None);
    }

    #[test]
    fn buttons_ask_the_shell() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        settle(&ctx, start(), &mut page, PAGE);
        assert_eq!(
            click(&ctx, start(), &mut page, pos2(1070.0, 102.0)),
            Some(Intent::Go(Route::new(Page::Devices, "discovery")))
        );
        assert_eq!(
            click(&ctx, start(), &mut page, pos2(1060.0, 757.0)),
            Some(Intent::Confirm(
                crate::ui::pages::Confirmation::ApproveAgent
            ))
        );
        // Once approved the button is disabled.
        let mut page = approved();
        let s = settle(&ctx, start(), &mut page, PAGE);
        text(&s, "Approved");
        assert_eq!(click(&ctx, start(), &mut page, pos2(1060.0, 757.0)), None);
    }

    /// A step reached by any route (a link, the search) counts as reached.
    #[test]
    fn showing_a_step_reaches_it() {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        settle(&ctx, route("methods"), &mut page, PAGE);
        assert_eq!(page.max_step, 4);
        settle(&ctx, start(), &mut page, PAGE);
        assert_eq!(page.max_step, 4);
    }

    /// The options are buttons named for their device, pressed when picked; the
    /// stepper's steps are named for theirs.
    #[test]
    fn controls_have_accessible_names() {
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut page = MigrationPage::default();
        frame(&ctx, start(), &mut page, PAGE, vec![]);
        let (out, _) = run(&ctx, start(), &mut page, PAGE, vec![]);
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let node = |name: &str| {
            update
                .nodes
                .iter()
                .map(|(_, n)| n)
                .find(|n| n.label() == Some(name))
                .unwrap_or_else(|| panic!("no {name}"))
                .clone()
        };
        use eframe::egui::accesskit::Toggled;
        assert_eq!(node("WORKSTATION-OLD").toggled(), Some(Toggled::True));
        assert_eq!(node("STUDIO-PC").toggled(), Some(Toggled::False));
        assert!(node("DEV-LAPTOP-2022").is_disabled());
        assert!(!node("STUDIO-PC").is_disabled());
        assert!(node("Diagnostics").is_disabled(), "locked");
        assert!(!node("Devices").is_disabled());
        node("Discover devices");
        assert!(!node("Review and approve").is_disabled());
        let mut page = approved();
        frame(&ctx, start(), &mut page, PAGE, vec![]);
        let (out, _) = run(&ctx, start(), &mut page, PAGE, vec![]);
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let approved = update
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Approved"));
        assert!(approved.expect("Approved").1.is_disabled());
    }

    /// The sidebar (240), the page's margins (2 x 24), and the probe's 24px scrollbar.
    const SHELL_AROUND_PAGE: f32 = 312.0;
    /// `.split`'s aside column.
    const ASIDE: f32 = 320.0;

    /// The workspace with the scan at `status`, stale when `stale`.
    fn scanned(status: RunStatus, stale: bool) -> SimulatedWorkspace {
        let mut ws = SimulatedWorkspace::new(1);
        match status {
            RunStatus::Idle | RunStatus::Blocked => {}
            RunStatus::Running => {
                ws.start_scan("d1");
                ws.advance(4);
            }
            RunStatus::Done => {
                ws.start_scan("d1");
                ws.advance(10);
            }
        }
        if stale {
            ws.mark_source_changed();
        }
        ws
    }

    fn scan_shapes(ws: &SimulatedWorkspace, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        run_on(&ctx, route("scan"), &mut page, width, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("scan"), &mut page, width, vec![], ws.state());
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Clicks `at` on the scan page over `ws`.
    fn click_scan(ws: &WorkspaceState, at: Pos2) -> Option<Intent> {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let route = route("scan");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws);
        let [a, b, c] = press(at);
        run_on(&ctx, route, &mut page, PAGE, a, ws);
        run_on(&ctx, route, &mut page, PAGE, b, ws);
        run_on(&ctx, route, &mut page, PAGE, c, ws).1
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Scan: `sims.scan` idle, and done
    /// with `scanStale`; `.split` puts the 320px aside beside the categories.
    #[test]
    fn scanner_matches_edge_at_1152() {
        let s = scan_shapes(&scanned(RunStatus::Idle, false), PAGE);
        assert_rect(&s, [943.7, 92.0, 91.0, 20.0]);
        assert_rect(&s, [1042.8, 86.0, 109.2, 32.0]);
        assert_rect(&s, [0.0, 160.0, 816.0, 860.0]);
        assert_rect(&s, [710.2, 175.0, 88.8, 20.0]);
        assert_rect(&s, [17.0, 211.0, 782.0, 10.0]);
        assert_near(&[text(&s, "0% · 0 of 10 categories").min.y], &[229.0], 0.1);
        assert_rect(&s, [17.0, 253.0, 782.0, 192.0]);
        assert_rect(&s, [388.0, 293.0, 40.0, 40.0]);
        assert_rect(&s, [17.0, 466.0, 28.0, 28.0]);
        assert_rect(&s, [17.0, 507.0, 782.0, 1.0]);
        assert_rect(&s, [17.0, 961.0, 28.0, 28.0]);
        assert_near(&[text(&s, "Waiting").min.y], &[482.0], 0.1);
        assert_rect(&s, [832.0, 160.0, 320.0, 227.0]);
        assert_rect(&s, [832.0, 403.0, 320.0, 164.0]);
        for (label, y) in [
            ("ID", 224.0),
            ("State", 280.0),
            ("Taken", 309.0),
            ("Method", 337.0),
        ] {
            assert_near(
                &[text(&s, label).min.x, text(&s, label).min.y],
                &[849.0, y],
                0.1,
            );
        }
        assert_near(&[text(&s, "WORKSTATION-OLD").min.x], &[955.0], 0.1);
        assert_near(
            &[text(&s, DOES_NOT[1]).min.y, text(&s, DOES_NOT[2]).min.y],
            &[482.0, 530.0],
            0.1,
        );

        let s = scan_shapes(&scanned(RunStatus::Done, true), PAGE);
        assert_rect(&s, [0.0, 162.0, 91.0, 20.0]);
        assert_rect(&s, [99.0, 156.0, 195.4, 32.0]);
        assert_rect(&s, [302.4, 156.0, 114.6, 32.0]);
        assert_rect(&s, [0.0, 208.0, 1152.0, 120.0]);
        assert_near(&[text(&s, STALE_TITLE).min.y], &[221.0], 0.1);
        assert_rect(&s, [41.0, 287.0, 153.4, 28.0]);
        assert_rect(&s, [0.0, 348.0, 816.0, 660.0]);
        assert_rect(&s, [754.2, 363.0, 44.8, 20.0]);
        assert_rect(&s, [18.0, 400.0, 780.0, 8.0]);
        assert_rect(&s, [17.0, 454.0, 28.0, 28.0]);
        assert_rect(&s, [955.0, 469.0, 44.8, 20.0]);
        text(&s, "12,480");
        text(&s, "Today 13:48 (out of date)");
        assert!(texts(&s).iter().all(|t| t.0 != "No snapshot yet"));
    }

    /// Edge at 984: one column (`@media (max-width:1100px)`), 16 between the cards.
    #[test]
    fn scanner_matches_edge_at_672() {
        let s = scan_shapes(&scanned(RunStatus::Idle, false), 672.0);
        assert_rect(&s, [0.0, 180.0, 91.0, 20.0]);
        assert_rect(&s, [99.0, 174.0, 109.2, 32.0]);
        assert_rect(&s, [0.0, 226.0, 672.0, 860.0]);
        assert_rect(&s, [566.2, 241.0, 88.8, 20.0]);
        assert_rect(&s, [17.0, 532.0, 28.0, 28.0]);
        assert_rect(&s, [0.0, 1102.0, 672.0, 227.0]);
        assert_rect(&s, [0.0, 1345.0, 672.0, 144.0]);
        assert_near(&[text(&s, "ID").min.y], &[1166.0], 0.1);
    }

    /// `@media (max-width:1100px)`: the window, not the page, decides; 1101 splits.
    #[test]
    fn the_split_follows_the_window_width() {
        let ws = scanned(RunStatus::Idle, false);
        // A 1100 window leaves a 788 page; 1101 leaves 789.
        let s = scan_shapes(&ws, 1100.0 - SHELL_AROUND_PAGE);
        assert_rect(&s, [0.0, 226.0, 788.0, 860.0]);
        let s = scan_shapes(&ws, 1101.0 - SHELL_AROUND_PAGE);
        assert_rect(&s, [789.0 - ASIDE, 226.0, ASIDE, 227.0]);
    }

    #[test]
    fn scanner_buttons_ask_the_workspace() {
        let ws = scanned(RunStatus::Idle, false);
        assert_eq!(
            click_scan(ws.state(), pos2(1097.0, 102.0)),
            Some(Intent::StartScan("d1".into()))
        );
        let ws = scanned(RunStatus::Done, false);
        assert_eq!(
            click_scan(ws.state(), pos2(190.0, 172.0)),
            Some(Intent::SimulateSourceChange)
        );
        assert_eq!(
            click_scan(ws.state(), pos2(360.0, 172.0)),
            Some(Intent::StartScan("d1".into()))
        );
        // Stale: the change is already simulated; re-validate instead.
        let ws = scanned(RunStatus::Done, true);
        assert_eq!(click_scan(ws.state(), pos2(190.0, 172.0)), None);
        assert_eq!(
            click_scan(ws.state(), pos2(110.0, 301.0)),
            Some(Intent::RevalidateScan)
        );
        let ws = scanned(RunStatus::Running, false);
        assert_eq!(click_scan(ws.state(), pos2(1097.0, 102.0)), None);
    }

    /// A caption of several lines takes its own room: the next row starts below it.
    #[test]
    fn a_long_category_caption_pushes_the_next_row_down() {
        let ws = scanned(RunStatus::Done, false);
        let mut state = ws.state().clone();
        let long = "Not collected: .config/git/something (not a settings file). ".repeat(8);
        state.scan.categories[0].detail = long.trim_end().to_owned();
        let below = state.scan.categories[1].title.clone();
        let ctx = ctx();
        let mut page = MigrationPage::default();
        run_on(&ctx, route("scan"), &mut page, 672.0, vec![], &state);
        let (out, _) = run_on(&ctx, route("scan"), &mut page, 672.0, vec![], &state);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let caption = text(&s, &state.scan.categories[0].detail);
        let title = text(&s, &below);
        assert!(caption.height() > 60.0, "wrapped: {caption:?}");
        assert!(caption.max.x <= 672.0, "inside the page: {caption:?}");
        assert!(title.min.y > caption.max.y, "{caption:?} {title:?}");
    }

    /// The badge, bar, and tiles follow the scan; changed categories turn warn.
    #[test]
    fn scanner_tones_follow_the_scan() {
        use crate::ui::theme::colors::LIGHT;
        let s = scan_shapes(&scanned(RunStatus::Running, false), PAGE);
        let badge = rects(&s)
            .into_iter()
            .find(|r| r.rect.min.y == 175.0 && r.rect.max.x == 799.0)
            .expect("badge");
        assert_eq!(badge.fill, Tone::Info.colors(&LIGHT).1);
        text(&s, "Scanning");
        text(&s, "Scanning…");
        text(&s, "40% · 4 of 10 categories");
        assert_eq!(fill_at(&s, [18.0, 212.0, 312.0, 8.0]), LIGHT.primary);
        let s = scan_shapes(&scanned(RunStatus::Done, false), PAGE);
        text(&s, "Snapshot ready");
        text(&s, "Valid");
        text(&s, "Today 13:48 (current)");
        assert_eq!(
            fill_at(&s, [18.0, 260.0, 780.0, 8.0]),
            Tone::Ok.solid(&LIGHT)
        );
        assert_eq!(fill_at(&s, [17.0, 314.0, 28.0, 28.0]), LIGHT.ok_bg);
        let s = scan_shapes(&scanned(RunStatus::Done, true), PAGE);
        assert_eq!(
            fill_at(&s, [18.0, 400.0, 780.0, 8.0]),
            Tone::Warn.solid(&LIGHT)
        );
        assert_eq!(fill_at(&s, [17.0, 454.0, 28.0, 28.0]), LIGHT.warn_bg);
        assert_eq!(fill_at(&s, [17.0, 564.0, 28.0, 28.0]), LIGHT.ok_bg);
        assert_eq!(thousands(1), "1");
        assert_eq!(thousands(412), "412");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    /// `scanGate`: Continue waits for a current snapshot.
    #[test]
    fn scanner_gates_continue() {
        let ctx = ctx();
        for (ws, reason) in [
            (
                scanned(RunStatus::Idle, false),
                Some("Run the source scan to continue."),
            ),
            (
                scanned(RunStatus::Running, false),
                Some("Scan in progress. The source is only read, never changed."),
            ),
            (
                scanned(RunStatus::Done, true),
                Some("The source changed after the snapshot. Re-validate the snapshot."),
            ),
            (scanned(RunStatus::Done, false), None),
        ] {
            let mut page = approved();
            page.max_step = 2;
            let (s, _, _) = foot_on(&ctx, route("scan"), &mut page, PAGE, vec![], ws.state());
            if let Some(r) = reason {
                text(&s, r);
            }
            let [a, b, c] = press(pos2(1070.0, 872.0));
            for e in [a, b] {
                foot_on(&ctx, route("scan"), &mut page, PAGE, e, ws.state());
            }
            let (_, _, go) = foot_on(&ctx, route("scan"), &mut page, PAGE, c, ws.state());
            assert_eq!(
                go,
                reason.is_none().then(|| Intent::Go(route("items"))),
                "{reason:?}"
            );
        }
    }

    /// The workspace with the diagnostics at `status` (Blocked: paused on HKLM).
    fn diagnosed(status: RunStatus) -> SimulatedWorkspace {
        let mut ws = SimulatedWorkspace::new(1);
        match status {
            RunStatus::Idle => {}
            RunStatus::Running => {
                ws.start_diagnostics("d1");
                ws.advance(2);
            }
            RunStatus::Blocked => {
                ws.start_diagnostics("d1");
                ws.advance(5);
            }
            RunStatus::Done => {
                ws.grant_elevation();
                ws.start_diagnostics("d1");
                ws.advance(8);
            }
        }
        assert_eq!(ws.state().diagnostics.status, status);
        ws
    }

    fn diag_shapes(status: RunStatus, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let ws = diagnosed(status);
        let mut page = MigrationPage::default();
        run_on(
            &ctx,
            route("diagnostics"),
            &mut page,
            width,
            vec![],
            ws.state(),
        );
        let (out, _) = run_on(
            &ctx,
            route("diagnostics"),
            &mut page,
            width,
            vec![],
            ws.state(),
        );
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Clicks `at` on the diagnostics page over `ws`; the last frame's output.
    fn click_diag(ws: &WorkspaceState, at: Pos2) -> (FullOutput, Option<Intent>) {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let route = route("diagnostics");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws);
        let [a, b, c] = press(at);
        run_on(&ctx, route, &mut page, PAGE, a, ws);
        run_on(&ctx, route, &mut page, PAGE, b, ws);
        run_on(&ctx, route, &mut page, PAGE, c, ws)
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Diagnostics, `sims.diag` idle,
    /// blocked at 4 and done.
    /// Nor a scan of one device with another source.
    #[test]
    fn a_scan_of_another_source_does_not_count() {
        let mut ws = SimulatedWorkspace::new(1);
        let mut page = MigrationPage::default();
        page.use_as_source(ws.state(), "d1");
        ws.start_scan("d1");
        let mut state = ws.state().clone();
        state.scan.status = RunStatus::Done;
        assert_eq!(fixed_blocker("scan", &page, &state), None);
        state.scan.device = "d2".to_owned();
        assert_eq!(
            fixed_blocker("scan", &page, &state),
            Some("Run the source scan to continue.")
        );
    }

    /// A run that read one device does not let the wizard go on with another source.
    #[test]
    fn a_run_for_another_source_does_not_count() {
        let mut ws = SimulatedWorkspace::new(1);
        let mut page = MigrationPage::default();
        page.use_as_source(ws.state(), "d1");
        ws.start_diagnostics("d1");
        let mut state = ws.state().clone();
        state.diagnostics.status = RunStatus::Done;
        assert_eq!(fixed_blocker("diagnostics", &page, &state), None);
        state.diagnostics.device = "d2".to_owned();
        assert_eq!(
            fixed_blocker("diagnostics", &page, &state),
            Some("Run the read-only diagnostics to continue.")
        );
    }

    #[test]
    fn diagnostics_match_edge_at_1152() {
        let s = diag_shapes(RunStatus::Idle, PAGE);
        assert_rect(&s, [907.8, 92.0, 91.0, 20.0]);
        assert_rect(&s, [1006.8, 86.0, 145.2, 32.0]);
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 160.0, 276.0, 88.0]);
        }
        assert_rect(&s, [889.0, 229.0, 250.0, 6.0]);
        assert_rect(&s, [0.0, 268.0, 1152.0, 718.0]);
        assert_near(
            &[text(&s, "Checks").min.y, text(&s, "Not run").max.x],
            &[283.0, 1135.0],
            2.0,
        );
        assert_rect(&s, [556.0, 351.0, 40.0, 40.0]);
        assert_rect(&s, [17.0, 496.0, 28.0, 28.0]);
        assert_rect(&s, [1072.0, 496.0, 63.0, 20.0]);
        assert_rect(&s, [17.0, 930.0, 28.0, 28.0]);
        assert_near(
            &[text(&s, "Windows version and build").min.y],
            &[496.0],
            0.1,
        );

        let s = diag_shapes(RunStatus::Blocked, PAGE);
        assert_rect(&s, [1061.0, 86.0, 91.0, 20.0]);
        assert_rect(&s, [0.0, 160.0, 1152.0, 120.0]);
        assert_near(
            &{
                let r = text(&s, "Permission required");
                [r.min.x, r.min.y]
            },
            &[41.0, 173.0],
            0.1,
        );
        assert_rect(&s, [41.0, 239.0, 156.9, 28.0]);
        assert_rect(&s, [876.0, 300.0, 276.0, 88.0]);
        assert_rect(&s, [890.0, 370.0, 124.0, 4.0]);
        assert_rect(&s, [0.0, 408.0, 1152.0, 544.0]);
        assert_rect(&s, [1077.2, 462.0, 57.9, 20.0]);
        assert_rect(&s, [1004.2, 710.0, 130.8, 20.0]);
        assert_rect(&s, [1072.0, 772.0, 63.0, 20.0]);
        text(&s, BLOCKED_DETAIL);

        let s = diag_shapes(RunStatus::Done, PAGE);
        assert_rect(&s, [797.4, 92.0, 91.0, 20.0]);
        assert_rect(&s, [896.4, 86.0, 107.5, 32.0]);
        assert_rect(&s, [1011.9, 86.0, 140.1, 32.0]);
        assert_rect(&s, [890.0, 230.0, 248.0, 4.0]);
        assert_rect(&s, [0.0, 268.0, 1152.0, 544.0]);
        assert_rect(&s, [1071.1, 632.0, 63.9, 20.0]);
        assert_rect(&s, [1091.7, 694.0, 43.3, 20.0]);
        text(&s, "Finished. No blocking issues.");
        assert!(
            texts(&s)
                .iter()
                .all(|t| t.0 != "Diagnostics have not run yet")
        );
    }

    /// Edge at 984 (a 672 page): the actions wrap under the title; the HKLM text wraps.
    #[test]
    fn diagnostics_match_edge_at_672() {
        let s = diag_shapes(RunStatus::Blocked, 672.0);
        assert_rect(&s, [0.0, 156.0, 91.0, 20.0]);
        assert_rect(&s, [0.0, 196.0, 672.0, 138.0]);
        assert_rect(&s, [41.0, 293.0, 156.9, 28.0]);
        assert_rect(&s, [516.0, 354.0, 156.0, 88.0]);
        assert_rect(&s, [0.0, 462.0, 672.0, 544.0]);
        assert_rect(&s, [524.2, 764.0, 130.8, 20.0]);

        let s = diag_shapes(RunStatus::Done, 672.0);
        assert_rect(&s, [0.0, 162.0, 91.0, 20.0]);
        assert_rect(&s, [99.0, 156.0, 107.5, 32.0]);
        assert_rect(&s, [214.5, 156.0, 140.1, 32.0]);
        assert_rect(&s, [529.0, 277.0, 130.0, 6.0]);
        assert_rect(&s, [0.0, 316.0, 672.0, 580.0]);
        assert_rect(&s, [591.1, 680.0, 63.9, 20.0]);
    }

    /// The workspace with `ids` selected.
    fn picked(ids: &[&str]) -> SimulatedWorkspace {
        let mut ws = SimulatedWorkspace::new(1);
        for id in ids {
            ws.toggle_item(id);
        }
        ws
    }

    /// Two frames of Item Selection over `ws`, with `view` as the step's view state.
    fn items_shapes(ws: &WorkspaceState, width: f32, view: ItemsView) -> Vec<Shape> {
        let ctx = ctx();
        let mut page = MigrationPage {
            items: view,
            ..MigrationPage::default()
        };
        run_on(&ctx, route("items"), &mut page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("items"), &mut page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Clicks `at` on Item Selection; returns the intent and the view state after.
    fn click_items(ws: &WorkspaceState, view: ItemsView, at: Pos2) -> (Option<Intent>, ItemsView) {
        let ctx = ctx();
        let mut page = MigrationPage {
            items: view,
            ..MigrationPage::default()
        };
        let route = route("items");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws);
        let [a, b, c] = press(at);
        let mut intents = Vec::new();
        for events in [a, b, c] {
            intents.extend(run_on(&ctx, route, &mut page, PAGE, events, ws).1);
        }
        assert!(intents.len() <= 1, "one click, one intent: {intents:?}");
        (intents.pop(), page.items)
    }

    /// The names in the order the table paints them, top to bottom.
    fn row_names(s: &[Shape], ws: &WorkspaceState) -> Vec<String> {
        let mut rows: Vec<(f32, String)> = ws
            .items
            .iter()
            .map(|i| (text(s, &i.name).min.y, i.name.clone()))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// The mockup's recommended selection, Visual Studio Code reinstalled and
    /// PostgreSQL skipped: the state the Methods probe seeds.
    fn methods_ws() -> SimulatedWorkspace {
        let ids = [
            "vscode",
            "git",
            "node",
            "rust",
            "python",
            "docker",
            "pg",
            "ps",
            "office",
            "chrome",
            "terminal",
            "psprofile",
            "docs",
            "projects",
        ]
        .map(String::from);
        let mut ws = SimulatedWorkspace::new(1);
        ws.set_selected(&ids, true);
        ws.set_method("vscode", Some(Method::Reinstall));
        ws.set_method("pg", Some(Method::Skip));
        ws
    }

    /// Two frames of Migration Methods over `ws`.
    fn methods_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        run_on(&ctx, route("methods"), &mut page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("methods"), &mut page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The recommended items, Windows Subsystem for Linux 2 skipped and the Build
    /// Tools approved: the state the Dependencies probe seeds.
    fn deps_ws() -> SimulatedWorkspace {
        let mut ws = methods_ws();
        ws.set_method("vscode", None);
        ws.set_method("pg", None);
        ws.set_dependency("wsl2", Decision::Skip);
        ws.set_dependency("vsbuild", Decision::Install);
        ws
    }

    /// Two frames of Dependencies over `ws`, the destination chosen.
    fn deps_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let mut page = approved();
        run_on(&ctx, route("deps"), &mut page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("deps"), &mut page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The recommended items on their recommended methods (the Validation probe's seed),
    /// validated for the destination when `done`.
    fn validate_ws(done: bool) -> SimulatedWorkspace {
        let mut ws = methods_ws();
        ws.set_method("pg", None);
        ws.apply_recommended_methods();
        if done {
            ws.start_validation(Some("d3"), Default::default());
            ws.advance(8);
        }
        ws
    }

    fn validate_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let mut page = approved();
        run_on(&ctx, route("validate"), &mut page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("validate"), &mut page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge with Visual Studio Code and PostgreSQL open (`open` seeded in
    /// `Preview.dc.html`): the Item column widens to 461.09 for the steps, each step's
    /// number in its 18px column, shrunk to 16.64 beside the long first Dump step, which
    /// wraps; the note two lines under them; the rows 219 and 239 tall.
    #[test]
    fn preview_open_rows_match_edge() {
        let ws = preview_ws();
        let mut page = approved();
        page.preview.open = ["vscode", "pg"].map(str::to_owned).into();
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        let at = |label: &str, y: f32| {
            texts(&s)
                .into_iter()
                .find(|t| t.0 == label && t.1.min.y == y)
                .unwrap_or_else(|| {
                    let all: Vec<_> = texts(&s).into_iter().filter(|t| t.0 == label).collect();
                    panic!("{label} at {y}: {all:?}")
                })
                .1
        };
        for (x, label) in [
            (61.0, "Item"),
            (522.09, "Method"),
            (702.89, "Change on destination"),
            (987.17, "Risk"),
            (1073.5, "Conflicts"),
        ] {
            assert!(
                (at(label, 315.0).min.x - x).abs() < 0.05,
                "{label} {:?}",
                at(label, 315.0)
            );
        }
        assert_eq!(at("Steps on the destination", 398.0).min.x, 61.0);
        for (i, y) in [418.0, 442.0, 466.0, 490.0].into_iter().enumerate() {
            assert_eq!(at(Method::Reinstall.steps()[i], y).min.x, 87.0);
        }
        assert_eq!(
            at(
                &(1..=4).map(|n| n.to_string()).collect::<Vec<_>>()[0],
                420.0
            )
            .min
            .x,
            61.0
        );
        let vscode = &ws.state().items[0];
        let note = at(&vscode.note, 518.0);
        assert_eq!(note.height(), 32.0);
        let dump = at(Method::Dump.steps()[0], 942.0);
        assert!((dump.min.x - 85.64).abs() < 0.05, "{dump:?}");
        assert_eq!(dump.height(), 40.0);
        assert_eq!(at("1", 954.0).min.x, 61.0);
        assert_eq!(at(Method::Dump.steps()[1], 986.0).min.x, 87.0);
        // Two lines centered on the 198 of content: Edge's glyphs at 435, the line at 433.
        assert!((at("Reinstall + restore settings", 433.0).min.x - 522.09).abs() < 0.05);
        // The open rows are 219 and 239: the rows below follow (PostgreSQL is the 7th).
        text(&s, "18.0 GB");
        assert_eq!(at("PostgreSQL 16", 878.0).min.x, 61.0);
        assert_eq!(at("Docker Desktop", 819.0).min.x, 61.0);
        // `.hl`: the open rows are `surface2`.
        let light = crate::ui::theme::colors::LIGHT;
        let hl = rects(&s)
            .into_iter()
            .filter(|r| r.fill == light.surface2 && r.rect.width() == 1150.0)
            .count();
        assert_eq!(hl, 2);
    }

    /// Edge at 984: the badge under the title, the stats three and one, the names and
    /// methods wrapping in narrower columns, the bottom cards 328 wide and 264 tall.
    #[test]
    fn preview_matches_edge_at_672() {
        let ws = preview_ws();
        let s = preview_shapes(&mut approved(), ws.state(), NARROW);
        assert_rect_within(&s, [0.0, 174.0, 140.33, 20.0], 0.02);
        for x in [0.0, 229.33, 458.66] {
            assert_rect_within(&s, [x, 214.0, 213.33, 74.0], 0.02);
        }
        assert_rect_within(&s, [0.0, 304.0, 213.33, 74.0], 0.02);
        assert_rect(&s, [0.0, 398.0, 260.0, 32.0]);
        assert_rect(&s, [0.0, 450.0, 672.0, 1072.0]);
        for (x, label) in [
            (204.08, "Method"),
            (329.67, "Change on destination"),
            (517.63, "Risk"),
            (603.95, "Conflicts"),
        ] {
            let th = texts(&s)
                .into_iter()
                .find(|t| t.0 == label && t.1.min.y == 459.0)
                .expect(label);
            assert!((th.1.min.x - x).abs() < 0.05, "{label}");
        }
        let name = text(&s, "Visual Studio Code");
        assert_eq!((name.min, name.height()), (pos2(61.0, 498.0), 40.0));
        assert_eq!(text(&s, "412 MB").min.y, 538.0);
        for r in [[0.0, 1542.0, 328.0, 264.0], [344.0, 1542.0, 328.0, 264.0]] {
            assert_rect(&s, r);
        }
        for (x, y) in [
            (17.0, 1593.0),
            (17.0, 1625.0),
            (17.0, 1673.0),
            (17.0, 1741.0),
            (361.0, 1593.0),
            (361.0, 1681.0),
            (361.0, 1749.0),
        ] {
            assert_rect(&s, [x, y, 24.0, 24.0]);
        }
    }

    /// Edge with WSL 2 approved too (the app capture's Approve all required): the
    /// restart line, longer than "No restart is planned.", wraps once more at 672 and
    /// makes the cards 272 tall; at 1152 nothing moves.
    #[test]
    fn preview_restart_matches_edge() {
        use crate::application::services::workspace::Decision;
        let mut ws = preview_ws();
        ws.set_dependency("wsl2", Decision::Install);
        let s = preview_shapes(&mut approved(), ws.state(), PAGE);
        text(&s, preview::RESTART);
        assert_eq!(text(&s, "18").min, pos2(889.0, 191.0));
        for r in [[0.0, 1162.0, 568.0, 204.0], [584.0, 1162.0, 568.0, 204.0]] {
            assert_rect(&s, r);
        }
        for (x, y) in [
            (17.0, 1213.0),
            (17.0, 1245.0),
            (17.0, 1277.0),
            (17.0, 1325.0),
            (601.0, 1213.0),
            (601.0, 1261.0),
            (601.0, 1309.0),
        ] {
            assert_rect(&s, [x, y, 24.0, 24.0]);
        }
        let s = preview_shapes(&mut approved(), ws.state(), NARROW);
        for r in [[0.0, 1542.0, 328.0, 272.0], [344.0, 1542.0, 328.0, 272.0]] {
            assert_rect(&s, r);
        }
        for (x, y) in [
            (17.0, 1593.0),
            (17.0, 1641.0),
            (17.0, 1689.0),
            (17.0, 1757.0),
            (361.0, 1593.0),
            (361.0, 1681.0),
            (361.0, 1749.0),
        ] {
            assert_rect(&s, [x, y, 24.0, 24.0]);
        }
    }

    /// The risk chips and the filter (names only) pick the rows; a filter matching none
    /// shows the empty state, whose Clear filters brings them back; a chevron opens and
    /// closes a row's steps; the effects follow the backups, WSL 2 and the guided items;
    /// the footer goes on to Conflicts, and the view starts over off the step.
    /// With nothing rating risk, as in the local workspace, "High 0" would read as
    /// "nothing is risky": the chips are not offered, and the column shows a dash.
    #[test]
    fn preview_offers_no_risk_filter_when_nothing_is_rated() {
        let ws = preview_ws();
        let mut state = ws.state().clone();
        let chips = |state: &WorkspaceState| {
            let s = preview_shapes(&mut approved(), state, PAGE);
            texts(&s)
                .iter()
                .filter(|t| matches!(t.0.as_str(), "All" | "High" | "Medium" | "Low"))
                .count()
        };
        assert!(chips(&state) >= 4);
        for item in &mut state.items {
            item.risk = None;
        }
        assert_eq!(chips(&state), 0);
    }

    #[test]
    fn preview_controls() {
        use crate::application::services::workspace::{Decision, Risk};
        let ctx = ctx();
        let mut page = approved();
        let mut ws = preview_ws();
        let click = |page: &mut MigrationPage, ws: &WorkspaceState, at: Pos2| {
            for e in press(at) {
                run_on(&ctx, route("preview"), page, PAGE, e, ws);
            }
        };
        click(&mut page, ws.state(), pos2(360.0, 270.0));
        assert_eq!(page.preview.risk, Some(Risk::High));
        page.preview.query = "code".into();
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        text(&s, preview::NO_MATCH);
        let clear = text(&s, "Clear filters").center();
        click(&mut page, ws.state(), clear);
        assert_eq!(page.preview, preview::PreviewView::default());
        click(&mut page, ws.state(), pos2(440.0, 270.0));
        assert_eq!(page.preview.risk, Some(Risk::Medium));
        let names = |page: &MigrationPage, ws: &WorkspaceState| {
            preview::visible(&ws.items, &page.preview)
                .iter()
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&page, ws.state()),
            ["docker", "pg", "docs", "projects"]
        );
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        text(&s, "Docker Desktop");
        assert!(texts(&s).iter().all(|t| t.0 != "Visual Studio Code"));
        click(&mut page, ws.state(), pos2(290.0, 270.0));
        assert_eq!(page.preview.risk, None);
        page.preview.query = " Post".into();
        assert_eq!(names(&page, ws.state()), ["pg"]);
        // Names only: Visual Studio Code's publisher is Microsoft.
        page.preview.query = "microsoft".into();
        assert_eq!(names(&page, ws.state()), ["office"]);
        page.preview.query.clear();
        let chevron = |page: &mut MigrationPage, ws: &WorkspaceState| {
            let s = preview_shapes(page, ws, PAGE);
            let mut boxes: Vec<_> = rects(&s)
                .into_iter()
                .filter(|r| r.rect.min.x == 13.0 && r.rect.size() == vec2(24.0, 24.0))
                .map(|r| r.rect)
                .collect();
            boxes.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
            boxes[0].center()
        };
        let first = chevron(&mut page, ws.state());
        assert_eq!(first, pos2(25.0, 372.0));
        click(&mut page, ws.state(), first);
        assert!(page.preview.open.contains("vscode"));
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        text(&s, "Steps on the destination");
        text(&s, &ws.state().items[0].note);
        let open = chevron(&mut page, ws.state());
        click(&mut page, ws.state(), open);
        assert!(page.preview.open.is_empty());
        assert_eq!(preview::chevron(true), crate::ui::theme::icons::Icon::ChevD);
        assert_eq!(
            preview::chevron(false),
            crate::ui::theme::icons::Icon::ChevR
        );
        // Medium is `b-warn`; the change is `text2`; an item without a method reads
        // "Not chosen" and "—".
        let light = crate::ui::theme::colors::LIGHT;
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        // The first Medium under the header row (the chip reads Medium too).
        let medium = texts(&s)
            .into_iter()
            .find(|t| t.0 == "Medium" && t.1.min.y > 340.0)
            .expect("Medium cell")
            .1;
        let badge = rects(&s)
            .into_iter()
            .find(|r| r.rect.contains(medium.center()) && r.rect.height() == 20.0)
            .expect("Medium badge");
        assert_eq!(badge.fill, Tone::Warn.colors(&light).1);
        let color = |s: &[Shape], label: &str| {
            fn walk(s: &Shape, label: &str) -> Option<eframe::egui::Color32> {
                match s {
                    Shape::Text(t) if t.galley.text() == label => Some(
                        t.override_text_color
                            .unwrap_or(t.galley.job.sections[0].format.color),
                    ),
                    Shape::Vec(v) => v.iter().find_map(|s| walk(s, label)),
                    _ => None,
                }
            }
            s.iter().find_map(|x| walk(x, label))
        };
        assert_eq!(color(&s, Method::Reinstall.change()), Some(light.text2));
        ws.set_method("vscode", None);
        let s = preview_shapes(&mut page, ws.state(), PAGE);
        text(&s, "Not chosen");
        text(&s, "—");
        ws.set_method("vscode", Some(Method::Reinstall));
        // The effects.
        let effects = |page: &mut MigrationPage, ws: &WorkspaceState| {
            let s = preview_shapes(page, ws, PAGE);
            [
                preview::BACKED_UP,
                preview::NOT_BACKED_UP,
                preview::RESTART,
                preview::GUIDED,
            ]
            .map(|line| texts(&s).iter().any(|t| t.0 == line))
        };
        assert_eq!(effects(&mut page, ws.state()), [true, false, false, true]);
        page.backup.overwrite = false;
        ws.set_dependency("wsl2", Decision::Install);
        ws.set_method("ps", Some(Method::Skip));
        ws.set_method("office", Some(Method::Skip));
        assert_eq!(effects(&mut page, ws.state()), [false, true, true, false]);
        // The footer.
        assert_eq!(blocked("preview", &page, ws.state()), None);
        let [a, b, c] = press(pos2(1070.0, 872.0));
        foot_on(
            &ctx,
            route("preview"),
            &mut page,
            PAGE + 48.0,
            a,
            ws.state(),
        );
        foot_on(
            &ctx,
            route("preview"),
            &mut page,
            PAGE + 48.0,
            b,
            ws.state(),
        );
        let (s, _, go) = foot_on(
            &ctx,
            route("preview"),
            &mut page,
            PAGE + 48.0,
            c,
            ws.state(),
        );
        text(&s, "Continue to Conflicts");
        assert_eq!(go, Some(Intent::Go(route("conflicts"))));
        page.preview.risk = Some(Risk::Low);
        page.sync(route("validate"), ws.state());
        assert_eq!(page.preview, preview::PreviewView::default());
    }

    /// The Validation probe's seed with the decisions the app capture makes on
    /// Dependencies: WSL 2 skipped, the rest installed.
    fn preview_ws() -> SimulatedWorkspace {
        use crate::application::services::workspace::Decision;
        let mut ws = validate_ws(true);
        ws.set_dependency("wsl2", Decision::Skip);
        for id in ["vsbuild", "vcredist", "pgext"] {
            ws.set_dependency(id, Decision::Install);
        }
        ws
    }

    fn preview_shapes(page: &mut MigrationPage, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run_on(&ctx, route("preview"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("preview"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn conflicts_ws() -> SimulatedWorkspace {
        let mut ws = preview_ws();
        ws.set_conflict("c2", ConflictResolution::Overwrite, Some("d3"));
        ws
    }

    /// The capture path's state at Final Confirmation: every conflict resolved, LAN.
    /// The capture path's state at Final Confirmation: the four dependencies approved,
    /// validated for WORKSTATION-NEW afterwards, every conflict resolved (VS Code with
    /// Overwrite).
    fn confirm_ws() -> SimulatedWorkspace {
        use crate::application::services::workspace::Decision;
        let mut ws = conflicts_ws();
        ws.set_dependency("wsl2", Decision::Install);
        ws.start_validation(Some("d3"), Default::default());
        ws.advance(8);
        ws.resolve_safest(Some("d3"));
        ws
    }

    fn confirm_page() -> MigrationPage {
        let mut page = approved();
        page.transfer.method = Some(transfer::Method::Lan);
        page.max_step = 12;
        page
    }

    fn confirm_shapes(page: &mut MigrationPage, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run_on(&ctx, route("confirm"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("confirm"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// The color text `label` is drawn in.
    fn text_color(shapes: &[Shape], label: &str) -> Color32 {
        fn walk(s: &Shape, label: &str) -> Option<Color32> {
            match s {
                Shape::Text(t) if t.galley.text() == label => Some(
                    t.override_text_color
                        .unwrap_or(t.galley.job.sections[0].format.color),
                ),
                Shape::Vec(v) => v.iter().find_map(|s| walk(s, label)),
                _ => None,
            }
        }
        shapes
            .iter()
            .find_map(|x| walk(x, label))
            .unwrap_or_else(|| panic!("no text {label:?}"))
    }

    /// The final approval's box says what to type.
    #[test]
    fn the_confirm_box_names_the_destination() {
        let ws = confirm_ws();
        let mut page = confirm_page();
        let ctx = ctx();
        ctx.enable_accesskit();
        run_on(
            &ctx,
            route("confirm"),
            &mut page,
            1152.0,
            vec![],
            ws.state(),
        );
        let (out, _) = run_on(
            &ctx,
            route("confirm"),
            &mut page,
            1152.0,
            vec![],
            ws.state(),
        );
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let want = "Type the destination name WORKSTATION-NEW to confirm";
        assert!(update.nodes.iter().any(|(_, n)| n.label() == Some(want)
            && n.role() == eframe::egui::accesskit::Role::TextInput));
    }

    #[test]
    fn confirm_matches_edge_at_1152() {
        let ws = confirm_ws();
        let s = confirm_shapes(&mut confirm_page(), ws.state(), PAGE);
        assert_rect(&s, [0.0, 160.0, 816.0, 363.0]);
        assert_rect(&s, [0.0, 539.0, 816.0, 238.0]);
        assert_rect(&s, [17.0, 211.0, 32.0, 32.0]);
        assert_rect_within(&s, [240.45, 211.0, 32.0, 32.0], 0.03);
        assert_eq!(text(&s, "WORKSTATION-OLD").min, pos2(61.0, 217.0));
        let dest = starting(&s, "WORKSTATION-NEW");
        assert_near(&[dest.min.x, dest.width()], &[284.45, 144.06], 0.03);
        assert_rect_within(&s, [670.66, 217.0, 128.34, 20.0], 0.04);
        for (label, y) in [
            ("Items", 257.0),
            ("Data", 285.0),
            ("Methods", 313.0),
            ("Package", 361.0),
            ("Transfer", 389.0),
            ("Backups", 417.0),
            ("Conflicts", 445.0),
            ("Dependencies", 473.0),
        ] {
            let at = pos2(17.0, y);
            assert!(
                texts(&s).iter().any(|(t, r)| t == label && r.min == at),
                "{label}"
            );
        }
        // The Methods row wraps to two lines in the 606px value column.
        let methods = starting(&s, "5 reinstall");
        assert_eq!(methods.min, pos2(193.0, 313.0));
        assert_eq!(methods.height(), 40.0);
        for y in [591.0, 621.0, 651.0] {
            assert_rect(&s, [17.0, y, 16.0, 16.0]);
        }
        assert_eq!(starting(&s, "I reviewed").min, pos2(41.0, 590.0));
        assert_eq!(
            starting(&s, "Type the destination name W").min,
            pos2(17.0, 680.0)
        );
        assert_rect(&s, [17.0, 706.0, 380.0, 32.0]);
        assert_eq!(text(&s, confirm::NAME_EXACT).min, pos2(17.0, 744.0));
        assert_rect(&s, [832.0, 160.0, 320.0, 116.0]);
        assert_rect(&s, [832.0, 292.0, 320.0, 40.0]);
        let reason = text(&s, confirm::REASON_TICK);
        assert_eq!(reason.min, pos2(832.0, 348.0));
        assert_eq!(reason.height(), 32.0);
    }

    #[test]
    fn confirm_matches_edge_at_672() {
        let ws = confirm_ws();
        let s = confirm_shapes(&mut confirm_page(), ws.state(), 672.0);
        assert_rect(&s, [0.0, 178.0, 672.0, 363.0]);
        assert_rect(&s, [0.0, 557.0, 672.0, 274.0]);
        assert_rect_within(&s, [526.67, 235.0, 128.33, 20.0], 0.04);
        assert_eq!(starting(&s, "5 reinstall").min, pos2(193.0, 331.0));
        for y in [609.0, 639.0, 687.0] {
            assert_rect(&s, [17.0, y, 16.0, 16.0]);
        }
        assert_eq!(starting(&s, "I understand that items").height(), 36.0);
        assert_rect(&s, [17.0, 760.0, 380.0, 32.0]);
        assert_rect(&s, [0.0, 847.0, 672.0, 80.0]);
        assert_rect(&s, [0.0, 943.0, 672.0, 40.0]);
        assert_eq!(text(&s, confirm::REASON_TICK).min, pos2(0.0, 999.0));
    }

    /// The list says what the mockup's formulas say, for the capture path's state.
    #[test]
    fn confirm_facts_follow_the_wizard() {
        let ws = confirm_ws();
        let mut page = confirm_page();
        let f = confirm::facts(&page, ws.state());
        assert_eq!(
            [
                f.source.as_str(),
                &f.destination,
                &f.items,
                &f.size,
                &f.methods,
                &f.package,
                &f.transfer,
                &f.backups,
                &f.conflicts,
                &f.dependencies,
            ],
            [
                "WORKSTATION-OLD",
                "WORKSTATION-NEW",
                "14 to migrate, 0 skipped",
                "173.0 GB",
                "5 reinstall + restore settings, 4 export / import configuration, 1 dump & \
                 restore data, 2 guided manual install, 2 copy files",
                "dev-workstation-2026-12, encrypted",
                "LAN, SHA-256 verified",
                "Before overwrite + restore point",
                "7 resolved (1 overwrite)",
                "4 approved to install, 0 skipped",
            ]
        );
        page.backup.restore = false;
        page.transfer.verify = false;
        let f = confirm::facts(&page, ws.state());
        assert_eq!(f.backups, "Before overwrite");
        assert_eq!(f.transfer, "LAN");
        // On real data nothing makes a restore point, and it is said before approval.
        let mut real = ws.state().clone();
        real.simulated = false;
        page.backup.restore = true;
        let said = confirm::facts(&page, &real).backups;
        assert_eq!(said, "Before overwrite, no restore point");
        page.backup.overwrite = false;
        let said = confirm::facts(&page, &real).backups;
        assert_eq!(said, "Off, no restore point");
        page.backup.overwrite = true;
        page.backup.restore = false;
        page.backup.overwrite = false;
        page.transfer.method = None;
        page.package.name.clear();
        let f = confirm::facts(&page, ws.state());
        assert_eq!(
            [f.backups.as_str(), &f.transfer, &f.package],
            ["Off", "—", "—, encrypted"]
        );
        let s = confirm_shapes(&mut page, ws.state(), PAGE);
        starting(&s, "I understand that items resolved");
        assert!(
            texts(&s)
                .iter()
                .any(|(t, _)| t.ends_with("with no backup."))
        );
        // A skipped item counts as skipped, its method as none; a method first seen
        // earlier in the list is named first.
        let mut ws = confirm_ws();
        ws.set_method("pg", Some(Method::Skip));
        let f = confirm::facts(&page, ws.state());
        assert_eq!(f.items, "13 to migrate, 1 skipped");
        ws.set_conflict("c1", ConflictResolution::Overwrite, Some("d4"));
        assert_eq!(
            confirm::facts(&page, ws.state()).conflicts,
            "0 resolved (0 overwrite)",
            "made for another destination"
        );
        assert!(!f.methods.contains("dump"), "{}", f.methods);
        let first = ws.state().items.iter().find(|i| i.selected).expect("one");
        let label = first.method.expect("set").label().to_lowercase();
        assert!(f.methods.contains(&format!(" {label}")));
        assert!(
            f.methods
                .split(", ")
                .next()
                .expect("first")
                .ends_with(&label),
            "{}",
            f.methods
        );
    }

    #[test]
    fn confirm_start_waits_for_the_approval() {
        let ctx = ctx();
        let ws = confirm_ws();
        let mut page = confirm_page();
        let click = |page: &mut MigrationPage, at: Pos2| {
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("confirm"), page, PAGE, e, ws.state()).1)
                .next()
        };
        let state = ws.state();
        assert_eq!(
            start_blocker(state, Some("d3")),
            None,
            "the capture path can start"
        );
        assert_eq!(confirm::reason(&page, state), (confirm::REASON_TICK, false));
        assert_eq!(click(&mut page, pos2(992.0, 312.0)), None, "disabled");
        for y in [599.0, 629.0, 659.0] {
            click(&mut page, pos2(25.0, y));
        }
        assert_eq!(page.confirm.ack, [true; 3]);
        assert_eq!(confirm::reason(&page, state), (confirm::REASON_TICK, false));
        page.confirm.typed = " workstation-new ".into();
        assert!(
            confirm::name_matches(&page, state),
            "case and spaces ignored"
        );
        assert_eq!(confirm::reason(&page, state), (confirm::REASON_READY, true));
        assert_eq!(
            click(&mut page, pos2(992.0, 312.0)),
            Some(Intent::Confirm(
                crate::ui::pages::Confirmation::StartMigration
            ))
        );
        let s = confirm_shapes(&mut page, state, PAGE);
        let light = crate::ui::theme::colors::LIGHT;
        assert_eq!(text_color(&s, confirm::NAME_MATCHES), light.text3);
        page.confirm.ack[1] = false;
        assert_eq!(confirm::reason(&page, state), (confirm::REASON_TICK, false));
        page.confirm.ack[1] = true;
        page.confirm.typed = "WORKSTATION".into();
        assert!(!confirm::approved(&page, state));
        let s = confirm_shapes(&mut page, state, PAGE);
        assert_eq!(text_color(&s, confirm::NAME_EXACT), light.err);
        page.confirm.typed.clear();
        let s = confirm_shapes(&mut page, state, PAGE);
        assert_eq!(
            text_color(&s, confirm::NAME_EXACT),
            light.text3,
            "nothing typed yet"
        );
        // What the user cannot fix here comes first, and Start stays disabled.
        page.confirm.typed = "WORKSTATION-NEW".into();
        let mut ws = confirm_ws();
        ws.set_conflict("c1", ConflictResolution::Merge, Some("d4"));
        assert_eq!(
            confirm::reason(&page, ws.state()),
            (StartBlocker::ConflictsUnresolved.reason(), false)
        );
        // Started, Final Confirmation cannot start it over, whatever route shows it.
        let mut ws = confirm_ws();
        ws.start_job("d1", "d3", "LAN").expect("starts");
        assert_eq!(
            confirm::reason(&page, ws.state()),
            (StartBlocker::AlreadyRunning.reason(), false)
        );
        assert_eq!(
            confirm::start_question(&page, confirm_ws().state()),
            "MigrateX will begin restoring 14 items to WORKSTATION-NEW (173.0 GB).\nYou can \
             pause, cancel or recover the job at any time. The source stays unchanged."
        );
    }

    /// Once the migration started the steps up to Final Confirmation lock, and Back on
    /// Migration Progress is disabled (`lockedAfter`, `noBack`).
    #[test]
    fn started_migration_locks_the_earlier_steps() {
        let ctx = ctx();
        let ws = confirm_ws();
        let mut page = confirm_page();
        assert!(!page.locked(3));
        assert_eq!(page.start(), Intent::Go(route("progress")));
        assert!(page.started);
        assert_eq!(page.max_step, PROGRESS);
        assert_eq!(STEPS[PROGRESS].key, "progress");
        for i in 0..PROGRESS {
            assert!(page.locked(i), "{i}");
        }
        assert!(!page.locked(PROGRESS));
        assert!(page.locked(PROGRESS + 1), "not reached yet");
        // The stepper's Items step does nothing now.
        let (out, _) = run_on(&ctx, route("progress"), &mut page, PAGE, vec![], ws.state());
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let items = text(&s, "Items").center();
        let got = press(items)
            .into_iter()
            .filter_map(|e| run_on(&ctx, route("progress"), &mut page, PAGE, e, ws.state()).1)
            .next();
        assert_eq!(got, None);
        // Back on Migration Progress would reopen Final Confirmation.
        assert_eq!(
            click_foot(&ctx, route("progress"), &mut page, pos2(60.0, 872.0)),
            None
        );
        page.started = false;
        assert_eq!(
            click_foot(&ctx, route("progress"), &mut page, pos2(60.0, 872.0)),
            Some(Intent::Go(route("confirm")))
        );
        page.reset();
        assert!(!page.started, "a new migration unlocks them");
    }

    fn verify_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        verify_shapes_on(&mut MigrationPage::default(), ws, width)
    }

    fn verify_shapes_on(page: &mut MigrationPage, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run_on(&ctx, route("verify"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("verify"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    const NO_ROWS_TEXT: &str = "No rows for this filter";

    /// `ws` with job `job` followed and its verification at `status` with `completed`.
    fn verifying(job: &str, status: RunStatus, completed: usize) -> WorkspaceState {
        let mut state = SimulatedWorkspace::new(1).state().clone();
        state.focus_job = job.into();
        state.verification = JobRun {
            job: job.into(),
            status,
            completed,
        };
        state
    }

    /// Edge at 1464 on Verification, MX-2041 followed: it runs, so Verify destination is
    /// disabled under a warning (`board_probe.py … 1464 --replace "page: 'dashboard',
    /// step: 'start'" "page: 'migration', step: 'verify'"`).
    #[test]
    fn verify_idle_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let s = verify_shapes(ws.state(), PAGE);
        let sub = starting(&s, "Post-migration checks on WORKSTATION-NEW");
        assert_near(
            &[sub.min.x, sub.min.y, sub.width()],
            &[0.0, 122.0, 669.34],
            0.05,
        );
        assert_rect_within(&s, [996.61, 86.0, 155.39, 32.0], 0.05);
        assert_rect(&s, [0.0, 160.0, 1152.0, 44.0]);
        assert_eq!(
            text(
                &s,
                "Job MX-2041 is running. Verification needs a finished job."
            )
            .min,
            pos2(41.0, 173.0)
        );
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 224.0, 276.0, 74.0]);
        }
        assert_eq!(text(&s, "Skipped / Unverified").min, pos2(889.0, 237.0));
        for rect in [
            [0.0, 318.0, 50.19, 26.0],
            [56.19, 318.0, 79.75, 26.0],
            [141.94, 318.0, 93.31, 26.0],
            [241.25, 318.0, 71.39, 26.0],
            [318.64, 318.0, 98.84, 26.0],
            [423.48, 318.0, 85.09, 26.0],
        ] {
            assert_rect_within(&s, rect, CHIP_DRIFT);
        }
        assert_rect_within(&s, [900.55, 328.0, 180.0, 6.0], 0.05);
        assert_near(
            &[text(&s, "Not started").min.x, text(&s, "Not started").min.y],
            &[1088.55, 323.0],
            0.05,
        );
        assert_rect(&s, [0.0, 364.0, 1152.0, 176.0]);
        assert_rect(&s, [556.0, 405.0, 40.0, 40.0]);
        let title = text(&s, "Not verified yet");
        assert_near(&[title.min.x, title.min.y], &[576.0, 453.0], 0.1);
    }

    /// Edge on MX-2039 verified: two Passed, two with warnings (the same probe, with
    /// `focusJob: 'MX-2039'` and the verify sim `{ st: 'done', n: 4 }`).
    #[test]
    fn verify_done_matches_edge() {
        let state = verifying("MX-2039", RunStatus::Done, 4);
        let s = verify_shapes(&state, PAGE);
        assert_rect_within(&s, [1031.64, 86.0, 120.36, 32.0], 0.05);
        for rect in [
            [0.0, 254.0, 50.31, 26.0],
            [56.31, 254.0, 79.36, 26.0],
            [141.67, 254.0, 92.92, 26.0],
            [240.59, 254.0, 71.39, 26.0],
            [317.98, 254.0, 98.84, 26.0],
            [422.83, 254.0, 85.09, 26.0],
        ] {
            assert_rect_within(&s, rect, CHIP_DRIFT);
        }
        assert_rect_within(&s, [853.0, 264.0, 180.0, 6.0], 0.05);
        assert_eq!(text(&s, "All 4 items checked").min, pos2(1041.0, 259.0));
        assert_rect(&s, [0.0, 300.0, 1152.0, 270.0]);
        for (label, x) in [
            ("Checks run", 210.48),
            ("Result", 570.95),
            ("Detail", 762.28),
        ] {
            assert_near(&[text(&s, label).min.x], &[x], 0.05);
        }
        for rect in [
            [570.95, 355.5, 73.86, 20.0],
            [570.95, 412.5, 73.86, 20.0],
            [570.95, 471.5, 157.45, 20.0],
            [570.95, 530.5, 157.45, 20.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        assert_rect(&s, [0.0, 590.0, 1152.0, 44.0]);
        assert_eq!(
            text(
                &s,
                "Verified with warnings. Unverified items need a manual check on the destination."
            )
            .min,
            pos2(41.0, 603.0)
        );
    }

    /// Edge on MX-2040 with three items, Skip, Reinstall (Node.js fails) and Guided:
    /// Skipped, Failed and Unverified, under an error callout.
    #[test]
    fn verify_failures_match_edge() {
        let mut state = verifying("MX-2040", RunStatus::Done, 3);
        let job = state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2040")
            .expect("job");
        job.items = vec![
            ("docs".into(), Method::Skip),
            ("node".into(), Method::Reinstall),
            ("git".into(), Method::Guided),
        ];
        let s = verify_shapes(&state, PAGE);
        assert_rect(&s, [0.0, 300.0, 1152.0, 217.0]);
        for rect in [
            [599.95, 355.5, 78.8, 20.0],
            [599.95, 414.5, 66.14, 20.0],
            [599.95, 475.5, 91.48, 20.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        assert_rect(&s, [0.0, 537.0, 1152.0, 44.0]);
        text(
            &s,
            "1 item failed verification. Open Results to retry it or review the report.",
        );
        assert_eq!(text(&s, "Failed").min.y, 173.0);
    }

    /// Edge while it runs, all four results in (`{ st: 'running' }`): the caption names
    /// the item being checked, and the bar is full.
    #[test]
    fn verify_running_matches_edge() {
        let state = verifying("MX-2039", RunStatus::Running, 4);
        let s = verify_shapes(&state, PAGE);
        assert_rect_within(&s, [845.47, 264.0, 180.0, 6.0], 0.05);
        let caption = text(&s, "Checking item 4 of 4");
        assert_near(&[caption.min.x, caption.width()], &[1033.47, 118.53], 0.05);
        assert_rect(&s, [0.0, 300.0, 1152.0, 270.0]);
        let half = verify_shapes(&verifying("MX-2039", RunStatus::Running, 2), PAGE);
        text(&half, "Checking item 3 of 4");
        assert_eq!(
            texts(&half)
                .iter()
                .filter(|t| t.0 == "Visual Studio Code")
                .count(),
            1
        );
        assert!(
            texts(&half)
                .iter()
                .all(|t| t.0 != "Python 3.12 + virtualenvs")
        );
    }

    /// Edge at pages 750 and 672: the bar and caption wrap under the chips, first the
    /// caption alone, then both; the table's columns share the width as they did.
    #[test]
    fn verify_wraps_like_edge() {
        let state = verifying("MX-2039", RunStatus::Done, 4);
        let s = verify_shapes(&state, 750.0);
        assert_rect_within(&s, [570.0, 312.0, 180.0, 6.0], 0.05);
        assert_eq!(text(&s, "All 4 items checked").min, pos2(0.0, 336.0));
        assert_rect(&s, [0.0, 372.0, 750.0, 398.0]);
        for (label, x) in [
            ("Checks run", 149.7),
            ("Result", 346.42),
            ("Detail", 527.88),
        ] {
            assert_near(&[text(&s, label).min.x], &[x], 0.05);
        }
        assert_rect(&s, [0.0, 208.0, 175.5, 74.0]);
        let s = verify_shapes(&state, 672.0);
        assert_rect_within(&s, [0.0, 341.0, 180.0, 6.0], 0.05);
        assert_eq!(text(&s, "All 4 items checked").min, pos2(188.0, 336.0));
        assert_rect(&s, [0.0, 372.0, 672.0, 398.0]);
        for (label, x) in [
            ("Checks run", 138.19),
            ("Result", 301.86),
            ("Detail", 483.31),
        ] {
            assert_near(&[text(&s, label).min.x], &[x], 0.05);
        }
        assert_rect(&s, [516.0, 208.0, 156.0, 74.0]);
    }

    /// The four stats' values, left to right (Passed, Passed with warnings, Failed,
    /// Skipped / Unverified), read off the 24px numbers.
    fn stat_values(shapes: &[Shape]) -> Vec<String> {
        let mut values: Vec<(f32, String)> = texts(shapes)
            .into_iter()
            .filter(|t| (t.1.min.y - 191.0).abs() < 0.5 && t.1.min.x < 1100.0 && t.0.len() < 4)
            .map(|t| (t.1.min.x, t.0.to_string()))
            .collect();
        values.sort_by(|a, b| a.0.total_cmp(&b.0));
        values.into_iter().map(|v| v.1).collect()
    }

    /// The outcome callout and the stats follow the results: an item that only needs a
    /// manual check (Guided) is Unverified and still earns the warning; skipped items
    /// count with it; nothing wrong says so; one failure outranks warnings.
    #[test]
    fn verify_outcome_follows_the_results() {
        let all_pass = verifying("MX-2040", RunStatus::Done, 1);
        let s = verify_shapes(&all_pass, PAGE);
        text(&s, "Everything checked passed.");
        assert_eq!(stat_values(&s), ["1", "0", "0", "0"]);
        // MX-2037: Office guided, Terminal exported.
        let s = verify_shapes(&verifying("MX-2037", RunStatus::Done, 2), PAGE);
        text(
            &s,
            "Verified with warnings. Unverified items need a manual check on the destination.",
        );
        assert_eq!(stat_values(&s), ["1", "0", "0", "1"]);
        text(&s, "Cannot be checked automatically");
        // Two failures read "2 item failed" as in the mockup.
        let mut two = verifying("MX-2040", RunStatus::Done, 2);
        two.jobs
            .iter_mut()
            .find(|j| j.id == "MX-2040")
            .expect("job")
            .items = vec![
            ("node".into(), Method::Reinstall),
            ("node".into(), Method::Reinstall),
        ];
        let s = verify_shapes(&two, PAGE);
        text(
            &s,
            "2 item failed verification. Open Results to retry it or review the report.",
        );
        assert_eq!(stat_values(&s), ["0", "0", "2", "0"]);
    }

    /// The bar fills with the share of results in, rounded: 1 of 3 is 33%, 2 of 3 is 67%.
    #[test]
    fn verify_bar_follows_the_results_in() {
        let three = |completed| {
            let mut state = verifying("MX-2039", RunStatus::Running, completed);
            let job = state
                .jobs
                .iter_mut()
                .find(|j| j.id == "MX-2039")
                .expect("job");
            job.items.truncate(3);
            verify_shapes(&state, PAGE)
        };
        let fill = |s: &[Shape]| {
            rects(s)
                .into_iter()
                .find(|r| {
                    (r.rect.height() - 4.0).abs() < 0.01
                        && r.rect.width() < 178.0
                        && r.rect.width() > 1.0
                })
                .map(|r| r.rect.width())
        };
        let s = three(1);
        assert_near(&[fill(&s).expect("a fill")], &[178.0 * 0.33], 0.01);
        text(&s, "Checking item 2 of 3");
        assert_near(&[fill(&three(2)).expect("a fill")], &[178.0 * 0.67], 0.01);
        assert_eq!(fill(&three(0)), None, "nothing in yet");
    }

    /// Verify destination starts the followed job's run once it is finished, Verify again
    /// restarts it, the chips filter the results, and Continue waits for the run.
    #[test]
    fn verify_buttons_filters_and_gate() {
        let ctx = ctx();
        let click = |page: &mut MigrationPage, ws: &WorkspaceState, prefix: &str| {
            run_on(&ctx, route("verify"), page, PAGE, vec![], ws);
            let (out, _) = run_on(&ctx, route("verify"), page, PAGE, vec![], ws);
            let s: Vec<_> = out.shapes.into_iter().map(|c| c.shape).collect();
            // The last text with this exact label: a chip comes after the stat of the same
            // name.
            let at = texts(&s)
                .into_iter()
                .rfind(|t| t.0 == prefix)
                .unwrap_or_else(|| panic!("no {prefix}"))
                .1
                .center();
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("verify"), page, PAGE, e, ws).1)
                .next()
        };
        let mut page = MigrationPage::default();
        let running = SimulatedWorkspace::new(1);
        assert_eq!(
            click(&mut page, running.state(), "Verify destination"),
            None,
            "MX-2041 still runs"
        );
        let idle = verifying("MX-2039", RunStatus::Idle, 0);
        assert_eq!(
            click(&mut page, &idle, "Verify destination"),
            Some(Intent::VerifyJob("MX-2039".into()))
        );
        let done = verifying("MX-2039", RunStatus::Done, 4);
        assert_eq!(
            click(&mut page, &done, "Verify again"),
            Some(Intent::VerifyJob("MX-2039".into()))
        );
        // The Warnings chip keeps the two items that warned, Failed none.
        let names = |page: &mut MigrationPage, ws: &WorkspaceState| {
            let s = verify_shapes_on(page, ws, PAGE);
            [
                "Visual Studio Code",
                "Python 3.12 + virtualenvs",
                NO_ROWS_TEXT,
            ]
            .map(|t| texts(&s).iter().any(|x| x.0 == t))
        };
        assert_eq!(names(&mut page, &done), [true, true, false]);
        click(&mut page, &done, "Warnings");
        assert_eq!(names(&mut page, &done), [false, true, false]);
        click(&mut page, &done, "Failed");
        assert_eq!(names(&mut page, &done), [false, false, true]);
        click(&mut page, &done, "All");
        assert_eq!(names(&mut page, &done), [true, true, false]);
        assert_eq!(verify::blocker(running.state()), Some(verify::GATE));
        assert_eq!(verify::blocker(&idle), Some(verify::GATE));
        assert_eq!(
            verify::blocker(&verifying("MX-2039", RunStatus::Running, 3)),
            Some(verify::GATE)
        );
        assert_eq!(verify::blocker(&done), None);
        let other = verifying("MX-2040", RunStatus::Done, 1);
        let mut other = other;
        other.focus_job = "MX-2039".into();
        assert_eq!(
            verify::blocker(&other),
            Some(verify::GATE),
            "another job's run"
        );
    }

    fn results_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let page = &mut MigrationPage::default();
        run_on(&ctx, route("results"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("results"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// `ws` following `job`.
    fn following(job: &str) -> WorkspaceState {
        let mut state = SimulatedWorkspace::new(1).state().clone();
        state.focus_job = job.into();
        state
    }

    /// MX-2040 as the mockup probes edit it: a skipped, a failed and a guided item.
    fn failing() -> WorkspaceState {
        let mut state = following("MX-2040");
        let job = state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2040")
            .expect("job");
        job.items = vec![
            ("docs".into(), Method::Skip),
            ("node".into(), Method::Reinstall),
            ("git".into(), Method::Guided),
        ];
        state
    }

    /// Edge at 1464 on Results, MX-2039 followed (`board_probe.py … 1464 --replace
    /// "page: 'dashboard', step: 'start'" "page: 'migration', step: 'results'" --replace
    /// "focusJob: 'MX-2041'" "focusJob: 'MX-2039'"`).
    #[test]
    fn results_warning_matches_edge() {
        let s = results_shapes(&following("MX-2039"), PAGE);
        let sub = starting(&s, "MX-2039");
        assert_near(
            &[sub.min.x, sub.min.y, sub.width()],
            &[0.0, 122.0, 564.38],
            0.05,
        );
        for rect in [
            [787.2, 86.0, 140.13, 32.0],
            [935.33, 86.0, 145.81, 32.0],
            [1089.14, 86.0, 62.86, 32.0],
            [0.0, 161.0, 1152.0, 44.0],
            [0.0, 225.0, 217.59, 74.0],
            [233.59, 225.0, 217.59, 74.0],
            [467.19, 225.0, 217.62, 74.0],
            [700.8, 225.0, 217.59, 74.0],
            [934.4, 225.0, 217.6, 74.0],
            [0.0, 319.0, 1152.0, 300.0],
            [458.08, 408.5, 94.64, 20.0],
            [458.08, 522.5, 178.23, 20.0],
            [0.0, 639.0, 568.0, 204.0],
            [584.0, 639.0, 568.0, 204.0],
            [17.0, 690.0, 24.0, 24.0],
            [17.0, 758.0, 24.0, 24.0],
            [601.0, 690.0, 534.0, 32.0],
            [601.0, 730.0, 534.0, 32.0],
            [601.0, 770.0, 534.0, 32.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        let note = starting(&s, "The job finished");
        assert_near(&[note.min.x, note.width()], &[41.0, 464.48], 0.05);
        // Each stat captions itself with an 8px dot, 6 before the label.
        let dots: Vec<_> = s
            .iter()
            .filter_map(|shape| match shape {
                Shape::Circle(c) if c.radius == 4.0 => Some((c.center.x, c.center.y, c.fill)),
                _ => None,
            })
            .collect();
        let tones = [Tone::Ok, Tone::Warn, Tone::Err, Tone::Neutral, Tone::Info];
        for (i, tone) in tones.into_iter().enumerate() {
            let x = 17.0 + 233.595 * i as f32;
            let expected = (x, 246.0, tone.solid(&crate::ui::theme::colors::LIGHT));
            assert!(
                dots.iter().any(|d| (d.0 - expected.0).abs() < 0.05
                    && d.1 == expected.1
                    && d.2 == expected.2),
                "dot {i}"
            );
        }
        let caption = text(&s, "Completed with warnings");
        assert_near(&[caption.min.x, caption.min.y], &[260.59, 238.0], 0.05);
        // Buttons keep their content at the left, 13px in: border and padding.
        let step = text(&s, "Roll back destination changes");
        assert_near(&[step.min.x, step.min.y], &[634.0, 698.0], 0.05);
        let cap = text(&s, "The source PC was never modified by this job.");
        assert_near(&[cap.min.x, cap.min.y], &[601.0, 810.0], 0.05);
    }

    /// Edge with a skipped, a failed and a guided item (`failing()`): the failed one
    /// carries Retry.
    #[test]
    fn results_failed_matches_edge() {
        let s = results_shapes(&failing(), PAGE);
        for rect in [
            [0.0, 319.0, 1152.0, 255.0],
            [412.28, 410.5, 78.8, 20.0],
            [412.28, 471.5, 66.14, 20.0],
            [412.28, 532.5, 178.23, 20.0],
            [1064.98, 468.0, 74.02, 28.0],
            [0.0, 594.0, 568.0, 204.0],
            [584.0, 594.0, 568.0, 204.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        text(&s, "Retry");
        assert_eq!(
            texts(&s).iter().filter(|t| t.0 == "Retry").count(),
            1,
            "only the failed row"
        );
    }

    /// The tiles count each way an item ended, and the badges wear that outcome's tone.
    #[test]
    fn results_count_and_colour_each_outcome() {
        use crate::ui::theme::colors::LIGHT;
        // Skipped, Failed and Guided (a warning): one each, and two unsupported.
        let s = results_shapes(&failing(), PAGE);
        let numbers: Vec<_> = (0..5)
            .map(|i| {
                let x = 13.0 + 233.595 * i as f32;
                texts(&s)
                    .into_iter()
                    .find(|t| (t.1.min.x - x).abs() < 0.1 && t.1.min.y == 256.0)
                    .unwrap_or_else(|| panic!("no number in tile {i}"))
                    .0
            })
            .collect();
        assert_eq!(numbers, ["0", "1", "1", "1", "2"]);
        for (at, tone) in [
            ([412.28, 410.5, 78.8, 20.0], Tone::Neutral),
            ([412.28, 471.5, 66.14, 20.0], Tone::Err),
            ([412.28, 532.5, 178.23, 20.0], Tone::Warn),
        ] {
            assert_eq!(fill_at(&s, at), tone.colors(&LIGHT).1, "{tone:?}");
        }
        let ok = results_shapes(&following("MX-2039"), PAGE);
        assert_eq!(
            fill_at(&ok, [458.08, 408.5, 94.64, 20.0]),
            Tone::Ok.colors(&LIGHT).1
        );
    }

    /// Edge after Retry (`retried: { node: true }`): the row reads Completed and the
    /// button is gone.
    #[test]
    fn results_retried_matches_edge() {
        let mut state = failing();
        state.retried.push(("MX-2040".into(), "node".into()));
        let s = results_shapes(&state, PAGE);
        for rect in [
            [0.0, 319.0, 1152.0, 247.0],
            [442.81, 408.5, 78.8, 20.0],
            [442.81, 465.5, 94.66, 20.0],
            [442.81, 524.5, 178.25, 20.0],
            [0.0, 586.0, 568.0, 204.0],
            [584.0, 586.0, 568.0, 204.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        text(&s, "Succeeded on retry using the local package cache.");
        assert!(texts(&s).iter().all(|t| t.0 != "Retry"));
        // Another job's retry of the same item does not count.
        let mut other = failing();
        other.retried.push(("MX-2039".into(), "node".into()));
        assert!(
            texts(&results_shapes(&other, PAGE))
                .iter()
                .any(|t| t.0 == "Retry")
        );
    }

    /// Edge at 984 (672 page): the header buttons wrap, the table scrolls to fit and the
    /// bottom cards stack their lines.
    #[test]
    fn results_wraps_like_edge() {
        let s = results_shapes(&following("MX-2039"), 672.0);
        for rect in [
            [0.0, 157.0, 140.13, 32.0],
            [148.13, 157.0, 145.81, 32.0],
            [301.94, 157.0, 62.86, 32.0],
            [0.0, 209.0, 672.0, 44.0],
            [0.0, 473.0, 672.0, 460.0],
            [262.83, 580.5, 94.64, 20.0],
            [262.83, 774.5, 178.23, 20.0],
            [0.0, 953.0, 328.0, 216.0],
            [344.0, 953.0, 328.0, 216.0],
            [361.0, 1004.0, 294.0, 32.0],
            [361.0, 1044.0, 294.0, 32.0],
            [361.0, 1084.0, 294.0, 32.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        let cap = text(&s, "The source PC was never modified by this job.");
        assert_near(&[cap.min.x, cap.min.y], &[361.0, 1124.0], 0.05);
    }

    /// The callout and subtitle follow the job's status, whatever its items.
    #[test]
    fn results_callout_follows_the_status() {
        for (job, label, note) in [
            (
                "MX-2040",
                "Completed",
                "Everything finished and was verified.",
            ),
            (
                "MX-2036",
                "Failed",
                "The job could not complete. Nothing was lost on the source. Review the items below and retry.",
            ),
            ("MX-2035", "Cancelled", "The job was cancelled."),
            (
                "MX-2038",
                "Interrupted",
                "The job is not finished. Open Recovery to resume it.",
            ),
            ("MX-2042", "Queued", "The job has not started."),
            ("MX-2041", "Running", "The job is still running."),
        ] {
            let s = results_shapes(&following(job), PAGE);
            let sub = starting(&s, job);
            assert!(
                texts(&s)
                    .iter()
                    .any(|t| t.0.starts_with(job) && t.0.ends_with(label)),
                "{job} subtitle"
            );
            let _ = sub;
            text(&s, note);
        }
    }

    /// Copy summary, Open in Reports, Finish, Retry and Next steps each raise their
    /// intent; Copy summary also puts the summary on the clipboard.
    #[test]
    fn results_buttons_raise_their_intents() {
        let ctx = ctx();
        let click = |state: &WorkspaceState, label: &str| {
            let page = &mut MigrationPage::default();
            run_on(&ctx, route("results"), page, PAGE, vec![], state);
            let (out, _) = run_on(&ctx, route("results"), page, PAGE, vec![], state);
            let s: Vec<_> = out.shapes.into_iter().map(|c| c.shape).collect();
            let at = text(&s, label).center();
            let mut hit = None;
            for events in press(at) {
                let (out, intent) = run_on(&ctx, route("results"), page, PAGE, events, state);
                if intent.is_some() {
                    hit = Some((out, intent));
                }
            }
            hit.unwrap_or_else(|| panic!("{label} raised nothing"))
        };
        let warned = following("MX-2039");
        let (out, intent) = click(&warned, "Copy summary");
        assert_eq!(intent, Some(Intent::Inform(COPIED)));
        assert!(out.platform_output.commands.contains(&OutputCommand::CopyText(
            "MX-2039 Laptop baseline to WORKSTATION-NEW: 2 completed, 2 with warnings, 0 failed, 0 skipped, 2 unsupported. (Simulated)"
                .into()
        )));
        assert_eq!(
            click(&warned, "Open in Reports").1,
            Some(Intent::Go(Route::page(Page::Reports)))
        );
        assert_eq!(
            click(&warned, "Finish").1,
            Some(Intent::Go(Route::page(Page::Dashboard)))
        );
        assert_eq!(
            click(&warned, "Roll back destination changes").1,
            Some(Intent::Confirm(crate::ui::pages::Confirmation::RollBack))
        );
        assert_eq!(
            click(&warned, "Start another migration").1,
            Some(Intent::NewMigration)
        );
        assert_eq!(
            click(&warned, "Open Job Center").1,
            Some(Intent::Go(Route::page(Page::Jobs)))
        );
        assert_eq!(
            click(&failing(), "Retry").1,
            Some(Intent::RetryItem {
                job: "MX-2040".into(),
                item: "node".into()
            })
        );
    }

    fn recovery_shapes(ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        let page = &mut MigrationPage::default();
        run_on(&ctx, route("recovery"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("recovery"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge at 1464 on Recovery, MX-2041 followed: it runs, so the page shows the first
    /// recoverable job, MX-2038, its checkpoint not validated (`board_probe.py … 1464
    /// --replace "page: 'dashboard', step: 'start'" "page: 'migration', step:
    /// 'recovery'"`).
    #[test]
    fn recovery_matches_edge_at_1152() {
        let ws = SimulatedWorkspace::new(1);
        let s = recovery_shapes(ws.state(), PAGE);
        let sub = starting(&s, "Interrupted or failed jobs are recoverable");
        assert_near(
            &[sub.min.x, sub.min.y, sub.width()],
            &[0.0, 36.0, 763.22],
            0.05,
        );
        assert_eq!(text(&s, "Recoverable jobs").min, pos2(0.0, 79.0));
        assert_rect_within(&s, [105.53, 74.0, 175.72, 26.0], 0.05);
        assert_rect_within(&s, [287.25, 74.0, 145.8, 26.0], 0.05);
        let id = text(&s, "MX-2038");
        assert_near(
            &[id.min.x, id.min.y, id.width()],
            &[116.53, 79.0, 50.41],
            0.05,
        );
        assert_rect(&s, [0.0, 120.0, 1152.0, 64.0]);
        assert_eq!(
            text(&s, "MX-2038 · Studio PC config restore").min,
            pos2(41.0, 133.0)
        );
        let reason = "Destination connection lost at 61% (cable unplugged). Source data was not \
                      modified.";
        assert_eq!(text(&s, reason).min, pos2(41.0, 153.0));
        assert_rect(&s, [0.0, 204.0, 816.0, 416.0]);
        assert_rect(&s, [0.0, 636.0, 816.0, 195.0]);
        assert_rect(&s, [832.0, 204.0, 320.0, 204.0]);
        assert_rect(&s, [832.0, 424.0, 320.0, 204.0]);
        assert_rect_within(&s, [707.05, 219.0, 91.95, 20.0], 0.05);
        for (i, title) in [
            "Manifest and checkpoint index",
            "Hash of the last written chunk",
            "Partial files on the destination",
            "Destination reachable and agent version",
            "Free space for the remaining items",
        ]
        .into_iter()
        .enumerate()
        {
            let y = 265.0 + 59.0 * i as f32;
            assert_rect(&s, [17.0, y, 28.0, 28.0]);
            assert_eq!(text(&s, title).min, pos2(57.0, y), "{title}");
        }
        // `<b>` renders the 600 face: Edge draws the first title 192.78 wide.
        let first = text(&s, "Manifest and checkpoint index").width();
        assert_near(&[first], &[192.78], 0.3);
        assert_eq!(text(&s, "Not checked yet").min, pos2(57.0, 285.0));
        assert_rect_within(&s, [17.0, 577.0, 212.84, 32.0], 0.05);
        for (i, (name, caption, width)) in [
            ("Visual Studio Code", "Complete", 54.53),
            ("Rust toolchain (rustup)", "Complete", 54.53),
            (r"Projects (D:\Dev)", "Partial (50%)", 74.19),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 679.0 + 45.0 * i as f32;
            assert_rect(&s, [17.0, y + 9.0, 26.0, 26.0]);
            assert_eq!(text(&s, name).min, pos2(55.0, y + 12.0), "{name}");
            let c = texts(&s)
                .into_iter()
                .filter(|t| t.0 == caption)
                .nth(usize::from(i == 1))
                .expect("caption")
                .1;
            assert_near(
                &[c.max.x, c.min.y, c.width()],
                &[799.0, y + 14.0, width],
                0.05,
            );
        }
        for (i, title) in ["cp-4 at 20%", "cp-8 at 40%", "cp-12 at 60%"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(text(&s, title).min, pos2(885.0, 255.0 + 50.0 * i as f32));
        }
        assert_eq!(
            text(&s, "Latest checkpoint. Used for recovery.").min,
            pos2(885.0, 375.0)
        );
        for y in [475.0, 515.0, 555.0] {
            assert_rect(&s, [849.0, y, 286.0, 32.0]);
        }
        assert_eq!(
            text(&s, "Resume unlocks after the checkpoint is validated.").min,
            pos2(849.0, 595.0)
        );
    }

    /// Edge with `sims.rec` running (`rec: 999` keeps it there) and done: the footer
    /// holds nothing, then the verdict; the hint wraps to two lines.
    #[test]
    fn recovery_validation_matches_edge() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.validate_checkpoint("MX-2038");
        ws.advance(2);
        let s = recovery_shapes(ws.state(), PAGE);
        assert_rect(&s, [0.0, 204.0, 816.0, 384.0]);
        assert_rect(&s, [0.0, 604.0, 816.0, 195.0]);
        assert_rect(&s, [832.0, 424.0, 320.0, 204.0]);
        assert_rect_within(&s, [726.27, 219.0, 72.73, 20.0], 0.05);
        assert_eq!(text(&s, "Checking…").min, pos2(57.0, 403.0));
        ws.advance(3);
        let s = recovery_shapes(ws.state(), PAGE);
        assert_rect(&s, [0.0, 204.0, 816.0, 402.0]);
        assert_rect(&s, [0.0, 622.0, 816.0, 195.0]);
        assert_rect(&s, [832.0, 424.0, 320.0, 220.0]);
        assert_rect_within(&s, [754.84, 219.0, 44.16, 20.0], 0.05);
        let verdict = text(&s, "Checkpoint is consistent. It is safe to resume.");
        assert_near(
            &[verdict.min.x, verdict.min.y, verdict.width()],
            &[17.0, 577.0, 278.48],
            0.05,
        );
        let hint = starting(&s, "Resuming continues");
        assert_near(
            &[hint.min.x, hint.min.y, hint.height()],
            &[849.0, 595.0, 32.0],
            0.05,
        );
    }

    /// Edge at 984 with MX-2041 interrupted at 43% (cp 40) and MX-2042 at 33% (cp 30):
    /// four chips do not fit beside the caption, so `.chips` wraps under it, 8px below,
    /// and its last chip wraps 6px below.
    #[test]
    fn recovery_chips_wrap_at_672() {
        let mut state = SimulatedWorkspace::new(1).state().clone();
        for (id, pct, cp) in [("MX-2041", 43.0, 40), ("MX-2042", 33.0, 30)] {
            let job = state.jobs.iter_mut().find(|j| j.id == id).expect(id);
            (job.status, job.pct, job.checkpoint) = (JobStatus::Interrupted, pct, cp);
        }
        let s = recovery_shapes(&state, 672.0);
        assert_eq!(text(&s, "Recoverable jobs").min, pos2(0.0, 92.0));
        for rect in [
            [0.0, 116.0, 178.81, 26.0],
            [184.81, 116.0, 178.44, 26.0],
            [369.25, 116.0, 175.72, 26.0],
            [0.0, 148.0, 145.8, 26.0],
        ] {
            assert_rect_within(&s, rect, 0.05);
        }
        assert_rect(&s, [0.0, 194.0, 672.0, 64.0]);
        // Four chips and the caption need 802.3px: a 6px gap between chips fits at 805,
        // 8px would not.
        let s = recovery_shapes(&state, 805.0);
        assert_eq!(text(&s, "Recoverable jobs").min, pos2(0.0, 79.0));
        assert_rect_within(&s, [105.53, 74.0, 178.81, 26.0], 0.05);
    }

    /// Edge with MX-2036's checkpoint at 10%: listed, but with no row on the 20% grid,
    /// so the Checkpoints card is empty and the buttons say cp-2.
    #[test]
    fn recovery_shows_a_checkpoint_off_the_grid() {
        let mut state = SimulatedWorkspace::new(1).state().clone();
        state.focus_job = "MX-2036".into();
        let job = state
            .jobs
            .iter_mut()
            .find(|j| j.id == "MX-2036")
            .expect("MX-2036");
        job.checkpoint = 10;
        let s = recovery_shapes(&state, PAGE);
        assert_rect(&s, [832.0, 204.0, 320.0, 68.0]);
        assert_rect(&s, [832.0, 288.0, 320.0, 204.0]);
        assert_rect_within(&s, [17.0, 577.0, 207.45, 32.0], 0.05);
        assert_rect(&s, [849.0, 339.0, 286.0, 32.0]);
        assert_eq!(starting(&s, "Resume unlocks").min, pos2(849.0, 459.0));
    }

    /// Edge following MX-2036, failed at 22% with cp 20; with neither job recoverable,
    /// the empty state; at 672, the aside under the main column.
    #[test]
    fn recovery_states_match_edge() {
        let mut ws = SimulatedWorkspace::new(1);
        ws.focus_job("MX-2036");
        let s = recovery_shapes(ws.state(), PAGE);
        assert_rect(&s, [0.0, 636.0, 816.0, 105.0]);
        assert_rect(&s, [832.0, 204.0, 320.0, 104.0]);
        assert_rect(&s, [832.0, 324.0, 320.0, 204.0]);
        assert_rect_within(&s, [17.0, 577.0, 207.97, 32.0], 0.05);
        assert_eq!(text(&s, "cp-4 at 20%").min, pos2(885.0, 255.0));
        let partial = starting(&s, "Partial (");
        assert_near(&[partial.max.x, partial.width()], &[799.0, 74.14], 0.05);

        let s = recovery_shapes(SimulatedWorkspace::new(1).state(), 672.0);
        let sub = starting(&s, "Interrupted or failed jobs are recoverable");
        assert_near(&[sub.min.y, sub.height()], &[36.0, 36.0], 0.05);
        assert_rect_within(&s, [105.53, 92.0, 175.72, 26.0], 0.05);
        assert_rect(&s, [0.0, 138.0, 672.0, 64.0]);
        assert_rect(&s, [0.0, 222.0, 672.0, 416.0]);
        assert_rect(&s, [0.0, 654.0, 672.0, 195.0]);
        assert_rect(&s, [0.0, 865.0, 672.0, 204.0]);
        assert_rect(&s, [0.0, 1085.0, 672.0, 204.0]);
        assert_eq!(text(&s, "cp-12 at 60%").min, pos2(53.0, 1016.0));
        assert_rect(&s, [17.0, 1216.0, 638.0, 32.0]);

        ws.cancel_job("MX-2038");
        ws.cancel_job("MX-2036");
        let s = recovery_shapes(ws.state(), PAGE);
        assert_rect(&s, [0.0, 74.0, 1152.0, 176.0]);
        assert_rect(&s, [556.0, 115.0, 40.0, 40.0]);
        // Centered lines are painted from their center: Edge centers both on 576.
        let title = text(&s, "Nothing to recover");
        assert_near(&[title.min.x, title.min.y], &[576.0, 163.0], 0.25);
        let empty = starting(&s, "No job is interrupted or failed");
        assert_near(&[empty.min.x, empty.min.y], &[576.0, 191.0], 0.25);
    }

    /// The fixture following MX-2038, interrupted at 61%: nothing on the page moves.
    fn progress_ws() -> SimulatedWorkspace {
        let mut ws = SimulatedWorkspace::new(1);
        ws.focus_job("MX-2038");
        ws
    }

    fn progress_shapes(page: &mut MigrationPage, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run_on(&ctx, route("progress"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("progress"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge at 1464 on Migration Progress following MX-2038: the interrupted note with
    /// Open Recovery, the job card's figures in four `auto-fit` columns and the speed
    /// group stretched across its own, three item rows 51 apart, the log at its 180
    /// limit, and one other job.
    #[test]
    fn progress_matches_edge_at_1152() {
        let ws = progress_ws();
        let s = progress_shapes(&mut MigrationPage::default(), ws.state(), PAGE);
        let subtitle = starting(&s, "MX-2038 · Studio PC config restore · Direct PC-to-PC");
        assert_near(
            &[subtitle.min.y, subtitle.width(), subtitle.height()],
            &[122.0, 322.23, 19.0],
            0.05,
        );
        assert_rect(&s, [0.0, 161.0, 1152.0, 78.0]);
        assert_rect_within(&s, [41.0, 198.0, 117.48, 28.0], 0.05);
        assert_rect(&s, [0.0, 259.0, 1152.0, 174.0]);
        assert_rect_within(&s, [17.0, 276.0, 96.02, 20.0], 0.05);
        let stage = text(&s, r"Stopped during Projects (D:\Dev)");
        assert_near(&[stage.min.x, stage.min.y], &[125.02, 276.0], 0.05);
        let pct = text(&s, "61%");
        assert_near(&[pct.max.x, pct.min.y], &[1135.0, 276.0], 0.05);
        assert_rect(&s, [17.0, 310.0, 1118.0, 10.0]);
        for (label, x) in [
            ("Elapsed", 17.0),
            ("Throughput (simulated)", 300.5),
            ("Last checkpoint", 584.0),
            ("Simulation speed", 867.5),
        ] {
            assert_eq!(text(&s, label).min, pos2(x, 334.0), "{label}");
        }
        assert_eq!(text(&s, "33:00").min, pos2(17.0, 350.0));
        assert_eq!(text(&s, "—").min, pos2(300.5, 350.0));
        assert_eq!(text(&s, "60% · cp-12").min, pos2(584.0, 350.0));
        assert_rect(&s, [867.5, 354.0, 267.5, 32.0]);
        assert_rect_within(&s, [870.5, 357.0, 33.0, 26.0], 0.05);
        assert_eq!(text(&s, progress::NO_ESTIMATE).min, pos2(17.0, 400.0));
        assert_rect(&s, [0.0, 453.0, 816.0, 213.0]);
        assert_rect(&s, [832.0, 453.0, 320.0, 248.0]);
        assert_rect(&s, [832.0, 717.0, 320.0, 100.0]);
        let done = text(&s, "2 of 3 done");
        assert_near(&[done.max.x, done.min.y], &[799.0, 470.0], 0.05);
        for (name, y, width) in [
            ("Visual Studio Code", 506.0, 119.11),
            ("Rust toolchain (rustup)", 557.0, 143.41),
            (r"Projects (D:\Dev)", 608.0, 107.38),
        ] {
            let r = text(&s, name);
            assert_near(&[r.min.x, r.min.y, r.width()], &[57.0, y, width], 0.05);
            assert_rect(&s, [17.0, y + 1.0, 28.0, 28.0]);
            assert_rect(&s, [57.0, y + 24.0, 742.0, 6.0]);
        }
        let method = starting(&s, "Reinstall + restore settings · 412");
        assert_near(&[method.min.x, method.min.y], &[184.11, 508.0], 0.05);
        let last = text(&s, "50% · Interrupted");
        assert_near(
            &[last.min.x, last.max.x, last.min.y],
            &[698.81, 799.0, 610.0],
            0.05,
        );
        assert_rect(&s, [849.0, 504.0, 286.0, 180.0]);
        assert_rect(&s, [849.0, 768.0, 286.0, 32.0]);
        assert_eq!(text(&s, "MX-2041").min.x, 876.0);
        assert_near(&[text(&s, "Running · 43%").max.x], &[1122.0], 0.05);
    }

    /// Edge at 984: the note wraps to two lines, three figures to a row with the speed
    /// group alone under them, and the aside under the Items card, its log unwrapped.
    #[test]
    fn progress_matches_edge_at_672() {
        let ws = progress_ws();
        let s = progress_shapes(&mut MigrationPage::default(), ws.state(), 672.0);
        assert_rect(&s, [0.0, 161.0, 672.0, 96.0]);
        assert_rect_within(&s, [41.0, 216.0, 117.48, 28.0], 0.05);
        assert_rect(&s, [0.0, 277.0, 672.0, 226.0]);
        assert_rect(&s, [17.0, 328.0, 638.0, 10.0]);
        for (label, x, y) in [
            ("Elapsed", 17.0, 352.0),
            ("Throughput (simulated)", 235.0, 352.0),
            ("Last checkpoint", 453.0, 352.0),
            ("Simulation speed", 17.0, 404.0),
        ] {
            assert_eq!(text(&s, label).min, pos2(x, y), "{label}");
        }
        assert_rect(&s, [17.0, 424.0, 202.0, 32.0]);
        assert_eq!(text(&s, progress::NO_ESTIMATE).min, pos2(17.0, 470.0));
        assert_rect(&s, [0.0, 523.0, 672.0, 213.0]);
        for y in [600.0, 651.0, 702.0] {
            assert_rect(&s, [57.0, y, 598.0, 6.0]);
        }
        assert_rect(&s, [0.0, 752.0, 672.0, 178.0]);
        assert_rect(&s, [17.0, 803.0, 638.0, 110.0]);
        assert_rect(&s, [0.0, 946.0, 672.0, 100.0]);
        assert_rect(&s, [17.0, 997.0, 638.0, 32.0]);
    }

    /// Edge at 996: a 650px body still holds four 150px figures (`minmax(150px,1fr)`).
    #[test]
    fn progress_figures_fit_four_at_684() {
        let ws = progress_ws();
        let s = progress_shapes(&mut MigrationPage::default(), ws.state(), 684.0);
        for (label, x) in [
            ("Elapsed", 17.0),
            ("Throughput (simulated)", 183.5),
            ("Last checkpoint", 350.0),
            ("Simulation speed", 516.5),
        ] {
            assert_eq!(text(&s, label).min, pos2(x, 352.0), "{label}");
        }
        assert_rect(&s, [516.5, 372.0, 150.5, 32.0]);
    }

    /// MX-2041 at the fixture's start: 43% into PostgreSQL, 21:00 in, checkpoint cp-8.
    #[test]
    fn progress_texts_follow_the_job() {
        let ws = SimulatedWorkspace::new(1);
        let state = ws.state();
        let job = progress::focused(state).expect("job");
        assert_eq!(job.id, "MX-2041");
        let items = job_items(state, job);
        assert_eq!(progress::stage(job, &items), "Restoring PostgreSQL 16");
        assert_eq!(
            progress::log_lines(job, &items),
            [
                "✓ Visual Studio Code restored and hashed.",
                "✓ Git for Windows restored and hashed.",
                "✓ Docker Desktop restored and hashed.",
                "→ PostgreSQL 16: dump & restore data (53%)",
                "· checkpoint cp-8 written at 40%",
                "· source device is read-only; no changes sent to it",
            ]
        );
        assert_eq!(progress::elapsed(job.elapsed), "21:00");
        assert_eq!(progress::elapsed(65), "1:05");
        assert_eq!(progress::rate(job, 0), "55 MB/s");
        assert_eq!(progress::rate(job, 7), "56 MB/s", "55 + 49 % 48");
        assert!(progress::note(job).is_none(), "running: no note");
        let at = |status, pct: f32| JobSummary {
            status,
            pct,
            ..job.clone()
        };
        let stage = |j: &JobSummary| progress::stage(j, &job_items(state, j));
        assert_eq!(
            stage(&at(JobStatus::Paused, 43.0)),
            "Paused during PostgreSQL 16"
        );
        assert_eq!(stage(&at(JobStatus::Cancelled, 43.0)), "Cancelled by you");
        assert_eq!(stage(&at(JobStatus::Queued, 0.0)), "Waiting in the queue");
        assert_eq!(stage(&at(JobStatus::Running, 0.0)), "Preparing");
        assert_eq!(
            stage(&at(JobStatus::Completed, 100.0)),
            "All items processed"
        );
        assert_eq!(stage(&at(JobStatus::Failed, 43.0)), "All items processed");
        assert_eq!(progress::rate(&at(JobStatus::Paused, 43.0), 0), "—");
        let note =
            |j: &JobSummary| progress::note(j).map(|n| (n.tone, n.text, n.button.map(|b| b.0)));
        assert_eq!(
            note(&at(JobStatus::Paused, 43.0)),
            Some((
                Tone::Warn,
                "Paused. Checkpoint cp-8 is saved. Resume to continue from here.".to_owned(),
                None
            ))
        );
        assert_eq!(
            note(&at(JobStatus::Completed, 100.0)).map(|n| (n.0, n.2)),
            Some((Tone::Ok, Some("Continue to Verification")))
        );
        assert_eq!(
            note(&at(JobStatus::CompletedWithWarnings, 100.0)).map(|n| n.0),
            Some(Tone::Warn)
        );
        assert_eq!(
            note(&at(JobStatus::Failed, 43.0)).map(|n| n.1),
            Some("Every item failed. Review the report and retry.".to_owned())
        );
        assert_eq!(
            note(&at(JobStatus::Cancelled, 43.0)),
            Some((
                Tone::Info,
                "The job was cancelled. Data already written to the destination is kept; \
                 the source was never changed."
                    .to_owned(),
                None
            ))
        );
        let mx2038 = state
            .jobs
            .iter()
            .find(|j| j.id == "MX-2038")
            .expect("MX-2038");
        assert_eq!(
            note(mx2038),
            Some((
                Tone::Warn,
                "Destination connection lost at 61% (cable unplugged). This is not a \
                 completed migration. Validate the checkpoint before resuming."
                    .to_owned(),
                Some("Open Recovery")
            ))
        );
        let others: Vec<&str> = progress::others(state, "MX-2041")
            .iter()
            .map(|j| j.id.as_str())
            .collect();
        assert_eq!(others, ["MX-2038"], "running, paused or interrupted only");
        // A focus naming no job falls back to the first (`|| st.jobs[0]`).
        let mut unknown = state.clone();
        unknown.focus_job = String::new();
        assert_eq!(
            progress::focused(&unknown).map(|j| j.id.as_str()),
            Some("MX-2041")
        );
    }

    /// The header's actions follow the job's status; the note, the other jobs and the
    /// speed ask the shell.
    /// Recovery's controls act on the job it shows: a chip shows another, Validate
    /// runs the checks, Resume waits for them, Restart only says so, Discard asks.
    #[test]
    fn recovery_actions_follow_the_job() {
        let ctx = ctx();
        let mut ws = SimulatedWorkspace::new(1);
        let mut page = MigrationPage::default();
        let click = |page: &mut MigrationPage, ws: &SimulatedWorkspace, prefix: &str| {
            run_on(&ctx, route("recovery"), page, PAGE, vec![], ws.state());
            let (out, _) = run_on(&ctx, route("recovery"), page, PAGE, vec![], ws.state());
            let s: Vec<_> = out.shapes.into_iter().map(|c| c.shape).collect();
            let at = starting(&s, prefix).center();
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("recovery"), page, PAGE, e, ws.state()).1)
                .next()
        };
        let job = || "MX-2038".to_owned();
        assert_eq!(
            click(&mut page, &ws, "MX-2036"),
            Some(Intent::PickRecovery("MX-2036".into()))
        );
        assert_eq!(
            click(&mut page, &ws, "MX-2038"),
            Some(Intent::PickRecovery(job()))
        );
        assert_eq!(
            click(&mut page, &ws, "Validate checkpoint"),
            Some(Intent::ValidateCheckpoint(job()))
        );
        assert_eq!(click(&mut page, &ws, "Resume from"), None, "not validated");
        assert_eq!(
            click(&mut page, &ws, "Restart the interrupted item"),
            Some(Intent::Inform(recovery::RESTART))
        );
        assert_eq!(
            click(&mut page, &ws, "Discard partial data"),
            Some(Intent::Confirm(crate::ui::pages::Confirmation::DiscardJob(
                job()
            )))
        );
        ws.validate_checkpoint("MX-2038");
        ws.advance(5);
        assert_eq!(
            click(&mut page, &ws, "Resume from"),
            Some(Intent::ResumeFrom(job()))
        );
        // Validated for MX-2038, Resume stays locked on MX-2036.
        ws.focus_job("MX-2036");
        assert_eq!(click(&mut page, &ws, "Resume from"), None);
        assert_eq!(
            click(&mut page, &ws, "Validate checkpoint"),
            Some(Intent::ValidateCheckpoint("MX-2036".into()))
        );
    }

    #[test]
    fn progress_actions_follow_the_job() {
        let ctx = ctx();
        let mut ws = SimulatedWorkspace::new(1);
        let mut page = MigrationPage::default();
        let shapes = |page: &mut MigrationPage, ws: &SimulatedWorkspace| {
            run_on(&ctx, route("progress"), page, PAGE, vec![], ws.state());
            let (out, _) = run_on(&ctx, route("progress"), page, PAGE, vec![], ws.state());
            out.shapes.into_iter().map(|c| c.shape).collect::<Vec<_>>()
        };
        let click = |page: &mut MigrationPage, ws: &SimulatedWorkspace, label: &str| {
            let s = shapes(page, ws);
            let at = text(&s, label).center();
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("progress"), page, PAGE, e, ws.state()).1)
                .next()
        };
        let job = |paused| Intent::SetPaused {
            job: "MX-2041".into(),
            paused,
        };
        assert_eq!(click(&mut page, &ws, "Pause"), Some(job(true)));
        assert_eq!(
            click(&mut page, &ws, "Simulate interruption"),
            Some(Intent::InterruptJob("MX-2041".into()))
        );
        assert_eq!(
            click(&mut page, &ws, "Cancel job"),
            Some(Intent::Confirm(crate::ui::pages::Confirmation::CancelJob))
        );
        assert_eq!(click(&mut page, &ws, "4×"), Some(Intent::SetSpeed(4)));
        assert_eq!(click(&mut page, &ws, "1×"), None, "already 1×");
        assert_eq!(
            click(&mut page, &ws, "MX-2038"),
            Some(Intent::FocusJob("MX-2038".into()))
        );
        let s = shapes(&mut page, &ws);
        assert!(texts(&s).iter().all(|(t, _)| t != "Resume"));
        ws.set_paused("MX-2041", true).expect("paused");
        ws.set_speed(4);
        let s = shapes(&mut page, &ws);
        for gone in ["Pause", "Simulate interruption"] {
            assert!(texts(&s).iter().all(|(t, _)| t != gone), "{gone}");
        }
        assert_eq!(click(&mut page, &ws, "Resume"), Some(job(false)));
        assert_eq!(click(&mut page, &ws, "1×"), Some(Intent::SetSpeed(1)));
        text(&s, "Cancel job");
        ws.focus_job("MX-2038");
        let s = shapes(&mut page, &ws);
        for gone in ["Resume", "Cancel job"] {
            assert!(texts(&s).iter().all(|(t, _)| t != gone), "{gone}");
        }
        assert_eq!(
            click(&mut page, &ws, "Open Recovery"),
            Some(Intent::Go(route("recovery")))
        );
        ws.focus_job("MX-2040");
        assert_eq!(page.max_step, PROGRESS, "visited");
        assert_eq!(
            click(&mut page, &ws, "Continue to Verification"),
            Some(Intent::Go(route("verify")))
        );
        assert_eq!(page.max_step, PROGRESS + 1, "Verification is reached");
        // Nothing else to follow: MX-2041 paused and MX-2038 interrupted remain.
        let s = shapes(&mut page, &ws);
        text(&s, "MX-2041");
        text(&s, "MX-2038");
        ws.cancel_job("MX-2041").expect("cancelled");
        ws.focus_job("MX-2038");
        let s = shapes(&mut page, &ws);
        text(&s, progress::NO_OTHERS);
    }

    fn conflicts_shapes(page: &mut MigrationPage, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run_on(&ctx, route("conflicts"), page, width, vec![], ws);
        let (out, _) = run_on(&ctx, route("conflicts"), page, width, vec![], ws);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge at 1464 on Conflict Resolution, seeded as `conflicts_ws` (Visual Studio
    /// Code's set to Overwrite): Choose the safest under the wrapped subtitle; four 88px
    /// stats, the Resolved bar 6 under its number; a card per conflict, its rows in a
    /// collapsed-border table and its resolutions in `minmax(260px,1fr)` columns.
    #[test]
    fn conflicts_match_edge_at_1152() {
        let ws = conflicts_ws();
        let s = conflicts_shapes(&mut approved(), ws.state(), PAGE);
        assert_rect_within(&s, [0.0, 156.0, 294.84, 32.0], 0.01);
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 208.0, 276.0, 88.0]);
        }
        assert_rect(&s, [305.0, 277.0, 250.0, 6.0]);
        assert_eq!(text(&s, "1 of 7").min, pos2(305.0, 239.0));
        for (y, h) in [
            (316.0, 359.0),
            (695.0, 359.0),
            (1074.0, 261.0),
            (1355.0, 318.0),
        ] {
            assert_rect(&s, [0.0, y, 1152.0, h]);
        }
        assert_rect(&s, [17.0, 331.0, 24.0, 24.0]);
        assert_eq!(text(&s, "Git for Windows").min, pos2(49.0, 333.0));
        assert_rect_within(&s, [1020.36, 333.0, 114.64, 20.0], 0.02);
        assert_rect_within(&s, [1066.39, 712.0, 68.61, 20.0], 0.02);
        assert_eq!(
            text(&s, &ws.state().conflicts[0].what).min,
            pos2(17.0, 371.0)
        );
        assert_rect(&s, [17.0, 403.0, 1118.0, 161.0]);
        // Each th's text 12 inside its cell (Edge's cells start at the border's middle).
        let th = |label: &str, y: f32| {
            texts(&s)
                .into_iter()
                .find(|t| t.0 == label && t.1.min.y == y)
                .unwrap_or_else(|| panic!("{label} at {y}"))
                .1
                .min
                .x
        };
        for (y, xs) in [
            (412.0, [30.0, 316.67, 791.38]),
            (791.0, [30.0, 398.70, 826.48]),
            (1170.0, [30.0, 324.83, 784.95]),
            (1451.0, [30.0, 284.72, 777.70]),
        ] {
            let got = [
                th("Setting or file", y),
                th("Source (WORKSTATION-OLD)", y),
                th("Destination (existing)", y),
            ];
            for (g, x) in got.iter().zip(xs) {
                assert!((g - x).abs() < 0.06, "{y}: {got:?}");
            }
        }
        assert_eq!(text(&s, "user.name").min, pos2(30.0, 451.0));
        for x in [17.0, 393.0, 769.0] {
            assert_rect(&s, [x, 578.0, 366.0, 80.0]);
        }
        for x in [17.0, 581.0] {
            assert_rect(&s, [x, 1254.0, 554.0, 64.0]);
        }
        assert_eq!(text(&s, "Merge").min, pos2(32.0, 591.0));
        assert_rect_within(&s, [326.14, 591.0, 41.86, 20.0], 0.02);
        assert_rect_within(&s, [1023.25, 591.0, 96.75, 20.0], 0.02);
        let cap = text(&s, conflicts::option(ConflictResolution::KeepDestination).1);
        assert_eq!((cap.min, cap.height()), (pos2(408.0, 613.0), 32.0));
        // Tones: the unresolved tile `warn`, the resolved one `ok`; "Replaces data"
        // `warn`; the picked option (Visual Studio Code's Overwrite) `.opt.on`.
        let light = crate::ui::theme::colors::LIGHT;
        let fill_at = |min: Pos2| {
            rects(&s)
                .into_iter()
                .find(|r| r.rect.min == min)
                .unwrap_or_else(|| panic!("rect at {min:?}"))
                .fill
        };
        assert_eq!(fill_at(pos2(17.0, 331.0)), Tone::Warn.colors(&light).1);
        assert_eq!(fill_at(pos2(17.0, 710.0)), Tone::Ok.colors(&light).1);
        let replaces = rects(&s)
            .into_iter()
            .find(|r| (r.rect.min.x - 1023.25).abs() < 0.01 && r.rect.min.y == 591.0)
            .expect("Replaces data");
        assert_eq!(replaces.fill, Tone::Warn.colors(&light).1);
        let inset = |y: f32| {
            rects(&s).into_iter().any(|r| {
                r.rect == Rect::from_min_size(pos2(770.0, y), vec2(364.0, 78.0))
                    && r.stroke.color == light.primary
            })
        };
        assert!(inset(958.0), "Overwrite picked");
        assert!(!inset(579.0), "Git's Overwrite is not");
    }

    /// Edge at 984: the stats stay four 156 wide; the resolutions two to a row, the third
    /// below; the cards 449 tall.
    #[test]
    fn conflicts_match_edge_at_672() {
        let ws = conflicts_ws();
        let s = conflicts_shapes(&mut approved(), ws.state(), NARROW);
        assert_rect_within(&s, [0.0, 174.0, 294.84, 32.0], 0.01);
        for x in [0.0, 172.0, 344.0, 516.0] {
            assert_rect(&s, [x, 226.0, 156.0, 88.0]);
        }
        assert_rect(&s, [185.0, 295.0, 130.0, 6.0]);
        for y in [334.0, 803.0] {
            assert_rect(&s, [0.0, y, 672.0, 449.0]);
        }
        assert_rect(&s, [17.0, 421.0, 638.0, 161.0]);
        for (label, x) in [
            ("Source (WORKSTATION-OLD)", 193.27),
            ("Destination (existing)", 463.97),
        ] {
            let got = texts(&s)
                .into_iter()
                .find(|t| t.0 == label && t.1.min.y == 430.0)
                .expect(label)
                .1
                .min
                .x;
            assert!((got - x).abs() < 0.06, "{label} {got}");
        }
        for (x, y) in [(17.0, 596.0), (341.0, 596.0), (17.0, 686.0)] {
            assert_rect(&s, [x, y, 314.0, 80.0]);
        }
        assert_rect_within(&s, [219.25, 699.0, 96.75, 20.0], 0.02);
    }

    /// An option picks its resolution; Choose the safest resolves the rest (Merge, Keep
    /// both, Keep destination, as offered) and is disabled once none is left; the gate
    /// counts the unresolved ones; backups off reads "0 (backup off)"; no conflicts
    /// shows the empty state.
    #[test]
    fn conflicts_controls() {
        let ctx = ctx();
        let mut page = approved();
        let mut ws = conflicts_ws();
        let click = |page: &mut MigrationPage, ws: &WorkspaceState, at: Pos2| {
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("conflicts"), page, PAGE, e, ws).1)
                .next()
        };
        assert_eq!(
            blocked("conflicts", &page, ws.state()).as_deref(),
            Some("6 conflicts still need a resolution.")
        );
        assert_eq!(
            click(&mut page, ws.state(), pos2(560.0, 618.0)),
            Some(Intent::SetConflict(
                "c1".into(),
                ConflictResolution::KeepDestination
            ))
        );
        assert_eq!(
            click(&mut page, ws.state(), pos2(147.0, 172.0)),
            Some(Intent::ResolveSafest)
        );
        ws.resolve_safest(Some("d3"));
        assert_eq!(blocked("conflicts", &page, ws.state()), None);
        let choices: Vec<_> = ws.state().conflicts.iter().map(|c| c.choice).collect();
        use ConflictResolution::{KeepBoth, KeepDestination, Merge, Overwrite};
        assert_eq!(
            choices,
            [
                Merge,
                Overwrite,
                KeepDestination,
                Merge,
                KeepBoth,
                KeepBoth,
                Merge
            ]
            .map(Some)
        );
        assert_eq!(click(&mut page, ws.state(), pos2(147.0, 172.0)), None);
        let s = conflicts_shapes(&mut page, ws.state(), PAGE);
        text(&s, "7 of 7");
        let light = crate::ui::theme::colors::LIGHT;
        let fill = rects(&s)
            .into_iter()
            .find(|r| r.rect.min == pos2(306.0, 278.0) && r.rect.height() == 4.0)
            .expect("bar fill");
        assert_eq!(fill.fill, Tone::Ok.solid(&light));
        page.backup.overwrite = false;
        let s = conflicts_shapes(&mut page, ws.state(), PAGE);
        text(&s, "0 (backup off)");
        ws.set_conflict("c3", ConflictResolution::Merge, Some("d3"));
        assert_eq!(
            ws.state().conflicts[2].choice,
            Some(KeepDestination),
            "not offered"
        );
        ws.set_conflict("c1", ConflictResolution::Overwrite, Some("d3"));
        let s = conflicts_shapes(&mut page, ws.state(), PAGE);
        text(&s, "2");
        // One left: the gate's singular.
        ws.reset_conflicts();
        for id in ["c1", "c2", "c3", "c4", "c5", "c6"] {
            ws.set_conflict(id, ConflictResolution::KeepDestination, Some("d3"));
        }
        assert_eq!(
            blocked("conflicts", &page, ws.state()).as_deref(),
            Some("1 conflict still need a resolution.")
        );
        // Choose the safest never overwrites: a conflict offering only Overwrite waits
        // for the user (the mockup would take it).
        use crate::application::services::workspace::safest;
        assert_eq!(safest(&[Overwrite, KeepDestination]), Some(KeepDestination));
        assert_eq!(safest(&[Overwrite]), None);
        assert_eq!(safest(&[]), None);
        ws.clear_selection();
        let s = conflicts_shapes(&mut page, ws.state(), PAGE);
        text(&s, conflicts::NONE_TITLE);
        assert_eq!(blocked("conflicts", &page, ws.state()), None);
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Migration Preview, seeded as
    /// `preview_ws`: the badge, four 276 stats, the search and risk chips, fourteen 57px
    /// rows in auto-width columns, and the two bottom cards stretched to 204.
    #[test]
    fn preview_matches_edge_at_1152() {
        let ws = preview_ws();
        let s = preview_shapes(&mut approved(), ws.state(), PAGE);
        assert_rect_within(&s, [1011.67, 86.0, 140.33, 20.0], 0.02);
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 160.0, 276.0, 74.0]);
        }
        for (x, value) in [
            (13.0, "14"),
            (305.0, "173.0 GB"),
            (597.0, "5"),
            (889.0, "17"),
        ] {
            let at = pos2(x, 191.0);
            assert!(
                texts(&s).iter().any(|t| t.0 == value && t.1.min == at),
                "{value}"
            );
        }
        assert_rect(&s, [0.0, 254.0, 260.0, 32.0]);
        for r in [
            [268.0, 257.0, 55.72, 26.0],
            [329.72, 257.0, 63.25, 26.0],
            [398.97, 257.0, 84.72, 26.0],
            [489.69, 257.0, 65.56, 26.0],
        ] {
            // Text widths agree within 0.05 (egui keeps advances in 1/64 px).
            assert_rect_within(&s, r, 0.05);
        }
        assert_rect(&s, [0.0, 306.0, 1152.0, 836.0]);
        for (x, label) in [
            (61.0, "Item"),
            (386.53, "Method"),
            (609.41, "Change on destination"),
            (963.72, "Risk"),
            (1059.48, "Conflicts"),
        ] {
            // The header row's labels (the stepper has a "Conflicts" too).
            let th = texts(&s)
                .into_iter()
                .find(|t| t.0 == label && t.1.min.y == 315.0)
                .expect(label);
            assert!((th.1.min.x - x).abs() < 0.05, "{label}");
        }
        for r in 0..14 {
            let y = 343.5 + 57.0 * r as f32;
            assert_rect(&s, [13.0, y + 16.5, 24.0, 24.0]);
        }
        assert_rect_within(&s, [963.72, 362.5, 39.8, 20.0], 0.05);
        // The 36px name and size sit 0.5 down in the 37px cell (`vertical-align:middle`).
        assert_eq!(text(&s, "Visual Studio Code").min, pos2(61.0, 354.0));
        assert_eq!(text(&s, "412 MB").min, pos2(61.0, 374.0));
        for r in [[0.0, 1162.0, 568.0, 204.0], [584.0, 1162.0, 568.0, 204.0]] {
            assert_rect(&s, r);
        }
        for (x, y) in [
            (17.0, 1213.0),
            (17.0, 1245.0),
            (17.0, 1277.0),
            (17.0, 1325.0),
            (601.0, 1213.0),
            (601.0, 1261.0),
            (601.0, 1309.0),
        ] {
            assert_rect(&s, [x, y, 24.0, 24.0]);
        }
        text(&s, preview::NO_RESTART);
        text(&s, preview::BACKED_UP);
        text(&s, preview::GUIDED);
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Package Validation, the recommended
    /// items seeded: four 276 stats, the Checks card with its empty state over eight
    /// pending rows; once validated, the warn callout and the outcomes.
    #[test]
    fn validate_matches_edge_at_1152() {
        let light = crate::ui::theme::colors::LIGHT;
        let ws = validate_ws(false);
        let s = validate_shapes(ws.state(), PAGE);
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 160.0, 276.0, 86.0]);
        }
        for r in [
            [999.33, 86.0, 152.67, 32.0],
            [889.0, 197.0, 58.69, 20.0],
            [889.0, 227.0, 250.0, 6.0],
            [0.0, 266.0, 1152.0, 718.0],
            [1060.06, 281.0, 74.94, 20.0],
            [556.0, 349.0, 40.0, 40.0],
        ] {
            assert_rect_within(&s, r, 0.02);
        }
        for (i, y) in [494.0, 556.0, 618.0, 680.0, 742.0, 804.0, 866.0, 928.0]
            .into_iter()
            .enumerate()
        {
            assert_rect(&s, [17.0, y, 28.0, 28.0]);
            assert_rect(&s, [1072.0, y, 63.0, 20.0]);
            let title = text(&s, &ws.state().validation.checks[i].title);
            assert_eq!(title.min, pos2(57.0, y));
        }
        // 15/30 in the tabular face, hyphens at their tabular advance as in Edge (ink
        // 195 wide in both screenshots).
        let name = text(&s, "dev-workstation-2026-12");
        assert_near(
            &[name.min.x, name.min.y, name.width(), name.height()],
            &[13.0, 191.0, 196.78, 30.0],
            0.01,
        );
        assert_eq!(text(&s, "Not run").min.y, 199.0);
        text(&s, "Not validated yet");
        assert!(texts(&s).iter().all(|t| !t.0.starts_with("The package is")));
        let s = validate_shapes(validate_ws(true).state(), PAGE);
        for r in [
            [1018.81, 86.0, 133.19, 32.0],
            [889.0, 197.0, 141.45, 20.0],
            [0.0, 266.0, 1152.0, 44.0],
            [0.0, 330.0, 1152.0, 544.0],
            [1071.09, 694.0, 63.91, 20.0],
        ] {
            assert_rect_within(&s, r, 0.02);
        }
        for y in [384.0, 446.0, 508.0, 570.0, 632.0, 756.0, 818.0] {
            assert_rect_within(&s, [1077.14, y, 57.86, 20.0], 0.02);
        }
        // The bar fills in `warn` once done; the tiles take each outcome's tone.
        let bar = rects(&s)
            .into_iter()
            .find(|r| r.rect.min.y == 228.0 && r.rect.height() == 4.0)
            .expect("bar fill");
        assert_eq!(bar.fill, Tone::Warn.solid(&light));
        let tile = |y: f32| {
            rects(&s)
                .into_iter()
                .find(|r| r.rect.min == pos2(17.0, y) && r.rect.width() == 28.0)
                .expect("tile")
                .fill
        };
        assert_eq!(tile(384.0), Tone::Ok.colors(&light).1);
        assert_eq!(tile(694.0), Tone::Warn.colors(&light).1);
        text(&s, "Passed with warnings");
        text(&s, validate::VALID_WITH_WARNINGS);
        text(&s, "14 items listed, each with the method you chose.");
        assert!(
            texts(&s)
                .iter()
                .all(|t| t.0 != "Not validated yet" && t.0 != "Waiting")
        );
    }

    /// A run that checked no package file does not call the package intact, even with
    /// every check passed.
    #[test]
    fn a_validation_without_a_package_does_not_call_it_intact() {
        use crate::application::services::workspace::ValidationOutcome;
        let ws = validate_ws(true);
        let mut state = ws.state().clone();
        state.validation.written = false;
        for all_passed in [false, true] {
            if all_passed {
                for check in &mut state.validation.checks {
                    check.outcome = ValidationOutcome::Passed;
                }
            }
            let s = validate_shapes(&state, PAGE);
            text(&s, "Passed with warnings");
            assert!(
                texts(&s)
                    .iter()
                    .any(|t| t.0.starts_with("No package is written yet"))
            );
            assert!(texts(&s).iter().all(|t| !t.0.starts_with("The package is")));
        }
    }

    /// Edge at 984: the stats wrap three and one, the card follows.
    #[test]
    fn validate_matches_edge_at_672() {
        let s = validate_shapes(validate_ws(false).state(), NARROW);
        assert_rect(&s, [0.0, 156.0, 152.67, 32.0]);
        for x in [0.0, 229.33, 458.66] {
            assert_rect_within(&s, [x, 208.0, 213.33, 74.0], 0.02);
        }
        assert_rect_within(&s, [0.0, 298.0, 213.33, 86.0], 0.02);
        assert_rect(&s, [0.0, 404.0, 672.0, 718.0]);
        assert_rect(&s, [592.0, 1066.0, 63.0, 20.0]);
        let s = validate_shapes(validate_ws(true).state(), NARROW);
        assert_rect(&s, [0.0, 404.0, 672.0, 44.0]);
        assert_rect(&s, [0.0, 468.0, 672.0, 580.0]);
        // The compatibility text wraps to two lines: the rows below move down 18.
        assert_rect_within(&s, [591.09, 832.0, 63.91, 20.0], 0.02);
        assert_rect_within(&s, [597.14, 912.0, 57.86, 20.0], 0.02);
    }

    /// Validate package starts the run for the chosen destination; the footer holds
    /// until it is done, and holds on a failed check; Validate again starts it over.
    #[test]
    fn validate_controls() {
        let ctx = ctx();
        let mut page = approved();
        let mut ws = validate_ws(false);
        assert_eq!(
            blocked("validate", &page, ws.state()).as_deref(),
            Some(validate::GATE_IDLE)
        );
        let click = |page: &mut MigrationPage, ws: &WorkspaceState, at: Pos2| {
            press(at)
                .into_iter()
                .filter_map(|e| run_on(&ctx, route("validate"), page, PAGE, e, ws).1)
                .next()
        };
        assert_eq!(
            click(&mut page, ws.state(), pos2(1075.0, 102.0)),
            Some(Intent::StartValidation(Some("d3".to_owned()), false))
        );
        // The run carries the Package step's authorization.
        page.package.secrets = true;
        assert_eq!(
            click(&mut page, ws.state(), pos2(1075.0, 102.0)),
            Some(Intent::StartValidation(Some("d3".to_owned()), true))
        );
        page.package.secrets = false;
        ws.start_validation(Some("d3"), Default::default());
        assert_eq!(
            blocked("validate", &page, ws.state()).as_deref(),
            Some(validate::GATE_RUNNING)
        );
        ws.advance(3);
        let s = validate_shapes(ws.state(), PAGE);
        text(&s, "Checking…");
        text(&s, "Running");
        assert_eq!(text(&s, "3").min, pos2(305.0, 191.0), "three passed so far");
        // The running row's tile stays plain, and so does the bar until the run is done.
        let light = crate::ui::theme::colors::LIGHT;
        let neutral = Tone::Neutral.colors(&light).1;
        let mut tiles: Vec<_> = rects(&s)
            .into_iter()
            .filter(|r| r.rect.min.x == 17.0 && r.rect.width() == 28.0 && r.rect.height() == 28.0)
            .collect();
        tiles.sort_by(|a, b| a.rect.min.y.total_cmp(&b.rect.min.y));
        let tile = &tiles[3];
        assert_eq!(tiles[2].fill, Tone::Ok.colors(&light).1, "passed before it");
        assert_eq!(tile.fill, neutral);
        let fill = rects(&s)
            .into_iter()
            .find(|r| r.rect.min.y == 228.0 && r.rect.height() == 4.0)
            .expect("bar fill");
        assert_ne!(fill.fill, Tone::Info.solid(&light));
        assert_eq!(fill.fill, Tone::Neutral.solid(&light));
        ws.advance(5);
        assert_eq!(blocked("validate", &page, ws.state()), None);
        assert_eq!(
            click(&mut page, ws.state(), pos2(1085.0, 102.0)),
            Some(Intent::StartValidation(Some("d3".to_owned()), false))
        );
        page.max_step = 9;
        let continue_on = |page: &mut MigrationPage, state: &WorkspaceState| {
            let [a, b, c] = press(pos2(1070.0, 872.0));
            foot_on(&ctx, route("validate"), page, PAGE + 48.0, a, state);
            foot_on(&ctx, route("validate"), page, PAGE + 48.0, b, state);
            foot_on(&ctx, route("validate"), page, PAGE + 48.0, c, state).2
        };
        assert_eq!(
            continue_on(&mut page, ws.state()),
            Some(Intent::Go(route("preview")))
        );
        // A run for another destination does not count: the destination changed since.
        page.choice.destination = Some("d4".into());
        assert_eq!(
            blocked("validate", &page, ws.state()).as_deref(),
            Some(validate::GATE_IDLE)
        );
        assert_eq!(continue_on(&mut page, ws.state()), None);
        run_on(&ctx, route("validate"), &mut page, PAGE, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("validate"), &mut page, PAGE, vec![], ws.state());
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        text(&s, "Not validated yet");
        text(&s, "Validate package");
        page.choice.destination = Some("d3".into());
        assert_eq!(blocked("validate", &page, ws.state()), None);
        // Changing a method forgets the run.
        ws.set_method("python", Some(Method::Copy));
        assert_eq!(
            blocked("validate", &page, ws.state()).as_deref(),
            Some(validate::GATE_IDLE)
        );
        // Validated for the source's 194 GB: the free space check fails. As in the
        // mockup, the step goes on (Q-011); the result says to fix it first.
        let mut small = validate_ws(false);
        small.start_validation(Some("d1"), Default::default());
        small.advance(8);
        page.choice.destination = Some("d1".into());
        assert_eq!(blocked("validate", &page, small.state()), None);
        run_on(
            &ctx,
            route("validate"),
            &mut page,
            PAGE,
            vec![],
            small.state(),
        );
        let (out, _) = run_on(
            &ctx,
            route("validate"),
            &mut page,
            PAGE,
            vec![],
            small.state(),
        );
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        text(&s, "Failed");
        text(&s, validate::FAILED);
        text(
            &s,
            "Only 194.0 GB free; about 246.1 GB needed. Free space or remove items.",
        );
    }

    /// Two frames of Package Configuration over the recommended items, with `page`.
    fn package_shapes(page: &mut MigrationPage, width: f32) -> Vec<Shape> {
        let mut ws = methods_ws();
        // As the probe: every item on its recommended method, PostgreSQL dumped.
        ws.set_method("pg", Some(Method::Dump));
        ws.apply_recommended_methods();
        let ctx = ctx();
        run_on(&ctx, route("package"), page, width, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("package"), page, width, vec![], ws.state());
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn backup_shapes(page: &mut MigrationPage, width: f32) -> Vec<Shape> {
        let mut ws = methods_ws();
        ws.set_method("pg", Some(Method::Dump));
        ws.apply_recommended_methods();
        let ctx = ctx();
        run_on(&ctx, route("backup"), page, width, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("backup"), page, width, vec![], ws.state());
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn transfer_shapes(page: &mut MigrationPage, width: f32) -> Vec<Shape> {
        let ws = SimulatedWorkspace::new(1);
        let ctx = ctx();
        run_on(&ctx, route("transfer"), page, width, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("transfer"), page, width, vec![], ws.state());
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Transfer Configuration: six methods
    /// in three 373.33 columns, rows as tall as their tallest; with LAN chosen, its options.
    #[test]
    fn transfer_matches_edge_at_1152() {
        let mut page = approved();
        let s = transfer_shapes(&mut page, PAGE);
        for (x, w) in [(0.0, 373.33), (389.33, 373.33), (778.66, 373.34)] {
            for y in [160.0, 296.0] {
                assert_rect_within(&s, [x, y, w, 120.0], 0.02);
                assert_rect_within(&s, [x + 15.0, y + 13.0, 32.0, 32.0], 0.02);
            }
        }
        for (label, x, y) in [
            ("External SSD / USB", 59.0, 173.0),
            ("LAN", 448.33, 173.0),
            ("Wi-Fi", 837.66, 173.0),
            ("Direct PC-to-PC", 59.0, 309.0),
            ("Network Drive / NAS", 448.33, 309.0),
            ("Cloud (optional)", 837.66, 309.0),
        ] {
            let t = text(&s, label);
            assert_near(&[t.min.x, t.min.y], &[x, y], 0.02);
        }
        let light = crate::ui::theme::colors::LIGHT;
        let detected = rects(&s)
            .into_iter()
            .find(|r| r.rect.top() == 173.0 && (r.rect.right() - 358.33).abs() < 0.05)
            .expect("Detected");
        assert_eq!(detected.fill, Tone::Ok.colors(&light).1, "b-ok");
        // Badges end 15 in from each option's right edge (`.sp`), 20 high at the top.
        for (status, right, y) in [("Unavailable", 358.33, 309.0), ("Off", 1137.0, 309.0)] {
            let badge = rects(&s)
                .into_iter()
                .find(|r| r.rect.top() == y && (r.rect.right() - right).abs() < 0.05)
                .unwrap_or_else(|| panic!("{status}"));
            assert_eq!(badge.rect.height(), 20.0);
            // Faded with its option; neutral grey, not `b-ok` green.
            let [r, g, b, _] = badge.fill.to_array();
            assert!(
                r.abs_diff(g) < 8 && g.abs_diff(b) < 8,
                "{status} {:?}",
                badge.fill
            );
            text(&s, status);
        }
        let sub = text(
            &s,
            "Copy the package to a drive, then plug it into the destination.",
        );
        assert_near(
            &[sub.min.x, sub.min.y, sub.height()],
            &[59.0, 196.0, 36.0],
            0.01,
        );
        let cap = text(&s, "SAMSUNG-T7 (E:) detected · typically 300 to 900 MB/s");
        assert_near(&[cap.min.y, cap.height()], &[235.0, 32.0], 0.01);
        text(
            &s,
            "No direct link detected on WORKSTATION-NEW. Connect a cable to use this.",
        );
        text(&s, "Off. Enable it in Settings → Connections to use it.");
        assert!(texts(&s).iter().all(|t| !t.0.starts_with("Options for")));
        page.transfer.method = Some(transfer::Method::Lan);
        let s = transfer_shapes(&mut page, PAGE);
        for r in [
            [0.0, 436.0, 1152.0, 294.0],
            [17.0, 488.0, 16.0, 16.0],
            [17.0, 538.0, 16.0, 16.0],
            [17.0, 669.0, 1118.0, 44.0],
        ] {
            assert_rect(&s, r);
        }
        // The chosen method's tile turns `ok`.
        let tile = rects(&s)
            .into_iter()
            .find(|r| (r.rect.min.x - 404.33).abs() < 0.02 && r.rect.min.y == 173.0)
            .expect("tile");
        assert_eq!(tile.fill, Tone::Ok.colors(&light).1);
        text(&s, "Options for LAN");
        // The `.chk` lines start at 487 (Edge's `<b>` box is its 16px content, 1 lower).
        assert_eq!(text(&s, transfer::VERIFY_TITLE).min, pos2(41.0, 487.0));
        assert_eq!(text(&s, transfer::RESUME_TITLE).min, pos2(41.0, 537.0));
        assert_eq!(
            text(&s, "Bandwidth limit: Unlimited").min,
            pos2(17.0, 587.0)
        );
        assert_eq!(
            text(&s, "0 means unlimited. Useful on shared or Wi-Fi networks.").min,
            pos2(17.0, 639.0)
        );
        // The range: 416 wide inside its 2px margin, the track centered on 623.
        let track = rects(&s)
            .into_iter()
            .find(|r| r.rect.min == pos2(20.0, 619.0) && r.rect.height() == 8.0)
            .expect("track");
        assert_eq!(track.rect.width(), 414.0);
    }

    /// Edge at 984: one column of 86px options, then the options card.
    #[test]
    fn transfer_matches_edge_at_672() {
        let mut page = approved();
        page.transfer.method = Some(transfer::Method::Lan);
        let s = transfer_shapes(&mut page, NARROW);
        for y in [178.0, 280.0, 382.0, 484.0, 586.0, 688.0] {
            assert_rect(&s, [0.0, y, 672.0, 86.0]);
        }
        assert_rect(&s, [0.0, 794.0, 672.0, 312.0]);
        let found = texts(&s)
            .into_iter()
            .any(|t| t.0 == "Detected" && t.1.min.y == 193.0 && (t.1.min.x - 596.91).abs() < 0.05);
        assert!(found);
        let note = starting(&s, "The package is already encrypted.");
        assert_near(&[note.min.y, note.height()], &[1040.0, 36.0], 0.01);
    }

    /// Only an available method can be chosen; the gate holds until one is; the options
    /// follow the choice.
    #[test]
    fn transfer_controls() {
        let ws = SimulatedWorkspace::new(1);
        let ctx = ctx();
        let mut page = approved();
        assert_eq!(
            blocked("transfer", &page, ws.state()).as_deref(),
            Some(transfer::GATE)
        );
        let click = |page: &mut MigrationPage, at: Pos2| {
            for events in press(at) {
                run_on(&ctx, route("transfer"), page, PAGE, events, ws.state());
            }
        };
        click(&mut page, pos2(200.0, 350.0));
        assert_eq!(page.transfer.method, None, "Direct needs a cable");
        click(&mut page, pos2(1000.0, 350.0));
        assert_eq!(page.transfer.method, None, "cloud is off");
        click(&mut page, pos2(600.0, 220.0));
        assert_eq!(page.transfer.method, Some(transfer::Method::Lan));
        assert_eq!(blocked("transfer", &page, ws.state()), None);
        click(&mut page, pos2(25.0, 496.0));
        assert!(!page.transfer.verify);
        click(&mut page, pos2(25.0, 546.0));
        assert!(!page.transfer.resume);
        click(&mut page, pos2(600.0, 360.0));
        assert_eq!(page.transfer.method, Some(transfer::Method::Nas));
        let s = transfer_shapes(&mut page, PAGE);
        text(&s, "Options for Network Drive / NAS");
        // Dragging the range to its end: 500 MB/s.
        click(&mut page, pos2(426.0, 623.0));
        assert_eq!(page.transfer.bandwidth, 500.0);
        let s = transfer_shapes(&mut page, PAGE);
        text(&s, "Bandwidth limit: 500 MB/s");
        let status = |state: &WorkspaceState| -> Vec<&'static str> {
            transfer::choices(&page, state)
                .iter()
                .map(|c| c.status())
                .collect()
        };
        assert_eq!(
            status(ws.state()),
            [
                "Detected",
                "Available",
                "Available",
                "Unavailable",
                "Detected",
                "Off"
            ]
        );
        // The NAS offline, and a destination on a direct cable.
        let mut state = ws.state().clone();
        for d in state.devices.iter_mut() {
            match d.id.as_str() {
                "d5" => d.online = false,
                "d3" => d.connection = "Direct".to_owned(),
                _ => {}
            }
        }
        // An offline drive that is not storage comes first: the lookup skips it.
        let mut drive = state.devices[0].clone();
        drive.id = "dx".to_owned();
        drive.kind = crate::application::services::workspace::DeviceKind::Drive;
        drive.online = false;
        state.devices.insert(0, drive);
        assert_eq!(
            status(&state),
            [
                "Detected",
                "Unavailable",
                "Available",
                "Needs cable",
                "Unavailable",
                "Off"
            ]
        );
        // The external drive unplugged.
        let mut state = ws.state().clone();
        for d in state.devices.iter_mut().filter(|d| d.id == "d6") {
            d.online = false;
        }
        assert_eq!(status(&state)[0], "Unavailable");
        assert_eq!(transfer::bandwidth_label(50.0), "50 MB/s");
        assert_eq!(transfer::bandwidth_label(0.0), "Unlimited");
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Backup Configuration with the
    /// recommended items on their recommended methods.
    #[test]
    fn backup_matches_edge_at_1152() {
        let mut page = approved();
        let s = backup_shapes(&mut page, PAGE);
        for r in [
            [0.0, 160.0, 1152.0, 44.0],
            [0.0, 224.0, 816.0, 181.0],
            [0.0, 421.0, 816.0, 276.0],
            [0.0, 713.0, 816.0, 164.0],
            [832.0, 224.0, 320.0, 226.0],
            [17.0, 331.0, 782.0, 1.0],
            [17.0, 472.0, 782.0, 64.0],
            [17.0, 544.0, 782.0, 64.0],
            [17.0, 616.0, 782.0, 64.0],
            [32.0, 485.0, 32.0, 32.0],
            [32.0, 557.0, 32.0, 32.0],
            [32.0, 629.0, 32.0, 32.0],
            [763.0, 275.0, 36.0, 20.0],
            [763.0, 348.0, 36.0, 20.0],
            [17.0, 790.0, 280.0, 32.0],
        ] {
            assert_rect(&s, r);
        }
        // `.opt .ico` has no tone: the neutral tile, picked or not.
        let light = crate::ui::theme::colors::LIGHT;
        let neutral = Tone::Neutral.colors(&light).1;
        for y in [485.0, 557.0, 629.0] {
            let tile = rects(&s)
                .into_iter()
                .find(|r| r.rect.min == pos2(32.0, y) && r.rect.width() == 32.0)
                .expect("tile");
            assert_eq!(tile.fill, neutral, "tile at {y}");
        }
        assert_eq!(text(&s, backup::OVERWRITE_TITLE).min, pos2(17.0, 275.0));
        assert_eq!(text(&s, backup::RESTORE_TITLE).min, pos2(17.0, 348.0));
        let note = starting(&s, "Copies every file");
        assert_near(
            &[note.min.x, note.min.y, note.height()],
            &[17.0, 297.0, 18.0],
            0.01,
        );
        assert_eq!(
            starting(&s, "Needed for a system-level").min,
            pos2(17.0, 370.0)
        );
        let callout = starting(&s, "The source is never modified.");
        assert_near(
            &[callout.min.x, callout.min.y, callout.width()],
            &[41.0, 173.0, 461.17],
            0.05,
        );
        for (label, path, free, y, free_x) in [
            (
                "On the destination PC",
                "D:\\MigrateX\\backups on WORKSTATION-NEW",
                "914 GB free",
                485.0,
                717.61,
            ),
            (
                "External SSD",
                "SAMSUNG-T7 (E:), USB 3.2",
                "786 GB free",
                557.0,
                716.20,
            ),
            (
                "Network drive",
                "NAS-DS920 share \\\\NAS-DS920\\migratex",
                "4900 GB free",
                629.0,
                707.36,
            ),
        ] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == label && t.1.min == pos2(76.0, y));
            assert!(found, "{label}");
            assert_eq!(text(&s, path).min, pos2(76.0, y + 20.0), "{path}");
            let f = text(&s, free);
            assert_near(&[f.min.x, f.min.y], &[free_x, y], 0.05);
        }
        assert_eq!(text(&s, "Keep backups for").min, pos2(17.0, 764.0));
        let help = starting(&s, "Expired backups are listed");
        assert_near(
            &[help.min.x, help.min.y, help.height()],
            &[17.0, 828.0, 32.0],
            0.01,
        );
        for (label, value, y) in [
            ("Conflicts", "7 items may overwrite", 288.0),
            ("Backup size", "6.1 GB", 316.0),
            ("Location", "On the destination PC", 344.0),
            ("Restore point", "Will be created", 372.0),
            ("Retention", "30 days", 400.0),
        ] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == label && t.1.min == pos2(849.0, y));
            assert!(found, "{label}");
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == value && t.1.min == pos2(975.0, y));
            assert!(found, "{value}");
        }
        let est = text(&s, "est.");
        assert_near(&[est.min.x, est.min.y], &[1016.06, 319.0], 0.5);
        assert!(
            texts(&s).iter().all(|t| t.0 != backup::BACKUPS_OFF),
            "on by default"
        );
    }

    /// Edge at 984: the subtitle wraps with no actions line, the notes wrap, the
    /// estimate last.
    #[test]
    fn backup_matches_edge_at_672() {
        let mut page = approved();
        let s = backup_shapes(&mut page, NARROW);
        for r in [
            [0.0, 178.0, 672.0, 44.0],
            [0.0, 242.0, 672.0, 217.0],
            [0.0, 475.0, 672.0, 276.0],
            [0.0, 767.0, 672.0, 164.0],
            [0.0, 947.0, 672.0, 226.0],
            [17.0, 367.0, 638.0, 1.0],
            [619.0, 293.0, 36.0, 20.0],
            [619.0, 384.0, 36.0, 20.0],
            [17.0, 526.0, 638.0, 64.0],
            [17.0, 844.0, 280.0, 32.0],
        ] {
            assert_rect(&s, r);
        }
        for (prefix, y) in [
            ("Copies every file", 315.0),
            ("Needed for a system-level", 406.0),
        ] {
            let note = starting(&s, prefix);
            assert_near(&[note.min.y, note.height()], &[y, 36.0], 0.01);
        }
        let f = text(&s, "914 GB free");
        assert_near(&[f.min.x, f.min.y], &[573.61, 539.0], 0.05);
        let found = texts(&s)
            .into_iter()
            .any(|t| t.0 == "7 items may overwrite" && t.1.min == pos2(143.0, 1011.0));
        assert!(found);
        let est = text(&s, "est.");
        assert_near(&[est.min.x, est.min.y], &[184.06, 1042.0], 0.5);
    }

    /// The switches are announced as switches with their `aria-label`, checked when on.
    #[test]
    fn backup_switches_are_announced() {
        use eframe::egui::accesskit::{Role, Toggled};
        let mut ws = methods_ws();
        ws.apply_recommended_methods();
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut page = approved();
        page.backup.restore = false;
        run_on(&ctx, route("backup"), &mut page, PAGE, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("backup"), &mut page, PAGE, vec![], ws.state());
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let switches: Vec<(String, Option<Toggled>)> = update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Switch)
            .map(|(_, n)| (n.label().unwrap_or_default().to_owned(), n.toggled()))
            .collect();
        assert_eq!(
            switches,
            [
                ("Back up before overwriting".to_owned(), Some(Toggled::True)),
                ("Create restore point".to_owned(), Some(Toggled::False)),
            ]
        );
    }

    /// The switches, the places, and the retention feed the estimate; turning backups off
    /// asks the shell, and on applies at once.
    #[test]
    fn backup_controls_feed_the_estimate() {
        use crate::domain::entities::backup::{BackupLocation, Retention};
        let mut ws = methods_ws();
        ws.set_method("pg", Some(Method::Dump));
        ws.apply_recommended_methods();
        let ctx = ctx();
        let mut page = approved();
        let click = |page: &mut MigrationPage, at: Pos2| {
            let mut asked = Vec::new();
            for events in press(at) {
                asked.extend(run_on(&ctx, route("backup"), page, PAGE, events, ws.state()).1);
            }
            asked
        };
        let overwrite = pos2(781.0, 285.0);
        assert_eq!(
            click(&mut page, overwrite),
            [Intent::Confirm(
                crate::ui::pages::Confirmation::DisableBackups
            )]
        );
        assert!(page.backup.overwrite, "only the dialog turns it off");
        page.backup.overwrite = false;
        let s = backup_shapes(&mut page, PAGE);
        text(&s, backup::BACKUPS_OFF);
        text(&s, "None");
        text(&s, "No backup");
        // A change here forgets the validation run, which carries the old choices.
        assert_eq!(click(&mut page, overwrite), [Intent::ResetValidation]);
        assert!(page.backup.overwrite, "on applies at once");
        assert_eq!(
            click(&mut page, pos2(781.0, 358.0)),
            [Intent::ResetValidation]
        );
        assert!(!page.backup.restore);
        assert_eq!(
            click(&mut page, pos2(400.0, 576.0)),
            [Intent::ResetValidation]
        );
        assert_eq!(page.backup.location, backup::Location::Ssd);
        page.backup.keep = 2;
        let s = backup_shapes(&mut page, PAGE);
        for value in ["Not created", "External SSD", "90 days"] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == value && t.1.min.x == 975.0);
            assert!(found, "{value}");
        }
        assert!(texts(&s).iter().all(|t| t.0 != backup::BACKUPS_OFF));
        // Skipping an item drops its conflicts and their backup.
        ws.set_method("chrome", Some(Method::Skip));
        ws.set_method("docs", Some(Method::Skip));
        let e = backup::estimate_of(&page.backup, ws.state());
        assert_eq!(e.conflicts, "5 items may overwrite");
        assert_eq!(e.size, "1.9 GB");
        // What the plan is given: the chosen place's own device, and the days shown.
        let policy = page.backup.policy(ws.state());
        assert!(policy.before_overwrite && !policy.restore_point);
        assert!(matches!(
            policy.location,
            BackupLocation::Storage(ref id) if id.as_str() == "d6"
        ));
        assert_eq!(
            policy.retention,
            Retention::Days(std::num::NonZeroU32::new(90).expect("non-zero"))
        );
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Package Configuration with the
    /// recommended items on their recommended methods and a 14-character passphrase.
    #[test]
    fn package_matches_edge_at_1152() {
        let mut page = approved();
        page.package.passphrase.replace("abcdefghijklmn");
        let s = package_shapes(&mut page, PAGE);
        for r in [
            [0.0, 160.0, 816.0, 242.0],
            [0.0, 418.0, 816.0, 212.0],
            [0.0, 646.0, 816.0, 122.0],
            [832.0, 160.0, 320.0, 275.0],
            [17.0, 237.0, 782.0, 32.0],
            [17.0, 331.0, 384.0, 32.0],
            [415.0, 331.0, 384.0, 32.0],
            [17.0, 433.0, 24.0, 24.0],
        ] {
            assert_rect(&s, r);
        }
        // The passphrase row: the input grows; Show and Generate keep their widths.
        assert_rect_within(&s, [17.0, 549.0, 602.25, 32.0], 0.05);
        assert_rect_within(&s, [627.25, 549.0, 60.64, 32.0], 0.05);
        assert_rect_within(&s, [695.89, 549.0, 103.11, 32.0], 0.05);
        // The meter: four bars, two lit in `warning` for a 14-character passphrase.
        let light = crate::ui::theme::colors::LIGHT;
        for (i, x) in [17.0, 213.5, 410.0, 606.5].into_iter().enumerate() {
            let bar = rects(&s)
                .into_iter()
                .find(|r| r.rect.min == pos2(x, 587.0) && r.rect.height() == 4.0)
                .expect("bar");
            assert!((bar.rect.width() - 192.5).abs() <= 0.01);
            let lit = if i < 2 {
                Tone::Warn.solid(&light)
            } else {
                light.border2
            };
            assert_eq!(bar.fill, lit, "bar {i}");
        }
        for (label, y) in [
            ("Package name", 211.0),
            ("Structure", 305.0),
            ("Passphrase (at least 12 characters)", 523.0),
        ] {
            assert_eq!(text(&s, label).min, pos2(17.0, y), "{label}");
        }
        assert_eq!(text(&s, "Compression").min, pos2(415.0, 305.0));
        text(
            &s,
            "Saved as dev-workstation-2026-12.mxpkg in the package store.",
        );
        text(&s, "Easiest to move and validate.");
        let sub = text(&s, &package::encryption_text());
        assert_near(
            &[sub.min.x, sub.min.y, sub.height()],
            &[17.0, 473.0, 36.0],
            0.01,
        );
        let help = text(
            &s,
            "Acceptable. Longer is stronger. MigrateX cannot recover a lost passphrase, so \
             the package cannot be restored without it.",
        );
        assert_eq!(help.min, pos2(17.0, 597.0));
        assert_eq!(text(&s, package::SECRETS_TITLE).min, pos2(41.0, 697.0));
        let note = texts(&s)
            .into_iter()
            .find(|t| t.0.starts_with("Off by default."))
            .expect("note");
        assert_near(
            &[note.1.min.x, note.1.min.y, note.1.height()],
            &[41.0, 715.0, 36.0],
            0.01,
        );
        // The summary's `.kv`: rows 28 apart from 224, Encryption on two lines.
        for (label, value, y) in [
            ("Data size", "182.3 GB", 252.0),
            ("Estimated", "124.0 GB", 280.0),
            ("Parts", "1", 308.0),
        ] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == label && t.1.min == pos2(849.0, y));
            assert!(found, "{label}");
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == value && t.1.min == pos2(975.0, y));
            assert!(found, "{value}");
        }
        assert_eq!(text(&s, "14 (0 skipped)").min, pos2(975.0, 224.0));
        let aes = text(&s, "AES-256-GCM + Argon2id");
        assert_near(
            &[aes.min.x, aes.min.y, aes.height()],
            &[975.0, 336.0, 40.0],
            0.01,
        );
        text(&s, "Excluded");
        // "est." sits on the value's baseline: 12/16 against 13/20.
        let est = text(&s, "est.");
        assert_near(&[est.min.x, est.min.y], &[1033.11, 283.0], 0.5);
    }

    /// Edge at 984: one column, Structure and Compression stacked, the summary last.
    #[test]
    fn package_matches_edge_at_672() {
        let mut page = approved();
        page.package.passphrase.replace("abcdefghijklmn");
        let s = package_shapes(&mut page, NARROW);
        for r in [
            [0.0, 160.0, 672.0, 336.0],
            [0.0, 512.0, 672.0, 228.0],
            [0.0, 756.0, 672.0, 122.0],
            [0.0, 894.0, 672.0, 255.0],
            [17.0, 331.0, 638.0, 32.0],
            [17.0, 425.0, 638.0, 32.0],
        ] {
            assert_rect(&s, r);
        }
        assert_rect_within(&s, [17.0, 643.0, 458.25, 32.0], 0.05);
        let help = texts(&s)
            .into_iter()
            .find(|t| t.0.starts_with("Acceptable."))
            .expect("help");
        assert_near(&[help.1.min.y, help.1.height()], &[691.0, 32.0], 0.01);
        let found = texts(&s)
            .into_iter()
            .any(|t| t.0 == "Items" && t.1.min == pos2(17.0, 958.0));
        assert!(found);
        assert_eq!(text(&s, "AES-256-GCM + Argon2id").min, pos2(143.0, 1070.0));
    }

    /// The passphrase is drawn as bullets, never as text, until Show; Show flips to Hide;
    /// leaving the step hides it again.
    #[test]
    fn the_passphrase_is_masked() {
        const SECRET: &str = "orchid-quartz-7";
        let mut page = approved();
        page.package.passphrase.replace(SECRET);
        let s = package_shapes(&mut page, PAGE);
        assert!(texts(&s).iter().all(|t| !t.0.contains(SECRET)));
        text(&s, &"\u{2022}".repeat(SECRET.chars().count()));
        assert!(!format!("{page:?}").contains(SECRET), "Debug hides it");
        let show = text(&s, package::SHOW).center();
        let mut ws = methods_ws();
        ws.apply_recommended_methods();
        let ctx = ctx();
        for events in press(show) {
            run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state());
        }
        assert!(page.package.show);
        let s = package_shapes(&mut page, PAGE);
        text(&s, SECRET);
        let hide = text(&s, package::HIDE).center();
        for events in press(hide) {
            run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state());
        }
        assert!(!page.package.show, "Hide masks it again");
        page.package.show = true;
        run_on(&ctx, route("deps"), &mut page, PAGE, vec![], ws.state());
        assert!(!page.package.show);
    }

    /// Select all and Copy in the masked field send nothing to the clipboard and report
    /// no selection text; with Show on, the copy goes through.
    #[test]
    fn a_masked_passphrase_is_not_copied() {
        const SECRET: &str = "orchid-quartz-7";
        let copied = |show: bool| {
            let mut ws = methods_ws();
            ws.apply_recommended_methods();
            let ctx = ctx();
            let mut page = approved();
            page.package.passphrase.replace(SECRET);
            page.package.show = show;
            let input = pos2(300.0, 565.0);
            let all = Event::Key {
                key: eframe::egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            };
            let mut frames = press(input).to_vec();
            frames.extend([vec![all], vec![Event::Copy], vec![]]);
            let mut leaked = Vec::new();
            for events in frames {
                let (out, _) = run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state());
                for command in out.platform_output.commands {
                    let text = format!("{command:?}");
                    if text.contains(SECRET) {
                        leaked.push(text);
                    }
                }
            }
            leaked
        };
        assert_eq!(copied(false), Vec::<String>::new());
        assert!(
            copied(true).iter().any(|c| c.starts_with("CopyText")),
            "shown, it copies"
        );
    }

    /// Generate and the Secrets checkbox ask the shell; unchecking applies at once.
    #[test]
    fn package_controls_ask() {
        let mut ws = methods_ws();
        ws.apply_recommended_methods();
        let ctx = ctx();
        let mut page = approved();
        let s = package_shapes(&mut page, PAGE);
        let mut intents = Vec::new();
        for at in [text(&s, package::GENERATE).center(), pos2(25.0, 706.0)] {
            for events in press(at) {
                intents
                    .extend(run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state()).1);
            }
        }
        assert_eq!(
            intents,
            [
                Intent::GeneratePassphrase,
                Intent::Confirm(crate::ui::pages::Confirmation::IncludeSecrets)
            ]
        );
        assert!(!page.package.secrets, "only the dialog turns it on");
        page.package.secrets = true;
        let s = package_shapes(&mut page, PAGE);
        text(&s, "Included, encrypted");
        let mut turned_off = false;
        for events in press(pos2(25.0, 706.0)) {
            let (_, asked) = run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state());
            // Only the release asks: turning it off ends the validation run.
            assert!(
                matches!(asked, None | Some(Intent::ResetValidation)),
                "{asked:?}"
            );
            turned_off |= asked == Some(Intent::ResetValidation);
        }
        assert!(turned_off);
        assert!(!page.package.secrets);
        // The selects pick a structure and a compression.
        for at in [pos2(200.0, 347.0), pos2(200.0, 415.0)] {
            for events in press(at) {
                run_on(&ctx, route("package"), &mut page, PAGE, events, ws.state());
            }
        }
        assert_eq!(page.package.structure, package::Structure::Category);
    }

    /// The gate needs a usable name and 12 characters; Thai counts by character.
    #[test]
    fn package_gate_and_strength() {
        let mut page = approved();
        let ws = SimulatedWorkspace::new(1);
        let gate = || Some(package::GATE);
        assert_eq!(blocked("package", &page, ws.state()).as_deref(), gate());
        page.package.passphrase.replace("abcdefghijk");
        assert_eq!(blocked("package", &page, ws.state()).as_deref(), gate());
        page.package.passphrase.replace("abcdefghijkl");
        assert_eq!(blocked("package", &page, ws.state()), None);
        page.package.passphrase.replace("กขคฆงจฉชซฌญฎ");
        assert_eq!(blocked("package", &page, ws.state()), None);
        // Eleven Thai characters are 33 bytes, and still too short.
        page.package.passphrase.replace("กขคฆงจฉชซฌญ");
        assert_eq!(blocked("package", &page, ws.state()).as_deref(), gate());
        for name in ["  ", "a/b", "con:1", "tab\there"] {
            page.package.name = name.into();
            assert_eq!(
                blocked("package", &page, ws.state()).as_deref(),
                gate(),
                "{name:?}"
            );
        }
        page.package.name = "  ".into();
        assert_eq!(page.package.name_problem(), Some(package::NAME_REQUIRED));
        page.package.name = "a|b".into();
        assert_eq!(page.package.name_problem(), Some(package::NAME_INVALID));
        page.package.name = " ok ".into();
        assert_eq!(page.package.name_problem(), None);
        for (pass, score, text) in [
            ("", 0, "No passphrase yet."),
            ("abcdefghijk", 1, "Too short: 11 of 12 characters."),
            ("abcdefghijklmno", 2, "Acceptable. Longer is stronger."),
            ("abcdefghijklmnop", 3, "Strong."),
            ("abcdefghijklmn1!", 4, "Strong."),
            ("abcdefghijklmnopqrst", 4, "Strong."),
            ("abcdefghijklmnopqrs", 3, "Strong."),
            ("abcdefghijklmno1", 3, "Strong."),
            (
                "😀😀😀😀😀😀😀😀😀😀😀",
                1,
                "Too short: 11 of 12 characters.",
            ),
            // Thai letters are symbols to the mockup's ASCII test: with a digit, Strong.
            ("กกกกกกกกกกกกกกก1", 4, "Strong."),
        ] {
            assert_eq!(package::strength(pass), score, "{pass}");
            assert_eq!(package::strength_text(pass), text, "{pass}");
        }
        assert_eq!(
            package::encryption_text(),
            "Sensitive package data is encrypted automatically with AES-256-GCM. The key \
             comes from your passphrase through Argon2id (64 MiB memory, 3 passes, 4 lanes). \
             Encryption cannot be turned off."
        );
    }

    /// Choices made before are dropped with the controls, so the summary describes the
    /// one uncompressed folder that is written.
    #[test]
    fn a_real_workspace_summarizes_the_folder_that_is_written() {
        let mut page = approved();
        let mut ws = methods_ws();
        ws.apply_recommended_methods();
        let mut real = ws.state().clone();
        real.simulated = false;
        page.package.compression = package::Compression::Balanced;
        page.package.structure = package::Structure::Split;
        let ctx = ctx();
        run_on(&ctx, route("package"), &mut page, PAGE, vec![], &real);
        assert_eq!(page.package.structure, package::Structure::Single);
        assert_eq!(page.package.compression, package::Compression::None);
    }

    /// The summary follows the selection, the compression, and the structure.
    #[test]
    fn package_summary_follows_the_choices() {
        let mut page = approved();
        let mut ws = methods_ws();
        ws.apply_recommended_methods();
        ws.set_method("docs", Some(Method::Skip));
        page.package.compression = package::Compression::None;
        page.package.structure = package::Structure::Split;
        let ctx = ctx();
        run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        text(&s, "14 (2 skipped)");
        let size = texts(&s)
            .into_iter()
            .find(|t| t.1.min == pos2(975.0, 252.0))
            .expect("size");
        let estimate = texts(&s)
            .into_iter()
            .find(|t| t.1.min == pos2(975.0, 280.0))
            .expect("estimate");
        assert_eq!(size.0, estimate.0, "no compression");
        let parts = texts(&s)
            .into_iter()
            .find(|t| t.1.min == pos2(975.0, 308.0))
            .expect("parts");
        assert!(parts.0.ends_with(" of up to 4 GB"), "{}", parts.0);
        page.package.structure = package::Structure::Category;
        run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        text(&s, "5 (by category)");
        text(&s, "Lets you restore one category at a time.");
        assert_ne!(size.0, "182.3 GB", "skipped items are not packaged");
        for (structure, mb, want) in [
            (package::Structure::Split, 4096.0, "1 of up to 4 GB"),
            (package::Structure::Split, 4097.0, "2 of up to 4 GB"),
            (package::Structure::Split, 0.0, "1 of up to 4 GB"),
            (package::Structure::Single, 9000.0, "1"),
        ] {
            assert_eq!(package::parts(structure, mb), want);
        }
        for (mb, want) in [
            (1023.4, "1023 MB"),
            (1024.0, "1.0 GB"),
            (126_976.0, "124.0 GB"),
            (1_572_864.0, "1.5 TB"),
        ] {
            assert_eq!(package::format_estimate(mb), want);
        }
        // The help names the trimmed file.
        page.package.name = " ok ".into();
        run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let (out, _) = run_on(&ctx, route("package"), &mut page, PAGE, vec![], ws.state());
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        text(&s, "Saved as ok.mxpkg in the package store.");
    }

    /// Clicks each point in turn on Dependencies at 1152; the intents they raise.
    fn click_deps(ws: &WorkspaceState, clicks: &[Pos2]) -> Vec<Intent> {
        let ctx = ctx();
        let mut page = approved();
        let route = route("deps");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws);
        let mut intents = Vec::new();
        for &at in clicks {
            let [a, b, c] = press(at);
            for events in [a, b, c, vec![]] {
                intents.extend(run_on(&ctx, route, &mut page, PAGE, events, ws).1);
            }
        }
        intents
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Dependencies with the recommended
    /// items selected, WSL 2 skipped and the Build Tools approved.
    #[test]
    fn deps_match_edge_at_1152() {
        let ws = deps_ws();
        let s = deps_shapes(ws.state(), PAGE);
        assert_rect(&s, [980.59, 86.0, 171.41, 32.0]);
        for x in [0.0, 292.0, 584.0, 876.0] {
            assert_rect(&s, [x, 160.0, 276.0, 74.0]);
        }
        for (label, value, x) in [
            ("Detected", "6", 13.0),
            ("Already present", "2", 305.0),
            ("Need a decision", "2", 597.0),
            ("Approved to install", "1", 889.0),
        ] {
            assert_eq!(text(&s, label).min, pos2(x, 173.0), "{label}");
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == value && t.1.min == pos2(x, 191.0));
            assert!(found, "{label} value {value}");
        }
        for (y, h) in [
            (254.0, 110.0),
            (376.0, 92.0),
            (480.0, 92.0),
            (584.0, 92.0),
            (688.0, 92.0),
            (792.0, 92.0),
        ] {
            assert_rect(&s, [0.0, y, 1152.0, h]);
        }
        // The decision: `.seg` 191.38 wide at the right, its buttons 3px down.
        for y in [271.0, 497.0, 601.0, 809.0] {
            assert_rect_within(&s, [943.63, y, 191.38, 32.0], 0.01);
            assert_rect_within(&s, [1087.09, y + 3.0, 44.91, 26.0], 0.01);
        }
        for y in [393.0, 705.0] {
            let none = texts(&s)
                .into_iter()
                .find(|t| t.0 == "No action needed" && t.1.min.y == y)
                .expect("No action needed");
            assert_near(&[none.1.min.x], &[1017.52 + 17.0], 0.02);
        }
        assert_rect(&s, [17.0, 271.0, 32.0, 32.0]);
        // Each state's tile and badge: Missing in `err`, Outdated in `warn`.
        let light = crate::ui::theme::colors::LIGHT;
        for (y, fill) in [
            (271.0, light.err_bg),
            (393.0, light.ok_bg),
            (601.0, light.warn_bg),
        ] {
            let tile = rects(&s)
                .into_iter()
                .find(|r| r.rect.min == pos2(17.0, y) && r.rect.width() == 32.0)
                .expect("tile");
            assert_eq!(tile.fill, fill, "tile at {y}");
        }
        for (label, count) in [("Missing", 3), ("Present", 2), ("Outdated", 1)] {
            assert_eq!(
                texts(&s).iter().filter(|t| t.0 == label).count(),
                count,
                "{label}"
            );
        }
        let name = text(&s, "Windows Subsystem for Linux 2");
        assert_near(
            &[name.min.x, name.min.y, name.width()],
            &[63.0, 271.0, 217.44],
            0.01,
        );
        assert_rect_within(&s, [288.44, 271.0, 60.58, 20.0], 0.05);
        assert_eq!(
            text(&s, "Windows feature plus 240 MB kernel. Restart required.").min,
            pos2(63.0, 293.0)
        );
        assert_eq!(text(&s, "Needed by: Docker Desktop").min, pos2(63.0, 313.0));
        let warning = text(
            &s,
            "If skipped, these items may fail or run with limits: Docker Desktop.",
        );
        assert_eq!(warning.min, pos2(63.0, 331.0));
        // Only the skipped one warns; the approved Build Tools does not.
        assert_eq!(
            texts(&s)
                .iter()
                .filter(|t| t.0.starts_with("If skipped"))
                .count(),
            1
        );
        text(
            &s,
            "Needed by: Rust toolchain (rustup), Python 3.12 + virtualenvs",
        );
        text(&s, "Needed by: PostgreSQL 16");
    }

    /// Edge at 984: the subtitle wraps, the button drops under it, the stats stay four
    /// across, and winget's long "Needed by" wraps to a second line.
    #[test]
    fn deps_match_edge_at_672() {
        let ws = deps_ws();
        let s = deps_shapes(ws.state(), NARROW);
        assert_rect(&s, [0.0, 174.0, 171.41, 32.0]);
        for x in [0.0, 172.0, 344.0, 516.0] {
            assert_rect(&s, [x, 226.0, 156.0, 74.0]);
        }
        for (y, h) in [
            (320.0, 110.0),
            (442.0, 92.0),
            (546.0, 92.0),
            (650.0, 92.0),
            (754.0, 108.0),
            (874.0, 92.0),
        ] {
            assert_rect(&s, [0.0, y, 672.0, h]);
        }
        for y in [337.0, 563.0, 667.0, 891.0] {
            assert_rect_within(&s, [463.63, y, 191.38, 32.0], 0.01);
            assert_rect_within(&s, [466.63, y + 3.0, 138.47, 26.0], 0.01);
        }
        let needs = texts(&s)
            .into_iter()
            .find(|t| t.0.starts_with("Needed by: Visual Studio Code"))
            .expect("winget's needs");
        // Its own order, Docker before Python, as Edge lists them.
        assert_eq!(
            needs.0,
            "Needed by: Visual Studio Code, Git for Windows, Node.js (nvm-windows), \
             Rust toolchain (rustup), Docker Desktop, Python 3.12 + virtualenvs"
        );
        assert_near(&[needs.1.min.y, needs.1.height()], &[813.0, 32.0], 0.01);
        assert!(needs.1.width() <= 460.52);
    }

    /// The decisions raise their intents once; Approve all asks for the pending ones
    /// and is off with none left.
    #[test]
    fn deps_controls_ask_once() {
        let ws = deps_ws();
        let approve = pos2(1066.0, 102.0);
        assert_eq!(
            click_deps(ws.state(), &[approve]),
            [Intent::ApproveDependencies(vec![
                "vcredist".into(),
                "pgext".into()
            ])]
        );
        // WSL 2's Install, the Build Tools' Skip, the redistributable's Install; picking
        // the decision already made asks nothing.
        let intents = click_deps(
            ws.state(),
            &[
                pos2(1015.0, 287.0),
                pos2(1109.0, 513.0),
                pos2(1015.0, 617.0),
                pos2(1109.0, 287.0),
                pos2(1015.0, 513.0),
            ],
        );
        assert_eq!(
            intents,
            [
                Intent::SetDependency("wsl2".into(), Decision::Install),
                Intent::SetDependency("vsbuild".into(), Decision::Skip),
                Intent::SetDependency("vcredist".into(), Decision::Install),
            ]
        );
        let mut all = deps_ws();
        all.approve_dependencies(&["vcredist".into(), "pgext".into()]);
        assert!(click_deps(all.state(), &[approve]).is_empty());
    }

    /// "No action needed" with its check is 117.48 wide, as in Edge.
    #[test]
    fn deps_no_action_width_matches_edge() {
        let ctx = ctx();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let w = deps::no_action_width(ui);
            assert!((w - 117.48).abs() <= 0.02, "{w}");
        });
        out.textures_delta.clear();
    }

    /// Nothing that needs a dependency: the empty state; the gate counts the pending.
    #[test]
    fn deps_without_needs_and_the_gate() {
        let mut ws = methods_ws();
        ws.set_method("pg", None);
        let s = deps_shapes(SimulatedWorkspace::new(1).state(), PAGE);
        text(&s, deps::NONE_TITLE);
        text(
            &s,
            "The selected items do not need extra runtimes. You can continue.",
        );
        assert_eq!(
            texts(&s).iter().filter(|t| t.0 == "0").count(),
            4,
            "the four stats"
        );
        assert!(texts(&s).iter().all(|t| t.0 != deps::INSTALL));
        let page = approved();
        assert_eq!(
            blocked("deps", &page, SimulatedWorkspace::new(1).state()),
            None
        );
        assert_eq!(
            blocked("deps", &page, ws.state()).as_deref(),
            Some("4 dependencies need your decision.")
        );
        ws.approve_dependencies(&["wsl2".into(), "vsbuild".into(), "vcredist".into()]);
        let s = deps_shapes(ws.state(), PAGE);
        let approved = texts(&s)
            .into_iter()
            .find(|t| t.1.min == pos2(889.0, 191.0))
            .expect("Approved to install");
        assert_eq!(approved.0, "3");
        assert_eq!(
            blocked("deps", &page, ws.state()).as_deref(),
            Some("1 dependency needs your decision.")
        );
        // Skipping PostgreSQL drops PostGIS: nothing is left to decide.
        ws.set_method("pg", Some(Method::Skip));
        assert_eq!(blocked("deps", &page, ws.state()), None);
    }

    /// Clicks each point in turn on Migration Methods (one idle frame after each, so a
    /// popup opens); returns the intents asked for.
    fn click_methods(ws: &WorkspaceState, clicks: &[Pos2]) -> Vec<Intent> {
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let route = route("methods");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws);
        let mut intents = Vec::new();
        for &at in clicks {
            let [a, b, c] = press(at);
            for events in [a, b, c, vec![]] {
                intents.extend(run_on(&ctx, route, &mut page, PAGE, events, ws).1);
            }
        }
        intents
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Methods with the recommended items
    /// selected, Visual Studio Code reinstalled and PostgreSQL skipped.
    #[test]
    fn methods_match_edge_at_1152() {
        let ws = methods_ws();
        let s = methods_shapes(ws.state(), PAGE);
        assert_rect_within(&s, [888.92, 86.0, 263.08, 32.0], 0.05);
        assert_rect(&s, [0.0, 160.0, 1152.0, 62.0]);
        assert_rect(&s, [0.0, 242.0, 1152.0, 903.0]);
        // Columns from max-content: egui's glyph widths move them by a fraction.
        for (label, x) in [
            ("Item", 13.0),
            ("Recommended", 270.2),
            ("Method", 475.67),
            ("What will happen", 799.58),
        ] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == label && (t.1.min.x - x).abs() <= 0.15 && t.1.min.y == 251.0);
            assert!(found, "{label} at {x}");
        }
        for y in [
            294.0, 353.0, 410.0, 467.0, 524.0, 581.0, 640.0, 699.0, 756.0, 813.0, 870.0, 937.0,
            1004.0, 1061.0,
        ] {
            assert_rect_within(&s, [475.67, y, 299.91, 32.0], 0.25);
        }
        let name = text(&s, "Visual Studio Code");
        assert_near(&[name.min.x, name.min.y], &[13.0, 292.0], 0.1);
        text(&s, "Application · 412 MB");
        let note = text(&s, method_note(Method::Reinstall));
        assert_near(&[note.min.y, note.width()], &[290.0, 308.38], 0.1);
        text(&s, method_note(Method::Skip));
        assert_eq!(
            texts(&s)
                .iter()
                .filter(|t| t.0 == "Choose a method to see what will happen.")
                .count(),
            12
        );
        let footer = text(&s, "2 of 14 methods chosen");
        assert_near(&[footer.min.x, footer.min.y], &[17.0, 1116.0], 0.1);
        let hint = text(
            &s,
            "Items set to “Skip this item” are kept in the report as Skipped.",
        );
        assert_near(&[hint.max.x, hint.min.y], &[1135.0, 1117.0], 0.1);
    }

    /// Edge at 984: the columns shrink, names, captions and notes wrap, and each row's
    /// height follows its tallest cell, the select centered in it.
    #[test]
    fn methods_match_edge_at_672() {
        let ws = methods_ws();
        let s = methods_shapes(ws.state(), NARROW);
        assert_rect_within(&s, [0.0, 174.0, 263.08, 32.0], 0.05);
        assert_rect(&s, [0.0, 226.0, 672.0, 80.0]);
        assert_rect(&s, [0.0, 326.0, 672.0, 1703.0]);
        for y in [
            418.0, 539.0, 654.0, 783.0, 912.0, 1027.0, 1138.0, 1255.0, 1362.0, 1469.0, 1582.0,
            1705.0, 1822.0, 1923.0,
        ] {
            assert_rect_within(&s, [324.33, y, 207.66, 32.0], 0.05);
        }
        assert_rect_within(&s, [118.86, 424.5, 168.36, 20.0], 0.05);
        // The note wraps where Edge wraps it: six lines in the 103px column.
        let note = text(&s, method_note(Method::Reinstall));
        assert_near(
            &[note.min.x, note.min.y, note.height()],
            &[555.98, 374.0, 120.0],
            0.05,
        );
        let python = text(&s, "Python 3.12 + virtualenvs");
        assert_near(&[python.height()], &[60.0], 0.0);
        let footer = text(&s, "2 of 14 methods chosen");
        assert_near(&[footer.min.y], &[2000.0], 0.1);
        let hint = text(
            &s,
            "Items set to “Skip this item” are kept in the report as Skipped.",
        );
        assert_near(&[hint.min.x, hint.min.y], &[307.92, 2001.0], 0.05);
    }

    /// Each row offers its own methods, the recommended one marked; the last column
    /// says what the chosen one does.
    #[test]
    fn methods_offer_only_what_works() {
        let ws = methods_ws();
        let item = |id: &str| {
            ws.state()
                .items
                .iter()
                .find(|i| i.id == id)
                .expect("in the catalog")
        };
        assert_eq!(
            methods::options(item("git")),
            [
                "Choose a method…",
                "Reinstall + restore settings (recommended)",
                "Export / import configuration",
                "Skip this item",
            ]
        );
        assert_eq!(
            methods::options(item("pg"))[1..2],
            ["Dump & restore data (recommended)"]
        );
        for (m, start) in [
            (Method::Export, "Exports configuration"),
            (Method::Copy, "Copies files"),
            (Method::Dump, "Creates a consistent dump"),
            (Method::Guided, "MigrateX gives a step-by-step"),
            (Method::Skip, "Nothing is done"),
            (Method::Reinstall, "Installs the current version"),
        ] {
            assert!(method_note(m).starts_with(start), "{m:?}");
        }
    }

    /// Apply asks once, only while a row is unset; picking from a row's menu sets that
    /// row's method, and "Choose a method…" clears it.
    #[test]
    fn methods_controls_ask_once() {
        let ws = methods_ws();
        let apply = pos2(1020.0, 102.0);
        assert_eq!(
            click_methods(ws.state(), &[apply]),
            [Intent::ApplyRecommendedMethods]
        );
        let mut all = methods_ws();
        all.apply_recommended_methods();
        assert!(click_methods(all.state(), &[apply]).is_empty());
        // Git's select (second row), then the entry in its menu.
        let ctx = ctx();
        let mut page = MigrationPage::default();
        let route = route("methods");
        run_on(&ctx, route, &mut page, PAGE, vec![], ws.state());
        for events in press(pos2(600.0, 369.0)) {
            run_on(&ctx, route, &mut page, PAGE, events, ws.state());
        }
        let (out, _) = run_on(&ctx, route, &mut page, PAGE, vec![], ws.state());
        let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        // The menu, under the select (the same label is also a Recommended badge).
        let export = texts(&shapes)
            .into_iter()
            .find(|t| t.0 == "Export / import configuration" && t.1.min.x > 475.0)
            .expect("menu entry");
        let mut intents = Vec::new();
        for events in press(export.1.center()) {
            intents.extend(run_on(&ctx, route, &mut page, PAGE, events, ws.state()).1);
        }
        assert_eq!(
            intents,
            [Intent::SetMethod("git".into(), Some(Method::Export))]
        );
        // Visual Studio Code is set; its menu's first entry unsets it.
        for events in press(pos2(600.0, 310.0)) {
            run_on(&ctx, route, &mut page, PAGE, events, ws.state());
        }
        let (out, _) = run_on(&ctx, route, &mut page, PAGE, vec![], ws.state());
        let shapes: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        let choose = texts(&shapes)
            .into_iter()
            // The menu's first entry, between the select (to 326) and Git's row label.
            .find(|t| t.0 == "Choose a method…" && t.1.min.y > 326.0 && t.1.min.y < 352.0)
            .expect("menu entry");
        let mut intents = Vec::new();
        for events in press(choose.1.center()) {
            intents.extend(run_on(&ctx, route, &mut page, PAGE, events, ws.state()).1);
        }
        assert_eq!(intents, [Intent::SetMethod("vscode".into(), None)]);
    }

    /// Nothing selected: the empty state's button goes back to Item Selection, and the
    /// footer counts the rows still unset.
    #[test]
    fn methods_without_items_and_the_gate() {
        let none = SimulatedWorkspace::new(1);
        let s = methods_shapes(none.state(), PAGE);
        text(&s, "No items selected");
        text(&s, "Go back and select the items to migrate.");
        let back = text(&s, methods::BACK_TO_ITEMS);
        assert_eq!(
            click_methods(none.state(), &[back.center()]),
            [Intent::Go(route("items"))]
        );
        assert!(texts(&s).iter().all(|t| t.0 != "Item"));
        let page = MigrationPage::default();
        assert_eq!(blocked("methods", &page, none.state()), None);
        let mut ws = methods_ws();
        assert_eq!(
            blocked("methods", &page, ws.state()).as_deref(),
            Some("12 selected items still need a migration method.")
        );
        ws.apply_recommended_methods();
        assert_eq!(blocked("methods", &page, ws.state()), None);
        ws.set_method("git", None);
        assert_eq!(
            blocked("methods", &page, ws.state()).as_deref(),
            Some("1 selected item still need a migration method.")
        );
    }

    /// Edge, `Main.dc.html` in the wizard at 1464 on Items, nothing selected: the header
    /// actions under the subtitle, the toolbar on three lines, and the table by name.
    #[test]
    fn items_match_edge_at_1152() {
        let ws = SimulatedWorkspace::new(1);
        let s = items_shapes(ws.state(), PAGE, ItemsView::default());
        assert_rect(&s, [0.0, 156.0, 178.4, 32.0]);
        assert_rect(&s, [186.4, 156.0, 118.9, 32.0]);
        assert_rect(&s, [0.0, 208.0, 280.0, 32.0]);
        for (x, w) in [
            (0.0, 56.61),
            (62.61, 106.44),
            (175.05, 141.75),
            (322.8, 92.23),
            (421.03, 115.56),
            (542.59, 84.41),
            (633.0, 111.5),
            (750.5, 80.67),
            (837.17, 96.06),
            (939.23, 78.09),
        ] {
            assert_rect_within(&s, [x, 248.0, w, 26.0], CHIP_DRIFT);
        }
        assert_rect(&s, [51.3, 282.0, 123.0, 32.0]);
        assert_near(
            &[text(&s, "Support").min.x, text(&s, "Support").min.y],
            &[0.0, 288.0],
            0.1,
        );
        assert_rect(&s, [0.0, 334.0, 1152.0, 1049.0]);
        for (label, x) in [("Category", 453.3), ("Version", 630.1), ("Support", 904.9)] {
            let found = texts(&s).into_iter().any(|t| {
                t.0 == label && (t.1.min.x - x).abs() <= 0.1 && (t.1.min.y - 345.0).abs() <= 1.0
            });
            assert!(found, "{label} at {x}");
        }
        assert_rect(&s, [13.0, 344.0, 16.0, 16.0]);
        assert_rect(&s, [13.0, 393.0, 16.0, 16.0]);
        assert_rect(&s, [13.0, 1305.0, 16.0, 16.0]);
        let first = text(&s, "Adobe Photoshop 2024");
        assert_near(&[first.min.x, first.min.y], &[53.0, 385.0], 0.1);
        assert_near(
            &[text(&s, "Windows Terminal settings").min.y],
            &[1297.0],
            0.1,
        );
        let footer = text(&s, "0 selected · 0 MB to transfer (before compression)");
        assert_near(&[footer.min.x, footer.min.y], &[17.0, 1354.0], 0.1);
        let hint = text(&s, "Select at least one item to continue.");
        assert_near(&[hint.max.x, hint.min.y], &[1135.0, 1355.0], 0.1);
        assert_eq!(
            row_names(&s, ws.state()),
            [
                "Adobe Photoshop 2024",
                "Docker Desktop",
                "Documents (เอกสารงาน)",
                "Git for Windows",
                "Google Chrome profile",
                "LegacyERP Client 7.1",
                "Microsoft 365 Apps",
                "Node.js (nvm-windows)",
                "NVIDIA Graphics Driver",
                "PostgreSQL 16",
                "PowerShell profile + environment variables",
                r"Projects (D:\Dev)",
                "Python 3.12 + virtualenvs",
                "Rust toolchain (rustup)",
                "SSH keys and known_hosts",
                "Visual Studio Code",
                "Windows Terminal settings",
            ]
        );
    }

    /// Edge at 984: the actions lower, the chips on two lines, and the Support filter
    /// at the end of its line (`.sp` wrapped with it); the narrow table wraps names.
    #[test]
    fn items_match_edge_at_672() {
        let ws = SimulatedWorkspace::new(1);
        let s = items_shapes(ws.state(), NARROW, ItemsView::default());
        assert_rect(&s, [0.0, 174.0, 178.4, 32.0]);
        assert_rect(&s, [0.0, 226.0, 280.0, 32.0]);
        assert_rect_within(&s, [542.61, 266.0, 84.41, 26.0], CHIP_DRIFT);
        assert_rect(&s, [0.0, 298.0, 111.5, 26.0]);
        assert_rect_within(&s, [306.25, 298.0, 78.09, 26.0], CHIP_DRIFT);
        assert_rect(&s, [549.0, 332.0, 123.0, 32.0]);
        assert_rect(&s, [0.0, 384.0, 672.0, 1301.0]);
        // Shrunk toward min-content (each column's widest word); egui's glyph widths
        // differ from Edge's by a fraction, so the columns land within half a pixel.
        for (label, x) in [("Category", 213.25), ("Version", 322.17)] {
            let found = texts(&s)
                .into_iter()
                .any(|t| t.0 == label && (t.1.min.x - x).abs() <= 0.5);
            assert!(found, "{label} at {x}");
        }
        let hint = text(&s, "Select at least one item to continue.");
        assert_near(&[hint.max.x, hint.min.y], &[655.0, 1657.0], 0.1);
    }

    /// Selected rows fill `surface2` (`tr.sel`); the footer counts them and their size,
    /// and Clear selection is enabled.
    #[test]
    fn items_show_the_selection() {
        let ws = picked(&["vscode", "pg"]);
        let s = items_shapes(ws.state(), PAGE, ItemsView::default());
        text(&s, "2 selected · 18.4 GB to transfer (before compression)");
        text(&s, "Next: choose a method for each selected item.");
        // PostgreSQL 16 is the tenth row, Visual Studio Code the sixteenth.
        for y in [888.5, 1230.5] {
            let row = rects(&s)
                .into_iter()
                .find(|r| (r.rect.min.y - y).abs() <= 1.0 && r.rect.width() > 1000.0)
                .unwrap_or_else(|| panic!("no row fill at {y}"));
            assert_eq!(row.fill, crate::ui::theme::colors::LIGHT.surface2);
        }
        let none = SimulatedWorkspace::new(1);
        let clear =
            |ws: &WorkspaceState| click_items(ws, ItemsView::default(), pos2(245.0, 172.0)).0;
        assert_eq!(clear(ws.state()), Some(Intent::ClearSelection));
        assert_eq!(clear(none.state()), None);
        text(&s, CLEAR);
    }

    /// Every control asks once: the row and header checkboxes, the header buttons, sort,
    /// chips, and the name and chevron that open the details.
    #[test]
    fn items_controls_ask_once() {
        let none = SimulatedWorkspace::new(1);
        let ws = none.state();
        let view = ItemsView::default;
        let at = |x, y| pos2(x, y);
        assert_eq!(
            click_items(ws, view(), at(21.0, 401.0)).0,
            Some(Intent::ToggleItem("ps".into()))
        );
        // LegacyERP Client 7.1, sixth, is locked.
        assert_eq!(click_items(ws, view(), at(21.0, 686.0)).0, None);
        let Some(Intent::SetSelected(ids, true)) = click_items(ws, view(), at(21.0, 352.0)).0
        else {
            panic!("the header checkbox selects");
        };
        assert_eq!(ids.len(), 15);
        assert!(!ids.iter().any(|id| id == "legacy" || id == "nvidia"));
        assert_eq!(
            click_items(ws, view(), at(80.0, 172.0)).0,
            Some(Intent::SelectRecommended)
        );
        let (_, v) = click_items(ws, view(), at(70.0, 355.0));
        assert_eq!(
            v.sort,
            Sort {
                key: SortKey::Name,
                descending: true
            }
        );
        let (_, v) = click_items(ws, view(), at(860.0, 355.0));
        assert_eq!(
            v.sort,
            Sort {
                key: SortKey::Size,
                descending: true
            }
        );
        let (_, v) = click_items(ws, view(), at(110.0, 261.0));
        assert_eq!(v.category, 1);
        let (_, v) = click_items(ws, view(), at(80.0, 395.0));
        assert_eq!(v.open.as_deref(), Some("ps"));
        let (_, v) = click_items(ws, view(), at(1123.0, 403.0));
        assert_eq!(v.open.as_deref(), Some("ps"));
    }

    /// Filters by category, support and name or publisher; sorts by name or size.
    #[test]
    fn items_filter_and_sort() {
        let ws = SimulatedWorkspace::new(1);
        let items = &ws.state().items;
        let ids = |view: ItemsView| -> Vec<&str> {
            visible(items, &view)
                .into_iter()
                .map(|i| items[i].id.as_str())
                .collect()
        };
        let view = |category, support, query: &str, sort| ItemsView {
            query: query.to_owned(),
            category,
            support,
            sort,
            open: None,
        };
        let by_name = Sort::default();
        assert_eq!(ids(view(3, 0, "", by_name)), ["pg"]);
        assert_eq!(ids(view(0, 3, "", by_name)), ["legacy", "nvidia"]);
        assert_eq!(
            ids(view(0, 0, "  MICROSOFT ", by_name)),
            ["office", "vscode", "terminal"]
        );
        assert_eq!(ids(view(1, 2, "", by_name)), ["ps", "docker", "office"]);
        assert_eq!(ids(view(1, 1, "", by_name)), ["git", "vscode"]);
        let size = |descending| Sort {
            key: SortKey::Size,
            descending,
        };
        assert_eq!(ids(view(8, 0, "", size(true))), ["projects", "docs"]);
        assert_eq!(ids(view(8, 0, "", size(false))), ["docs", "projects"]);
        let name_down = Sort {
            key: SortKey::Name,
            descending: true,
        };
        assert_eq!(ids(view(2, 0, "", name_down)), ["rust", "python", "node"]);
        assert!(ids(view(0, 0, "zzz", by_name)).is_empty());
    }

    /// No match: the header row stays, then the empty state whose button clears the
    /// filters.
    #[test]
    fn items_empty_state_clears_the_filters() {
        let ws = SimulatedWorkspace::new(1);
        let view = ItemsView {
            query: "zzz".into(),
            category: 2,
            support: 1,
            ..ItemsView::default()
        };
        let s = items_shapes(ws.state(), PAGE, view.clone());
        let title = text(&s, NO_MATCH);
        text(&s, "Name");
        let button = text(&s, "Clear filters");
        let (intent, after) = click_items(ws.state(), view, button.center());
        assert_eq!(intent, None);
        assert_eq!(after, ItemsView::default());
        assert!(title.min.y > 374.0);
    }

    /// Edge at 1464 with the PostgreSQL 16 details open: the 460px drawer at the window's
    /// right edge, its header, body, and footer.
    #[test]
    fn items_drawer_matches_edge() {
        let ws = SimulatedWorkspace::new(1);
        let view = || ItemsView {
            open: Some("pg".into()),
            ..ItemsView::default()
        };
        let s = items_shapes(ws.state(), PAGE, view());
        // The window is 1464 wide here (Edge's was 1440): x from its right edge.
        let right = PAGE + SHELL_AROUND_PAGE;
        let left = right - 460.0;
        assert_rect(&s, [left + 17.0, 16.0, 32.0, 32.0]);
        let name = text(&s, "PostgreSQL 16");
        let names = texts(&s)
            .into_iter()
            .filter(|t| t.0 == "PostgreSQL 16" && (t.1.min.x - (left + 57.0)).abs() <= 0.1)
            .count();
        assert_eq!(names, 1, "{name:?}");
        let caption = text(&s, "PostgreSQL Global Dev. Group · 16.3");
        assert_near(&[caption.min.y], &[34.0], 0.1);
        assert_rect(&s, [left + 17.0, 81.0, 52.3, 20.0]);
        assert_rect(&s, [left + 17.0, 117.0, 427.0, 62.0]);
        for (label, y) in [
            ("Category", 208.0),
            ("Available methods", 264.0),
            ("Recommended", 312.0),
        ] {
            let found = texts(&s).into_iter().any(|t| {
                t.0 == label
                    && (t.1.min.x - (left + 17.0)).abs() <= 0.1
                    && (t.1.min.y - y).abs() <= 0.1
            });
            assert!(found, "{label} at {y}");
        }
        let methods = text(&s, "Dump & restore data, Guided manual install");
        assert_near(&[methods.min.x, methods.min.y], &[left + 193.0, 264.0], 0.1);
        let note = text(
            &s,
            "The recommendation is a suggestion. You choose the method for each item in the next step.",
        );
        assert_near(&[note.min.y], &[361.0], 0.1);
        assert_rect(&s, [right - 16.0 - 126.7, 3000.0 - 44.0, 126.7, 32.0]);
        assert_rect(&s, [right - 212.0, 3000.0 - 44.0, 61.3, 32.0]);
        text(&s, "Add to selection");

        let primary = pos2(right - 60.0, 3000.0 - 28.0);
        let ctx = ctx();
        let mut page = MigrationPage {
            items: view(),
            ..MigrationPage::default()
        };
        run_on(&ctx, route("items"), &mut page, PAGE, vec![], ws.state());
        let mut asked = Vec::new();
        for events in press(primary) {
            asked.extend(run_on(&ctx, route("items"), &mut page, PAGE, events, ws.state()).1);
        }
        assert_eq!(asked, [Intent::ToggleItem("pg".into())]);
        for events in press(pos2(right - 180.0, 3000.0 - 28.0)) {
            run_on(&ctx, route("items"), &mut page, PAGE, events, ws.state());
        }
        assert_eq!(page.items.open, None, "Close closes");
        // The header's `.icon-btn` (32 square at 1392,16 in Edge) closes too.
        page.items = view();
        run_on(&ctx, route("items"), &mut page, PAGE, vec![], ws.state());
        for events in press(pos2(right - 20.0, 20.0)) {
            run_on(&ctx, route("items"), &mut page, PAGE, events, ws.state());
        }
        assert_eq!(page.items.open, None, "the header's close button closes");

        let picked = picked(&["pg"]);
        let s = items_shapes(picked.state(), PAGE, view());
        text(&s, "Remove from selection");
        let locked = ItemsView {
            open: Some("legacy".into()),
            ..ItemsView::default()
        };
        let s = items_shapes(ws.state(), PAGE, locked.clone());
        text(&s, "Cannot be migrated");
        let mut page = MigrationPage {
            items: locked,
            ..MigrationPage::default()
        };
        run_on(&ctx, route("items"), &mut page, PAGE, vec![], ws.state());
        for events in press(primary) {
            let asked = run_on(&ctx, route("items"), &mut page, PAGE, events, ws.state()).1;
            assert_eq!(asked, None, "a locked item cannot be added");
        }
        text(&s, "None");
        text(&s, "Not available");
    }

    /// Continue waits for a selection; the step's filters start over once the wizard
    /// leaves it.
    #[test]
    fn items_gate_continue_and_reset_their_view() {
        let ws = SimulatedWorkspace::new(1);
        let page = MigrationPage::default();
        assert_eq!(
            blocked("items", &page, ws.state()).as_deref(),
            Some("Select at least one item to migrate.")
        );
        assert_eq!(
            blocked("items", &page, picked(&["git"]).state()).as_deref(),
            None
        );
        let ctx = ctx();
        let mut page = MigrationPage {
            items: ItemsView {
                category: 3,
                ..ItemsView::default()
            },
            ..MigrationPage::default()
        };
        run_on(&ctx, route("items"), &mut page, PAGE, vec![], ws.state());
        assert_eq!(page.items.category, 3);
        run_on(&ctx, route("methods"), &mut page, PAGE, vec![], ws.state());
        assert_eq!(page.items, ItemsView::default());
        text(
            &items_shapes(ws.state(), PAGE, ItemsView::default()),
            RECOMMENDED,
        );
    }

    /// The fill of the painted rect at `[x, y, width, height]`.
    fn fill_at(shapes: &[Shape], at: [f32; 4]) -> Color32 {
        rects(shapes)
            .into_iter()
            .find(|r| {
                let r = r.rect;
                [r.min.x, r.min.y, r.width(), r.height()]
                    .iter()
                    .zip(at)
                    .all(|(a, e)| (a - e).abs() <= 0.1)
            })
            .unwrap_or_else(|| panic!("no rect {at:?}"))
            .fill
    }

    /// The Progress fill is warn while paused and when done with a warning; a running
    /// check's badge is `b-info` on a plain tile.
    #[test]
    fn diagnostics_tones_follow_the_run() {
        use crate::ui::theme::colors::LIGHT;
        let s = diag_shapes(RunStatus::Blocked, PAGE);
        assert_eq!(
            fill_at(&s, [890.0, 370.0, 124.0, 4.0]),
            Tone::Warn.solid(&LIGHT)
        );
        let s = diag_shapes(RunStatus::Done, PAGE);
        assert_eq!(
            fill_at(&s, [890.0, 230.0, 248.0, 4.0]),
            Tone::Warn.solid(&LIGHT)
        );
        let s = diag_shapes(RunStatus::Running, PAGE);
        // Two checks passed: the third runs, at 322 + 2 * 62.
        assert_eq!(fill_at(&s, [17.0, 446.0, 28.0, 28.0]), LIGHT.mute_bg);
        let badge = rects(&s)
            .into_iter()
            .find(|r| r.rect.min.y == 446.0 && r.rect.max.x == 1135.0)
            .expect("badge");
        assert_eq!(badge.fill, Tone::Info.colors(&LIGHT).1);
        text(&s, "Checking…");
    }

    #[test]
    fn diagnostics_buttons_ask_the_workspace() {
        let ws = diagnosed(RunStatus::Idle);
        let (_, intent) = click_diag(ws.state(), pos2(1080.0, 102.0));
        assert_eq!(intent, Some(Intent::StartDiagnostics("d1".into())));
        let ws = diagnosed(RunStatus::Blocked);
        let (_, intent) = click_diag(ws.state(), pos2(120.0, 253.0));
        assert_eq!(intent, Some(Intent::GrantElevation));
        let ws = diagnosed(RunStatus::Done);
        let (_, intent) = click_diag(ws.state(), pos2(950.0, 102.0));
        assert_eq!(intent, Some(Intent::StartDiagnostics("d1".into())));
        let (out, intent) = click_diag(ws.state(), pos2(1080.0, 102.0));
        assert_eq!(intent, Some(Intent::Inform(COPIED)));
        assert!(
            out.platform_output
                .commands
                .contains(&OutputCommand::CopyText(
                "Diagnostics for WORKSTATION-OLD: 6 passed, 1 warning. Read-only run, simulated."
                    .into()
            ))
        );
        // Nothing to press while the run goes on.
        let ws = diagnosed(RunStatus::Running);
        assert_eq!(click_diag(ws.state(), pos2(1080.0, 102.0)).1, None);
    }

    /// `diagGate`: Continue waits for a finished run.
    #[test]
    fn diagnostics_gate_continue() {
        let ctx = ctx();
        for (status, reason) in [
            (
                RunStatus::Idle,
                Some("Run the read-only diagnostics to continue."),
            ),
            (
                RunStatus::Blocked,
                Some("Permission required: grant elevation to finish diagnostics."),
            ),
            (RunStatus::Running, Some("Diagnostics are running…")),
            (RunStatus::Done, None),
        ] {
            let ws = diagnosed(status);
            let mut page = approved();
            page.max_step = 1;
            let (s, _, _) = foot_on(
                &ctx,
                route("diagnostics"),
                &mut page,
                PAGE,
                vec![],
                ws.state(),
            );
            match reason {
                Some(r) => {
                    text(&s, r);
                }
                None => assert!(texts(&s).iter().all(|t| !t.0.starts_with("Run the"))),
            }
            let [a, b, c] = press(pos2(1070.0, 872.0));
            for e in [a, b] {
                foot_on(&ctx, route("diagnostics"), &mut page, PAGE, e, ws.state());
            }
            let (_, _, go) = foot_on(&ctx, route("diagnostics"), &mut page, PAGE, c, ws.state());
            let expected = reason.is_none().then(|| Intent::Go(route("scan")));
            assert_eq!(go, expected, "{status:?}");
        }
    }

    #[test]
    fn reset_starts_over() {
        let mut page = approved();
        page.max_step = 3;
        page.reset();
        page.seed(SimulatedWorkspace::new(1).state());
        assert_eq!(page.max_step, 0);
        assert!(!page.choice.agent_approved());
        assert_eq!(page.choice.destination.as_deref(), Some("d3"));
    }
}
