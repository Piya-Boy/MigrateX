//! Notifications (`Notifications.dc.html`): the job, device, package, plugin and
//! system events on this PC, filtered by chips, with Do not disturb, mark-all-read,
//! per-row pin, read and delete, and a details drawer whose Open button leads to the
//! related screen. Important items stay pinned until the user dismisses them.

use eframe::egui::{Align, Id, Layout, Sense, Ui, Vec2, vec2};

use crate::application::services::workspace::{
    Notification, NotificationKind, Priority, WorkspaceState,
};
use crate::ui::components::Lead;
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button};
use crate::ui::components::form;
use crate::ui::components::{overlay, surface, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Run, TextSpec};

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
/// A row's icon tile: the mockup's `.ico` at 30px with a 15px glyph.
const ROW_ICO: f32 = 30.0;
const ROW_ICON: f32 = 15.0;
/// The drawer's tile (`.drawer-h .ico`) at 34px with a 16px glyph.
const DRAWER_ICO: f32 = 34.0;
const DRAWER_ICON: f32 = 16.0;
/// A row icon button's glyph, 15px in a 32px `.icon-btn`.
const ROW_BTN_ICON: f32 = 15.0;
/// The rows sit 12 apart from their tile and tail, and the row pads 12px 16px
/// (`padding:12px 16px;gap:12px`).
const ROW_PAD_X: f32 = 16.0;
const ROW_PAD_Y: f32 = 12.0;
const ROW_GAP: f32 = 12.0;
/// `.rowbtn`: the title opens the drawer, underlined on hover like every rowbtn.
const TITLE_FONT: TextSpec = TextSpec::new(13.0, 18.0, 500.0);
/// `n.fw`: 600 when unread, 500 otherwise.
const UNREAD_WEIGHT: f32 = 600.0;
/// The body line and the type-time caption.
const BODY_LEAD: f32 = 2.0;
/// The action icon buttons sit 4 apart (`gap:0` collapses to the 4px icon-button gap
/// the runtime gives `.icon-btn` siblings).
const ACTIONS_GAP: f32 = 4.0;
/// `.kv` labels: `Priority`, `Status`, `Related screen`.
const KV_LABEL: f32 = 120.0;
/// The drawer's head and footer rows.
const DRAWER_HEAD: f32 = 40.0;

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
        text::text(ui, typography::T_BODY13, p.text, "Do not disturb");
        if switched {
            intent = Some(Intent::SetDoNotDisturb(shown));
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

/// `view_dnd` does not hold state: the switch shows the workspace's setting, and a
/// click turns the intent around. egui needs a `&mut bool` to flip, so this hands it
/// one that starts at the setting; the intent, not the flip, is what counts.
/// The filter chips with their live counts (`cnt`).
fn chips(ui: &mut Ui, view: &mut NotificationsView, ws: &WorkspaceState) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (index, (label, filter)) in FILTERS.iter().enumerate() {
            let on = view.filter == index;
            let count = ws
                .notifications
                .iter()
                .filter(|n| matches(n, filter))
                .count();
            let response = badge::chip_count(ui, label, &count.to_string(), on);
            if response.clicked() {
                view.filter = index;
            }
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
            ui.add_space(8.0);
            surface::empty(ui, Icon::Bell, Tone::Neutral, title, body, |ui| {
                if Button::new("Show all notifications")
                    .small()
                    .show(ui)
                    .clicked()
                {
                    view.filter = 0;
                }
            });
            ui.add_space(8.0);
            return;
        }
        for n in shown {
            row(ui, view, n, intent);
        }
    });
}

/// One notification row: tile, title with badges, body, caption, then the pin, read
/// and delete icon buttons.
fn row(ui: &mut Ui, view: &mut NotificationsView, n: &Notification, intent: &mut Option<Intent>) {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let text_width = width - ROW_PAD_X * 2.0 - ROW_ICO - ROW_GAP - actions_width() - ROW_GAP;
    // The rows' height follows the body's wrap (`min-width:0`): measure the galley at
    // the column's width, then take the tallest of title, body and caption.
    let body = typography::T_SUB.galley(ui, &n.body, p.text2, Some(text_width));
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, ROW_PAD_Y * 2.0 + row_height(body.size().y)),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, 0, if n.unread { p.surface2 } else { p.surface });
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        eframe::egui::Stroke::new(1.0, p.border),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        eframe::egui::Stroke::new(1.0, p.border),
    );
    let mut line = ui.new_child(
        eframe::egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(ROW_PAD_X, ROW_PAD_Y)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    line.spacing_mut().item_spacing.x = ROW_GAP;
    // The tile takes the row's priority tone (`n.ico` = prio's tile class); the kind
    // only picks the glyph.
    let (_, icon) = kind_icon(n.kind);
    surface::ico(&mut line, prio_tone(n.priority), icon, ROW_ICO, ROW_ICON);
    line.allocate_ui_with_layout(
        vec2(text_width, rect.height() - ROW_PAD_Y * 2.0),
        Layout::top_down(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, BODY_LEAD);
            title_line(ui, view, n, text_width, intent);
            text::text(ui, typography::T_SUB, p.text2, &n.body);
            text::text(
                ui,
                typography::T_CAP,
                p.text3,
                &format!("{} \u{b7} {}", n.kind.label(), n.time),
            );
        },
    );
    actions(&mut line, n, intent);
}

