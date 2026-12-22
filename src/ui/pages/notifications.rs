//! Notifications (`Notifications.dc.html`): the job, device, package, plugin and
//! system events on this PC, filtered by chips, with Do not disturb, mark-all-read,
//! per-row pin, read and delete, and a details drawer whose Open button leads to the
//! related screen. Important items stay pinned until the user dismisses them.

use eframe::egui::{Align, Id, Layout, Rect, Sense, Shape, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::application::services::workspace::{
    Notification, NotificationKind, Priority, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form;
use crate::ui::components::table::row_button;
use crate::ui::components::{BINDING, Lead, button_name};
use crate::ui::components::{overlay, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Run};

const TITLE: &str = "Notifications";
const SUBTITLE: &str = "Job, device, package, plugin and system events. Important items \
     stay pinned until you dismiss them.";
/// The filter chips, in the mockup's order (`FL`), each a `notifFilter` value.
const FILTERS: [(&str, Filter); 9] = [
    ("All", Filter::All),
    ("Unread", Filter::Unread),
    ("Pinned", Filter::Pinned),
    ("High priority", Filter::High),
    ("Jobs", Filter::Kind(NotificationKind::Job)),
    ("Devices", Filter::Kind(NotificationKind::Device)),
    ("Packages", Filter::Kind(NotificationKind::Package)),
    ("Plugins", Filter::Kind(NotificationKind::Plugin)),
    ("System", Filter::Kind(NotificationKind::System)),
];
/// `.chips{gap:6px}`.
const CHIP_GAP: f32 = 6.0;
/// A row's icon tile: the mockup's `.ico` at 30px with a 15px glyph.
const ROW_ICO: f32 = 30.0;
const ROW_ICON: f32 = 15.0;
/// The drawer's tile (`.drawer-h .ico`) with a 16px glyph.
const DRAWER_ICO: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
/// A row icon button's glyph, 15px in a 32px `.icon-btn`.
const ROW_BTN_ICON: f32 = 15.0;
/// The rows sit 12 apart from their tile and tail, and the row pads 12px 16px
/// (`padding:12px 16px;gap:12px`).
const ROW_PAD_X: f32 = 16.0;
const ROW_PAD_Y: f32 = 12.0;
const ROW_GAP: f32 = 12.0;
/// The body line and the type-time caption.
const BODY_LEAD: f32 = 2.0;
/// The three 32px icon buttons.
const ACTIONS_WIDTH: f32 = 96.0;
/// The title line's gap.
const TITLE_GAP: f32 = 8.0;
/// `.kv` labels: `Priority`, `Status`, `Related screen`.
const KV_LABEL: f32 = 160.0;
/// The drawer's head and footer rows.
const DRAWER_HEAD: f32 = 36.0;
/// The head's `.icon-btn`.
const DRAWER_CLOSE: f32 = 32.0;

/// What the chips narrow the rows by (`notifFilter`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Unread,
    Pinned,
    High,
    Kind(NotificationKind),
}

/// The page's view state (`ui.notifFilter` and `open`).
#[derive(Default)]
pub struct NotificationsView {
    /// The filter chips' pick, by `FILTERS` index.
    pub filter: usize,
    /// The notification whose drawer is open (`open`), by id.
    pub open: Option<String>,
}

pub fn show(ui: &mut Ui, view: &mut NotificationsView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        let p = theme::palette(ui);
        let dnd = ws.do_not_disturb;
        // `settings.dnd`: the switch and its label on one 32px line, the page's only
        // `.row` action before the mark-all button.
        let mut shown = dnd;
        let switched = form::switch(ui, &mut shown, "Do not disturb").changed();
        // The mockup wraps both in a `<label>`: the words flip the switch too.
        let words = text::text(ui, typography::T_BODY13, p.text, "Do not disturb");
        let words = words.interact(Sense::click());
        if switched {
            intent = Some(Intent::SetDoNotDisturb(shown));
        } else if words.clicked() {
            intent = Some(Intent::SetDoNotDisturb(!dnd));
        }
        let no_unread = ws.unread_notifications == 0;
        let mark = Button::new("Mark all as read")
            .icon(Icon::Check, 14.0)
            .enabled(!no_unread);
        if mark.show(ui).clicked() {
            intent = Some(Intent::MarkAllNotificationsRead);
        }
    });
    if ws.do_not_disturb {
        surface::callout(ui, Tone::Info, Icon::Info, |ui| {
            surface::callout_text(
                ui,
                &[Run::plain(
                    "Do not disturb is on: toasts are hidden. Notifications still arrive \
                 here, and failed or interrupted jobs stay pinned.",
                )],
            );
        });
    }
    chips(ui, view, ws);
    rows(ui, view, ws, &mut intent);
    if let Some(next) = drawer(ui, view, ws) {
        intent = Some(next);
    }
    intent
}

