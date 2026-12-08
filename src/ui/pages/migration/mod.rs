//! The migration wizard (`Main.dc.html` `wiz`): the stepper above each step, the
//! `.foot` bar under the content, and the steps. New Migration is ported
//! (`NewMigration.dc.html`); the other steps are PLACEHOLDER cards whose Continue stays
//! disabled, so no step is reached before the ones it depends on exist (roadmap item 1).

mod start;

use eframe::egui::{Align, Id, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use crate::application::services::workspace::{DeviceRole, WorkspaceState};
use crate::application::use_cases::choose_devices::{DeviceChoice, SetupBlocker};
use crate::ui::components::badge::Tone;
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::form::{self, Step, StepGroup, StepState};
use crate::ui::components::surface;
use crate::ui::navigation::{Page, Route, STEPS};
use crate::ui::pages::Intent;
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1_5, SPACE_3, SPACE_6};
use crate::ui::theme::typography::TextSpec;

/// `.foot{padding:12px 24px;gap:12px;border-top:1px}` around 32px buttons.
const FOOT_PAD_Y: f32 = SPACE_3;
const FOOT_PAD_X: f32 = SPACE_6;
const FOOT_GAP: f32 = SPACE_3;
const FOOT_BORDER: f32 = 1.0;
/// The footer's icons, `size="14"`.
const FOOT_ICON: f32 = 14.0;
/// `.row.faint{font-size:12px}` on the inherited 20px line.
const REASON_TEXT: TextSpec = TextSpec::new(12.0, 20.0, 400.0);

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
    /// Whether `choice` has its first picks (`freshW`): the first source and the first
    /// destination in the workspace.
    seeded: bool,
}

impl MigrationPage {
    /// Starts over (`newMigration`): no approval, back to the first step's picks.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Catches up with the route shown: reaching a step by any route counts (`nav`
    /// raises `maxStep`), and the first picks are made once.
    fn sync(&mut self, route: Route, ws: &WorkspaceState) {
        if let Some(index) = step_index(route.sub) {
            self.max_step = self.max_step.max(index);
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

    /// Goes to step `index`, which counts as reached (`A.step`, `A.next`).
    fn go(&mut self, index: usize) -> Intent {
        self.max_step = self.max_step.max(index);
        Intent::Go(Route::new(Page::Migration, STEPS[index].key))
    }
}

/// The index of a step key.
pub fn step_index(key: &str) -> Option<usize> {
    STEPS.iter().position(|s| s.key == key)
}

/// The stepper shows on every step but Recovery.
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
                _ if i > page.max_step => StepState::Locked,
                _ => StepState::Todo,
            };
            Step {
                n: if state == StepState::Done {
                    "✓"
                } else {
                    &numbers[i]
                },
                label: s.label,
                state,
                title: if state == StepState::Locked {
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
fn blocked(key: &str, page: &MigrationPage, ws: &WorkspaceState) -> Option<&'static str> {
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
        _ => Some(NOT_BUILT),
    }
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
    let text = reason.map_or_else(|| format!("Ready. Next: {}", next.title), str::to_owned);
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
        .enabled(index > 0)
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
        intent = Some(Intent::Inform(SAVE_DRAFT_TOAST));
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
    use eframe::egui::{
        Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, ThemePreference,
    };

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{assert_near, rects, text, texts};

    /// The 1152px page at the 1440 window (Edge: `board_probe.py Main.dc.html … 1464`).
    const PAGE: f32 = 1152.0;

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
        let ws = SimulatedWorkspace::new(1);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0));
        let input = RawInput {
            screen_rect: Some(screen),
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
            intent = show(&mut col, route, page, ws.state());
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
        let ws = SimulatedWorkspace::new(1);
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 900.0));
        let input = RawInput {
            screen_rect: Some(area),
            events,
            ..Default::default()
        };
        let mut result = (0.0, None);
        let mut out = ctx.run_ui(input, |ui| {
            result = footer(ui, area, route, page, ws.state());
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
        let found = rects(shapes).into_iter().any(|r| {
            let r = r.rect;
            [r.min.x, r.min.y, r.width(), r.height()]
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() <= 0.1)
        });
        assert!(found, "no rect {expected:?}");
    }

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
    #[test]
    fn steps_not_built_cannot_be_continued() {
        let ctx = ctx();
        let mut page = approved();
        page.max_step = 1;
        let (s, _, _) = foot(&ctx, route("diagnostics"), &mut page, vec![]);
        text(&s, NOT_BUILT);
        text(&s, "Continue to Scan");
        assert_eq!(
            click_foot(&ctx, route("diagnostics"), &mut page, pos2(1070.0, 872.0)),
            None
        );
        assert_eq!(
            click_foot(&ctx, route("diagnostics"), &mut page, pos2(60.0, 872.0)),
            Some(Intent::Go(start()))
        );
        assert_eq!(page.max_step, 1);
        let (s, _, _) = foot(&ctx, route("verify"), &mut page, vec![]);
        text(&s, "Continue to Results");
        assert!(!has_footer(route("results")) && !has_footer(route("confirm")));
        assert!(!has_footer(route("recovery")) && has_footer(route("verify")));
    }

    #[test]
    fn blocked_reasons_follow_the_choice() {
        let ws = SimulatedWorkspace::new(1);
        let mut page = approved();
        assert_eq!(blocked("start", &page, ws.state()), None);
        page.choice.destination = Some("d1".into());
        assert_eq!(
            blocked("start", &page, ws.state()),
            Some("Source and destination must be different devices.")
        );
        page.choice.source = Some("d2".into());
        page.choice.destination = Some("d3".into());
        assert_eq!(
            blocked("start", &page, ws.state()),
            Some("The source device is offline. Reconnect it to continue.")
        );
        page.choice.source = None;
        assert_eq!(
            blocked("start", &page, ws.state()),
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