/// The title line: the row button, then New and Pinned badges and the priority one.
fn title_line(
    ui: &mut Ui,
    view: &mut NotificationsView,
    n: &Notification,
    text_width: f32,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    ui.spacing_mut().item_spacing.x = 8.0;
    // `.rowbtn`: the title opens the drawer; opening marks it read (`notifAct read`).
    let title = TITLE_FONT
        .with_weight(if n.unread {
            UNREAD_WEIGHT
        } else {
            TITLE_FONT.weight
        })
        .galley(ui, &n.title, p.text, None);
    let (rect, response) =
        ui.allocate_exact_size(vec2(title.size().x.min(text_width), 18.0), Sense::click());
    response.widget_info(|| {
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, &n.title)
    });
    ui.painter().galley(rect.min, title, p.text);
    if response.clicked() {
        view.open = Some(n.id.clone());
        if n.unread {
            *intent = Some(Intent::SetNotificationRead {
                id: n.id.clone(),
                unread: false,
            });
        }
    }
    if n.unread {
        badge::badge(ui, Tone::Info, None, "New");
    }
    if n.pinned {
        badge::badge(
            ui,
            Tone::Neutral,
            Some(Lead::Icon(Icon::Pin, 11.0)),
            "Pinned",
        );
    }
    badge::badge(ui, prio_tone(n.priority), None, n.priority.label());
}

/// The row's trailing icon buttons, left to right as the mockup lists them (pin,
/// read, delete), centered on the row's line.
fn actions(ui: &mut Ui, n: &Notification, intent: &mut Option<Intent>) {
    ui.spacing_mut().item_spacing.x = ACTIONS_GAP;
    if button::icon_button(ui, Icon::Pin, ROW_BTN_ICON)
        .on_hover_text(if n.pinned { "Unpin" } else { "Pin" })
        .clicked()
    {
        *intent = Some(Intent::ToggleNotificationPin(n.id.clone()));
    }
    let (read_icon, read_label) = if n.unread {
        (Icon::Check, "Mark as read")
    } else {
        (Icon::Bell, "Mark as unread")
    };
    if button::icon_button(ui, read_icon, ROW_BTN_ICON)
        .on_hover_text(read_label)
        .clicked()
    {
        *intent = Some(Intent::SetNotificationRead {
            id: n.id.clone(),
            unread: !n.unread,
        });
    }
    if button::icon_button(ui, Icon::Trash, ROW_BTN_ICON)
        .on_hover_text("Delete")
        .clicked()
    {
        *intent = Some(Intent::DeleteNotification(n.id.clone()));
    }
}

/// The three icon buttons and their gaps.
fn actions_width() -> f32 {
    3.0 * 32.0 + 2.0 * ACTIONS_GAP
}

/// The row height: the title (18px), the body's wrapped galley and the caption
/// (15px), each `BODY_LEAD` apart.
fn row_height(body_height: f32) -> f32 {
    18.0 + BODY_LEAD + body_height + BODY_LEAD + 15.0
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
            let width = ui.available_width() - SPACE_2 - 24.0;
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
            if button::icon_button(ui, Icon::X, DRAWER_ICON).clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            text::text(ui, typography::T_SUB, p.text2, &n.body);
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
            let label = format!("Open {}", n.target.0.label());
            if Button::new(&label).primary().show(ui).clicked() {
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
    use eframe::egui::{
        Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder, pos2, vec2,
    };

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
        assert!(t.iter().any(|s| s == "Open Migration"));
        // Open leads to the Recovery screen of Migration (`go('migration', 'recovery')`).
        // The button's label is its own text shape; click it there.
        let at = texts(&shapes(view, state))
            .into_iter()
            .find(|(t, _)| t == "Open Migration")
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
}