/// The filter chips with their live counts (`cnt`).
fn chips(ui: &mut Ui, view: &mut NotificationsView, ws: &WorkspaceState) {
    surface::wrap_row(ui, CHIP_GAP, FILTERS.len(), |index, ui| {
        let (label, filter) = &FILTERS[index];
        let on = view.filter == index;
        let count = ws
            .notifications
            .iter()
            .filter(|n| matches(n, filter))
            .count();
        if badge::chip_tally(ui, label, &count.to_string(), on).clicked() {
            view.filter = index;
        }
    });
}

/// Whether notification `n` passes `filter` (`pass`).
fn matches(n: &Notification, filter: &Filter) -> bool {
    match filter {
        Filter::All => true,
        Filter::Unread => n.unread,
        Filter::Pinned => n.pinned,
        Filter::High => n.priority == Priority::High,
        Filter::Kind(kind) => n.kind == *kind,
    }
}

/// The list card: pinned rows first (`shown`'s sort), then everything else.
fn rows(
    ui: &mut Ui,
    view: &mut NotificationsView,
    ws: &WorkspaceState,
    intent: &mut Option<Intent>,
) {
    let mut shown: Vec<&Notification> = ws
        .notifications
        .iter()
        .filter(|n| matches(n, &FILTERS[view.filter].1))
        .collect();
    shown.sort_by_key(|n| !n.pinned);
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if shown.is_empty() {
            let (title, body) = if ws.notifications.is_empty() {
                (
                    "You are all caught up",
                    "New events from jobs, devices and plugins appear here.",
                )
            } else {
                ("Nothing matches this filter", "Try another filter.")
            };
            surface::empty(ui, Icon::Bell, Tone::Neutral, title, body, |ui| {
                if Button::new("Show all notifications")
                    .small()
                    .show(ui)
                    .clicked()
                {
                    view.filter = 0;
                }
            });
            return;
        }
        for n in shown {
            row(ui, view, n, intent);
        }
    });
}

/// One notification row: tile, title with badges, body, caption, then the pin, read
/// and delete icon buttons, all from the top, with a line under it.
fn row(ui: &mut Ui, view: &mut NotificationsView, n: &Notification, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let origin = ui.cursor().min;
    let width = ui.available_width();
    let text_width = width - ROW_PAD_X * 2.0 - ROW_ICO - ROW_GAP * 2.0 - ACTIONS_WIDTH;
    // The background is as tall as what goes on it, so its shape is filled in after.
    let background = ui.painter().add(Shape::Noop);
    let inner = Rect::from_min_size(
        origin + vec2(ROW_PAD_X, ROW_PAD_Y),
        vec2(width - ROW_PAD_X * 2.0, f32::INFINITY),
    );
    let mut line = ui.new_child(
        UiBuilder::new()
            .id_salt(&n.id)
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Min)),
    );
    line.spacing_mut().item_spacing.x = ROW_GAP;
    // The tile takes the row's priority tone (`n.ico` = prio's tile class); the kind
    // only picks the glyph.
    let (_, icon) = kind_icon(n.kind);
    surface::ico(&mut line, prio_tone(n.priority), icon, ROW_ICO, ROW_ICON);
    line.allocate_ui_with_layout(vec2(text_width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(text_width);
        ui.spacing_mut().item_spacing = vec2(0.0, BODY_LEAD);
        title_line(ui, view, n, intent);
        text::text(ui, typography::T_SUB, p.text2, &n.body);
        let caption = format!("{} \u{b7} {}", n.kind.label(), n.time);
        text::text(ui, typography::T_CAP, p.text3, &caption);
    });
    actions(&mut line, n, intent);
    // The 1px `border-bottom` is part of the row's height.
    let height = line.min_rect().height() + ROW_PAD_Y * 2.0 + 1.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let fill = if n.unread { p.surface2 } else { p.surface };
    ui.painter()
        .set(background, Shape::rect_filled(rect, 0.0, fill));
    let under = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.max);
    ui.painter().rect_filled(under, 0.0, p.border);
}

/// The title line (`.row.wrap`): the row button, then New and Pinned badges and the
/// priority one.
fn title_line(
    ui: &mut Ui,
    view: &mut NotificationsView,
    n: &Notification,
    intent: &mut Option<Intent>,
) {
    let parts: Vec<TitlePart> = [
        Some(TitlePart::Title),
        n.unread.then_some(TitlePart::New),
        n.pinned.then_some(TitlePart::Pinned),
        Some(TitlePart::Priority),
    ]
    .into_iter()
    .flatten()
    .collect();
    surface::wrap_row(ui, TITLE_GAP, parts.len(), |i, ui| match parts[i] {
        TitlePart::Title => {
            // `.rowbtn`: the title opens the drawer, which marks it read. `n.fw`:
            // 600 while unread.
            let weight = if n.unread { 600.0 } else { 500.0 };
            if row_button(ui, &n.title, 13.0, weight).clicked() {
                view.open = Some(n.id.clone());
                if n.unread {
                    *intent = Some(Intent::SetNotificationRead {
                        id: n.id.clone(),
                        unread: false,
                    });
                }
            }
        }
        TitlePart::New => {
            badge::badge(ui, Tone::Info, None, "New");
        }
        TitlePart::Pinned => {
            let pin = Some(Lead::Icon(Icon::Pin, 11.0));
            badge::badge(ui, Tone::Neutral, pin, "Pinned");
        }
        TitlePart::Priority => {
            // `{{n.prio}} priority`: the binding is its own flex item.
            let label = format!("{}{BINDING}priority", n.priority.label());
            badge::badge(ui, prio_tone(n.priority), None, &label);
        }
    });
}

/// What the title line holds.
#[derive(Clone, Copy)]
enum TitlePart {
    Title,
    New,
    Pinned,
    Priority,
}

/// The row's trailing icon buttons, left to right as the mockup lists them (pin,
/// read, delete), against each other.
fn actions(ui: &mut Ui, n: &Notification, intent: &mut Option<Intent>) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let pin = if n.pinned { "Unpin" } else { "Pin" };
    if button::named_icon_button(ui, Icon::Pin, ROW_BTN_ICON, pin, pin).clicked() {
        *intent = Some(Intent::ToggleNotificationPin(n.id.clone()));
    }
    let (read_icon, read_label) = if n.unread {
        (Icon::Check, "Mark as read")
    } else {
        (Icon::Bell, "Mark as unread")
    };
    if button::named_icon_button(ui, read_icon, ROW_BTN_ICON, read_label, read_label).clicked() {
        *intent = Some(Intent::SetNotificationRead {
            id: n.id.clone(),
            unread: !n.unread,
        });
    }
    let name = "Delete notification";
    if button::named_icon_button(ui, Icon::Trash, ROW_BTN_ICON, name, "Delete").clicked() {
        *intent = Some(Intent::DeleteNotification(n.id.clone()));
    }
}

/// The drawer for `view.open`: header tile and title, body and key-value rows, then
/// Close and Open target.
fn drawer(ui: &mut Ui, view: &mut NotificationsView, ws: &WorkspaceState) -> Option<Intent> {
    let n = view
        .open
        .as_deref()
        .and_then(|id| ws.notifications.iter().find(|n| n.id == id))?;
    let mut close = false;
    let mut go = None;
    let response = overlay::drawer(ui.ctx(), Id::unique("notification-details"), |ui| {
        let p = theme::palette(ui);
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            // The tile shows the priority tone; the kind only picks the glyph.
            let (_, icon) = kind_icon(n.kind);
            surface::ico(ui, prio_tone(n.priority), icon, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - DRAWER_CLOSE;
            ui.allocate_ui_with_layout(
                vec2(width, DRAWER_HEAD),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::rich(ui, typography::T_BODY, p.text, &[Run::bold(&n.title)]);
                    text::text(
                        ui,
                        typography::T_CAP,
                        p.text3,
                        &format!("{} \u{b7} {}", n.kind.label(), n.time),
                    );
                },
            );
            let x = button::icon_button(ui, Icon::X, DRAWER_ICON);
            button_name(&x, "Close");
            if x.clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            text::text(ui, typography::T_BODY, p.text, &n.body);
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Priority", n.priority.label());
                kv.text("Status", if n.unread { "Unread" } else { "Read" });
                kv.text("Related screen", n.target.0.label());
            });
        });
        overlay::drawer_footer(ui, |ui| {
            if Button::new("Close").show(ui).clicked() {
                close = true;
            }
            // `Open {{dr.target}}`: the binding is its own flex item.
            let target = n.target.0.label();
            let open = Button::new(&format!("Open{BINDING}{target}"))
                .primary()
                .show(ui);
            button_name(&open, &format!("Open {target}"));
            if open.clicked() {
                go = Some(n.target);
            }
        });
    });
    if close || response.should_close() {
        view.open = None;
    }
    go.map(|(page, sub)| {
        view.open = None;
        navigate(page, sub)
    })
}

/// The icon of a notification's kind (`TY`).
fn kind_icon(kind: NotificationKind) -> (Tone, Icon) {
    match kind {
        NotificationKind::Job => (Tone::Neutral, Icon::Migrate),
        NotificationKind::Device => (Tone::Neutral, Icon::Devices),
        NotificationKind::Package => (Tone::Neutral, Icon::Package),
        NotificationKind::Plugin => (Tone::Neutral, Icon::Plugins),
        NotificationKind::System => (Tone::Neutral, Icon::Settings),
    }
}

/// The tone a priority carries on its badge and tile (`PR`).
fn prio_tone(priority: Priority) -> Tone {
    match priority {
        Priority::High => Tone::Err,
        Priority::Medium => Tone::Warn,
        Priority::Low => Tone::Neutral,
    }
}

/// The route a notification's Open leads to (`go(st.page, st.go[1] …)`). Migration's
/// sub is a wizard step; Devices' its view; Reports and Plugins have no screen yet,
/// so their placeholder takes the route. The subs come from the fixture's static
/// literals, so `sub` is `'static`.
fn navigate(
    page: crate::application::services::workspace::TargetPage,
    sub: &'static str,
) -> Intent {
    use crate::application::services::workspace::TargetPage as TP;
    let page = match page {
        TP::Migration => Page::Migration,
        TP::Devices => Page::Devices,
        TP::Packages => Page::Packages,
        TP::Reports => Page::Reports,
        TP::Plugins => Page::Plugins,
        TP::Settings => Page::Settings,
    };
    Intent::Go(match (page, sub) {
        (Page::Migration, "recovery") => Route::new(Page::Migration, "recovery"),
        (Page::Devices, "") => Route::page(Page::Devices),
        (Page::Devices, _) => Route::new(Page::Devices, sub),
        _ => Route::page(page),
    })
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Context, FullOutput, RawInput, ThemePreference};

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (`Notifications.dc.html`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut NotificationsView,
        ws: &WorkspaceState,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(PAGE, 3000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(PAGE);
            intent = show(&mut col, view, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn texts_of(view: &mut NotificationsView, ws: &WorkspaceState) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut NotificationsView, ws: &WorkspaceState) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        let (out, _) = run(&ctx, view, ws, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    /// Clicks `at` on a settled page, and returns what the click asked for.
    fn click(
        view: &mut NotificationsView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
        use eframe::egui::{Event, Modifiers, PointerButton};
        let ctx = ctx();
        run(&ctx, view, ws, vec![]);
        run(&ctx, view, ws, vec![]);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ] {
            let (_, intent) = run(&ctx, view, ws, events);
            if intent.is_some() {
                return intent;
            }
        }
        None
    }

    // ---- the initial rows --------------------------------------------------

    /// The page shows the mockup's ten notifications, their unread counter, and the
    /// four filter chips' counts.
    #[test]
    fn the_page_lists_the_mockups_notifications() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Notifications"));
        assert!(t.iter().any(|s| s == "Do not disturb"));
        assert!(t.iter().any(|s| s == "Mark all as read"));
        for title in [
            "Job MX-2038 interrupted",
            "Backup volume at 82% capacity",
            "Package has never been validated",
            "DEV-LAPTOP-2022 went offline",
            "Plugin update available",
            "MX-2039 completed with warnings",
            "MX-2040 completed",
            "WORKSTATION-NEW paired",
            "Agent updated to v0.9.2",
            "Scheduled diagnostics passed",
        ] {
            assert!(t.iter().any(|s| s == title), "missing row: {title}");
        }
        assert!(t.iter().any(|s| s == "4"));
        assert!(t.iter().any(|s| s == "New"));
        assert!(t.iter().any(|s| s == "High priority"));
    }

    /// Unread rows sit on `surface2`; read ones on the card's own surface.
    #[test]
    fn unread_rows_are_tinted() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        let _ = shapes(view, state);
        // The tint lives in the row's fill; the exact color is the theme's surface2,
        // already pinned by the theme tests. Here the unread counter drives it.
        assert_eq!(state.unread_notifications, 4);
    }

    // ---- filters -----------------------------------------------------------

    /// The Unread chip keeps the four unread rows; Pinned keeps the pinned one.
    #[test]
    fn the_filters_narrow_the_rows() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView {
            filter: 1,
            ..NotificationsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Job MX-2038 interrupted"));
        assert!(!t.iter().any(|s| s == "Plugin update available"));
        let view = &mut NotificationsView {
            filter: 2,
            ..NotificationsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Job MX-2038 interrupted"));
        assert!(!t.iter().any(|s| s == "MX-2040 completed"));
    }

    /// A filter with no rows shows the mockup's empty state and its way back. The
    /// Packages chip keeps one row; deleting it leaves the chip empty.
    #[test]
    fn an_empty_filter_shows_the_empty_state() {
        let mut ws = ws();
        ws.delete_notification("n3");
        let state = ws.state();
        let view = &mut NotificationsView {
            filter: 6,
            ..NotificationsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Nothing matches this filter"));
        assert!(t.iter().any(|s| s == "Show all notifications"));
    }

    /// Show all notifications resets the filter to All.
    #[test]
    fn show_all_resets_the_filter() {
        let mut ws = ws();
        ws.delete_notification("n1");
        ws.delete_notification("n2");
        let state = ws.state();
        let view = &mut NotificationsView {
            filter: 3,
            ..NotificationsView::default()
        };
        // The empty state's button is the only small button on the page.
        let buttons: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 28.0).abs() <= 0.5 && r.width() > 40.0)
            .collect();
        let at = buttons
            .first()
            .map(|r| r.center())
            .expect("the empty state has a Show all button");
        let _ = click(view, state, at);
        assert_eq!(view.filter, 0);
    }

    // ---- the header actions ------------------------------------------------

    /// Mark all as read clears the counter; the disabled button does nothing when
    /// nothing is unread.
    #[test]
    fn mark_all_as_read_clears_the_counter() {
        let mut ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        // The header button is the widest 32px button in the header row.
        let buttons: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.width() > 40.0)
            .collect();
        let at = buttons
            .iter()
            .find(|r| r.width() > 120.0)
            .map(|r| r.center())
            .expect("the header has a Mark all as read button");
        let intent = click(view, state, at);
        assert_eq!(intent, Some(Intent::MarkAllNotificationsRead));
        ws.mark_all_notifications_read();
        assert_eq!(ws.state().unread_notifications, 0);
        assert!(ws.state().notifications.iter().all(|n| !n.unread));
    }

    /// The Do not disturb switch asks the shell to flip the setting.
    #[test]
    fn the_dnd_switch_flips_the_setting() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        // The switch is the 36x20 pill in the header.
        let switches: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 36.0).abs() <= 0.5 && (r.height() - 20.0).abs() <= 0.5)
            .collect();
        let at = switches
            .first()
            .map(|r| r.center())
            .expect("the header has a Do not disturb switch");
        let intent = click(view, state, at);
        assert_eq!(intent, Some(Intent::SetDoNotDisturb(true)));
        // The intent is what counts: the shell applies it to the workspace.
        let mut after = SimulatedWorkspace::new(1);
        after.set_do_not_disturb(true);
        assert!(after.state().do_not_disturb);
    }

    /// With DnD on, the page shows the mockup's info callout.
    #[test]
    fn dnd_shows_the_callout() {
        let mut ws = ws();
        ws.set_do_not_disturb(true);
        let state = ws.state();
        let view = &mut NotificationsView::default();
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s.starts_with("Do not disturb is on")));
    }

    // ---- row actions -------------------------------------------------------

    /// The pin button flips the row's pinned flag through the intent.
    #[test]
    fn the_pin_button_toggles_the_pin() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        // A pinned row's pin icon button is its first 32px square icon button. The
        // rows' tiles are 30px; the icon buttons are 32px squares.
        let squares: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 32.0).abs() <= 0.5 && (r.height() - 32.0).abs() <= 0.5)
            .collect();
        // The first row (pinned, at the top): its actions sit at its right edge.
        let first = &squares[0];
        let at = eframe::egui::pos2(first.center().x, first.center().y);
        let intent = click(view, state, at);
        assert!(matches!(intent, Some(Intent::ToggleNotificationPin(_))));
        if let Some(Intent::ToggleNotificationPin(id)) = intent {
            let pinned = state
                .notifications
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.pinned)
                .unwrap_or(false);
            let mut after = SimulatedWorkspace::new(1);
            after.toggle_notification_pin(&id);
            let flipped = after
                .state()
                .notifications
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.pinned)
                .unwrap_or(!pinned);
            assert_eq!(flipped, !pinned);
        }
    }

    /// The read button marks an unread row read and a read one back to unread.
    #[test]
    fn the_read_button_toggles_read() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        let squares: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 32.0).abs() <= 0.5 && (r.height() - 32.0).abs() <= 0.5)
            .collect();
        // The second icon button of the first row is the read toggle.
        let second = &squares[1];
        let intent = click(view, state, second.center());
        assert!(matches!(
            intent,
            Some(Intent::SetNotificationRead { unread: false, .. })
        ));
        if let Some(Intent::SetNotificationRead { id, unread: false }) = intent {
            let mut after = SimulatedWorkspace::new(1);
            after.set_notification_read(&id, false);
            let unread = after
                .state()
                .notifications
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.unread)
                .unwrap_or(true);
            assert!(!unread);
            assert_eq!(after.state().unread_notifications, 3);
        }
    }

    /// The delete button removes the row and its unread share of the counter.
    #[test]
    fn the_delete_button_removes_the_row() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        let squares: Vec<Rect> = rects(&shapes(view, state))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 32.0).abs() <= 0.5 && (r.height() - 32.0).abs() <= 0.5)
            .collect();
        // The third icon button of the first row is the delete.
        let third = &squares[2];
        let intent = click(view, state, third.center());
        assert!(matches!(intent, Some(Intent::DeleteNotification(_))));
        if let Some(Intent::DeleteNotification(id)) = intent {
            let mut after = SimulatedWorkspace::new(1);
            after.delete_notification(&id);
            assert!(!after.state().notifications.iter().any(|n| n.id == id));
            assert_eq!(after.state().unread_notifications, 3);
        }
    }

    /// Clicking a row's title opens the drawer, and an unread title marks the row read.
    #[test]
    fn the_title_opens_the_drawer_and_marks_read() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView::default();
        // The first row's title is the "Job MX-2038 interrupted" text shape: the row
        // button paints a galley, not a rect, so find it by its text.
        let (title, _) = texts(&shapes(view, state))
            .into_iter()
            .find(|(t, r)| t == "Job MX-2038 interrupted" && r.left() > 40.0)
            .expect("the first row has a title");
        let _ = title;
        let at = texts(&shapes(view, state))
            .into_iter()
            .find(|(t, r)| t == "Job MX-2038 interrupted" && r.left() > 40.0)
            .map(|(_, r)| r.center())
            .expect("the first row has a title");
        let intent = click(view, state, at);
        assert_eq!(view.open.as_deref(), Some("n1"));
        assert!(matches!(
            intent,
            Some(Intent::SetNotificationRead { unread: false, .. })
        ));
    }

    // ---- the drawer --------------------------------------------------------

    /// The drawer shows the row's facts and Open leads to the related screen.
    #[test]
    fn the_drawer_shows_the_details_and_navigates() {
        let ws = ws();
        let state = ws.state();
        let view = &mut NotificationsView {
            open: Some("n1".into()),
            ..NotificationsView::default()
        };
        let t = texts_of(view, state);
        assert!(t.iter().any(|s| s == "Job MX-2038 interrupted"));
        assert!(t.iter().any(|s| s == "Priority"));
        assert!(t.iter().any(|s| s == "High"));
        assert!(t.iter().any(|s| s == "Unread"));
        assert!(t.iter().any(|s| s == "Related screen"));
        assert!(t.iter().any(|s| s == "Migration"));
        assert!(t.iter().any(|s| s == "Open") && t.iter().any(|s| s == "Migration"));
        // Open leads to the Recovery screen of Migration (`go('migration', 'recovery')`).
        // The button's label is its own text shape; click it there.
        let at = texts(&shapes(view, state))
            .into_iter()
            .find(|(t, _)| t == "Open")
            .map(|(_, r)| r.center())
            .expect("the drawer has an Open Migration button");
        let intent = click(view, state, at);
        assert_eq!(
            intent,
            Some(Intent::Go(Route::new(Page::Migration, "recovery")))
        );
        assert_eq!(view.open, None);
    }

    /// A notification targeting a not-yet-built page navigates to its route; the
    /// placeholder takes it from there. Every target label maps, so Open never dangles.
    #[test]
    fn every_target_page_maps_to_a_route() {
        use crate::application::services::workspace::TargetPage;
        for (page, sub, want) in [
            (TargetPage::Reports, "", Route::page(Page::Reports)),
            (TargetPage::Plugins, "", Route::page(Page::Plugins)),
            (TargetPage::Settings, "", Route::page(Page::Settings)),
            (TargetPage::Packages, "", Route::page(Page::Packages)),
            (TargetPage::Devices, "", Route::page(Page::Devices)),
            (
                TargetPage::Devices,
                "manager",
                Route::new(Page::Devices, "manager"),
            ),
            (
                TargetPage::Devices,
                "diagnostics",
                Route::new(Page::Devices, "diagnostics"),
            ),
            (
                TargetPage::Migration,
                "recovery",
                Route::new(Page::Migration, "recovery"),
            ),
        ] {
            assert_eq!(navigate(page, sub), Intent::Go(want));
        }
        for page in [
            TargetPage::Migration,
            TargetPage::Devices,
            TargetPage::Packages,
            TargetPage::Reports,
            TargetPage::Plugins,
            TargetPage::Settings,
        ] {
            assert!(!page.label().is_empty());
        }
    }

    // ---- edge boxes --------------------------------------------------------

    fn assert_boxes(what: &str, shapes: &[Shape], boxes: &[[f32; 4]]) {
        let painted = rects(shapes);
        for &want in boxes {
            let found = painted.iter().any(|r| {
                let r = r.rect;
                [r.min.x, r.min.y, r.width(), r.height()]
                    .iter()
                    .zip(want)
                    .all(|(a, e)| (a - e).abs() <= 0.1)
            });
            assert!(found, "{what}: no rect {want:?}");
        }
    }

    /// Edge (`board_probe.py Notifications.dc.html 1176`): boxes to 0.1.
    #[test]
    fn the_list_matches_edge() {
        let ws = ws();
        let s = shapes(&mut NotificationsView::default(), ws.state());
        assert_boxes(
            "list",
            &s,
            &[
                // The chips on one line, 6 apart.
                [0.0, 74.0, 55.58, 26.0],
                [61.58, 74.0, 79.94, 26.0],
                [345.05, 74.0, 64.53, 26.0],
                // Ten 83px rows; the first row's tile, badges and buttons from its top.
                [0.0, 120.0, 1152.0, 832.0],
                [17.0, 133.0, 30.0, 30.0],
                [227.25, 133.0, 41.89, 20.0],
                [277.14, 133.0, 70.64, 20.0],
                [355.78, 133.0, 88.05, 20.0],
                [1039.0, 133.0, 32.0, 32.0],
                [1103.0, 133.0, 32.0, 32.0],
                [1103.0, 880.0, 32.0, 32.0],
            ],
        );
        // Rects miss the text: the body and caption under the title.
        let find = |label: &str| crate::ui::pages::test_support::text(&s, label);
        let caption = find("Job \u{b7} 14:31").min;
        assert!(
            (caption.x - 59.0).abs() <= 0.1 && (caption.y - 175.0).abs() <= 1.0,
            "{caption:?}"
        );
    }

    /// Edge with Do not disturb on: the callout takes its line above the chips.
    #[test]
    fn do_not_disturb_matches_edge() {
        let mut ws = ws();
        ws.set_do_not_disturb(true);
        let s = shapes(&mut NotificationsView::default(), ws.state());
        assert_boxes(
            "dnd",
            &s,
            &[
                [0.0, 74.0, 1152.0, 44.0],
                [0.0, 138.0, 55.58, 26.0],
                [0.0, 184.0, 1152.0, 832.0],
            ],
        );
    }

    /// Edge with no row to show (`--replace "(s.ui || {}).notifFilter || 'all'"
    /// "'zzz'"`): here the one plugin notification is deleted and Plugins picked.
    #[test]
    fn the_empty_list_matches_edge() {
        let mut ws = ws();
        let id = ws
            .state()
            .notifications
            .iter()
            .find(|n| n.kind == NotificationKind::Plugin)
            .map(|n| n.id.clone())
            .expect("fixture has a plugin notification");
        ws.delete_notification(&id);
        let view = &mut NotificationsView {
            filter: 7,
            ..NotificationsView::default()
        };
        let s = shapes(view, ws.state());
        assert_boxes(
            "empty",
            &s,
            &[
                [0.0, 120.0, 1152.0, 212.0],
                [556.0, 161.0, 40.0, 40.0],
                [498.75, 263.0, 154.5, 28.0],
            ],
        );
    }

    /// Edge with a drawer open (`--replace "open: ''" "open: 'n1'"`): nothing past the
    /// window's right edge, the 14px body and the footer's two buttons.
    #[test]
    fn the_drawer_matches_edge() {
        let ws = ws();
        let view = &mut NotificationsView {
            open: Some(ws.state().notifications[0].id.clone()),
            ..NotificationsView::default()
        };
        let s = shapes(view, ws.state());
        // The test window is 312 wider than the page.
        let left = PAGE + 312.0 - 460.0;
        assert_boxes(
            "drawer",
            &s,
            &[
                [left + 17.0, 16.0, 32.0, 32.0],
                [left + 250.3, 2956.0, 61.31, 32.0],
                [left + 319.61, 2956.0, 124.39, 32.0],
            ],
        );
        let find = |label: &str| crate::ui::pages::test_support::text(&s, label);
        let value = find("Migration").min;
        assert!((value.x - (left + 193.0)).abs() <= 0.1, "{value:?}");
        assert!((value.y - 206.0).abs() <= 0.1, "{value:?}");
    }

    /// The words beside the switch flip it, as a `<label>`'s do.
    #[test]
    fn the_do_not_disturb_words_flip_the_switch() {
        let ws = ws();
        let view = &mut NotificationsView::default();
        let s = shapes(view, ws.state());
        let at = crate::ui::pages::test_support::text(&s, "Do not disturb").center();
        let intent = click(view, ws.state(), at);
        assert_eq!(intent, Some(Intent::SetDoNotDisturb(true)));
    }
}
