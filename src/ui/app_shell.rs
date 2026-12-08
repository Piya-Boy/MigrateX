//! Application shell (`design/mockups/Main.dc.html`): the sidebar, the `.top` bar with
//! breadcrumbs, search and menus, the scrolling `.content` area with the active page,
//! and the shell's dialogs.

use eframe::egui::{
    self, Align, Id, Key, Layout, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Role,
    ScrollArea, Sense, ThemePreference, Ui, UiBuilder, Vec2, ViewportCommand, WidgetInfo, pos2,
    vec2,
};

use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::form::Input;
use crate::ui::components::overlay::{self, TipSide};
use crate::ui::components::{Lead, text};
use crate::ui::navigation::{self, NARROW_WIDTH, Page, Route};
use crate::ui::pages;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::{self, typography};

/// `.top`: 56 high with its bottom border, padding 0 16, children 12 apart.
pub const TOP_HEIGHT: f32 = 56.0;
/// `.content{padding:24px}`; `.page{max-width:1440px}`.
const CONTENT_PADDING: f32 = 24.0;
const PAGE_MAX_WIDTH: f32 = 1440.0;
/// The search box: `flex:1`, 120 to 400 wide, 16px after the breadcrumbs.
const SEARCH_MIN: f32 = 120.0;
const SEARCH_MAX: f32 = 400.0;
/// Top bar menus open `top:38px` under 32px buttons.
const MENU_GAP: f32 = 6.0;

/// A shell dialog (`dlg`): About or the Quit confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialog {
    About,
    Quit,
}

/// What the shell shows and which of its transient surfaces are open.
pub struct Shell {
    route: Route,
    /// The wizard step the Migration page returns to (`st.step`).
    step: &'static str,
    /// The route the content area was last scrolled for: a new route starts at the top.
    scrolled_for: Option<Route>,
    collapsed: bool,
    query: String,
    search_open: bool,
    dialog: Option<Dialog>,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            route: Route::page(Page::Dashboard),
            step: "start",
            scrolled_for: None,
            collapsed: false,
            query: String::new(),
            search_open: false,
            dialog: None,
        }
    }
}

/// The version caption under the sidebar (`MigrateX 0.9.2 · UI prototype` in the mockup).
fn version_caption() -> String {
    format!(
        "{} {} · UI prototype",
        crate::app::APP_NAME,
        env!("CARGO_PKG_VERSION")
    )
}

impl Shell {
    /// Goes to `route` and closes the search (`nav`). A Migration route also sets the
    /// step the sidebar's Migration returns to.
    pub fn go(&mut self, route: Route) {
        self.route = route;
        if route.page == Page::Migration {
            self.step = route.sub;
        }
        self.query.clear();
        self.search_open = false;
    }

    /// The sidebar shows labels unless collapsed or the window is narrow (`exp`).
    pub fn expanded(&self, window_width: f32) -> bool {
        !self.collapsed && window_width >= NARROW_WIDTH
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let p = theme::palette(ui);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0, p.bg);
        let expanded = self.expanded(full.width());
        let mut side = ui.new_child(UiBuilder::new().id_salt("sidebar").max_rect(full));
        if let Some(page) = navigation::sidebar(
            &mut side,
            self.route.page,
            expanded,
            &|_| 0,
            &version_caption(),
        ) {
            let route = match page {
                Page::Migration => Route::new(Page::Migration, self.step),
                _ => Route::page(page),
            };
            self.go(route);
        }
        let left = side.min_rect().right();
        let top = Rect::from_min_max(
            pos2(left, full.top()),
            pos2(full.right(), full.top() + TOP_HEIGHT),
        );
        self.top_bar(ui, top, expanded);
        let content = Rect::from_min_max(pos2(left, top.bottom()), full.max);
        self.content(ui, content);
        self.dialog(ui);
    }

    fn top_bar(&mut self, ui: &mut Ui, rect: Rect, expanded: bool) {
        let p = theme::palette(ui);
        ui.painter().rect_filled(rect, 0, p.surface);
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.max),
            0,
            p.border,
        );
        // Children are centered on the 55px above the border.
        let row = Rect::from_min_max(
            rect.min + vec2(16.0, 0.0),
            pos2(rect.right() - 16.0, rect.bottom() - 1.0),
        );
        // The right-hand group sits at the end (`margin-left:auto`); a hidden pass
        // measures it so focus still follows the document order.
        let mut measure = ui.new_child(
            UiBuilder::new()
                .id_salt("top-measure")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center))
                .sizing_pass()
                .invisible(),
        );
        measure.spacing_mut().item_spacing = vec2(8.0, 0.0);
        self.top_actions(&mut measure);
        let actions_width = measure.min_rect().width();

        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("top")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let toggle = button::icon_button(&mut bar, Icon::Panel, 18.0);
        name(&toggle, "Toggle sidebar");
        let tip = if expanded {
            "Collapse sidebar"
        } else {
            "Expand sidebar"
        };
        overlay::tip(&bar, &toggle, tip, TipSide::Below);
        if toggle.clicked() {
            self.collapsed = !self.collapsed;
        }
        // `.crumbs{min-width:0;overflow:hidden}` is the one item that shrinks: the search
        // keeps at least 120 and the right-hand group its width.
        let crumbs_max =
            (row.width() - 32.0 - 12.0 - 12.0 - 16.0 - SEARCH_MIN - 12.0 - actions_width).max(0.0);
        self.crumbs(&mut bar, crumbs_max);
        // `margin-left:16px`; egui puts no item gap around `add_space`.
        bar.add_space(16.0);
        let free = row.right() - bar.cursor().min.x - 12.0 - actions_width;
        let width = free.clamp(SEARCH_MIN, SEARCH_MAX);
        self.search(&mut bar, width);
        let start = row.right() - actions_width;
        let mut actions = bar.new_child(
            UiBuilder::new()
                .id_salt("top-actions")
                .max_rect(Rect::from_min_max(pos2(start, row.top()), row.max))
                .layout(Layout::left_to_right(Align::Center)),
        );
        actions.spacing_mut().item_spacing = vec2(8.0, 0.0);
        self.top_actions(&mut actions);
    }

    /// `.crumbs`: 13px `text3`, parts 6 apart with 12px chevrons; links are `.lnk.faint`
    /// without underline, the current screen is 600 `text`. At most `max_width` wide:
    /// beyond it the current screen ends in `…` (`text-overflow:ellipsis`) and the rest
    /// is clipped (`overflow:hidden`).
    fn crumbs(&mut self, ui: &mut Ui, max_width: f32) {
        let crumbs = self.route.crumbs();
        if crumbs.is_empty() {
            // The empty `<nav>` is still a flex item: the 12px gaps around it remain.
            ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
            return;
        }
        let p = theme::palette(ui);
        let mut go = None;
        let height = ui.available_height();
        ui.allocate_ui_with_layout(
            vec2(max_width, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                let last = crumbs.len() - 1;
                for (i, (label, to)) in crumbs.iter().enumerate() {
                    if i == last {
                        let spec = typography::T_BODY13.with_weight(600.0);
                        let g = spec.truncated(ui, label, p.text, ui.available_width());
                        let cut = g.elided;
                        let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(rect.min, g, p.text);
                        if cut {
                            // The shrunk `.crumbs` box keeps all of its flex width.
                            ui.allocate_space(vec2(ui.available_width(), 0.0));
                        }
                    } else {
                        if button::link(ui, label, 13.0, p.text3, false).clicked() {
                            go = Some(*to);
                        }
                        let (at, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        icons::paint(ui.painter(), at, Icon::ChevR, p.text3);
                    }
                }
            },
        );
        if let Some(to) = go {
            self.go(to);
        }
    }

    /// The global search: a `.search` box whose results (`.menu`, `top:38px`, as wide as
    /// the box, at most 420 high) open on focus and while typing. Escape closes it;
    /// Enter opens the first result.
    fn search(&mut self, ui: &mut Ui, width: f32) {
        let response = Input::new(&mut self.query)
            .placeholder("Search screens, devices, packages, jobs")
            .width(width)
            .search()
            .show(ui);
        if response.gained_focus() || response.changed() {
            self.search_open = true;
        }
        let results = navigation::search_screens(&self.query);
        if self.search_open && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.query.clear();
            self.search_open = false;
            response.surrender_focus();
        }
        if self.search_open
            && response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(first) = results.first()
        {
            self.go(first.2);
            return;
        }
        let p = theme::palette(ui);
        let query = self.query.clone();
        let mut picked = None;
        let popup = Popup::from_response(&response)
            .id(Id::unique("global-search"))
            .open(self.search_open)
            .width(width)
            .align(RectAlign::BOTTOM_START)
            .gap(MENU_GAP)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .frame(overlay::menu_frame(p))
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ScrollArea::vertical()
                    .max_height(420.0 - 10.0)
                    .show(ui, |ui| {
                        if results.is_empty() {
                            no_results(ui, &query);
                            return;
                        }
                        overlay::menu_heading(ui, "Screens");
                        for (label, icon, route) in &results {
                            let item = overlay::menu_item(ui, Some(*icon), label, false);
                            caption_at_end(ui, &item, "Screen");
                            if item.clicked() {
                                picked = Some(*route);
                            }
                        }
                    });
            });
        if let Some(route) = picked {
            self.go(route);
            return;
        }
        // A press outside the box and the results closes them (`closeMenus`).
        let popup_rect = popup.map(|r| r.response.rect);
        let inside =
            |pos| response.rect.contains(pos) || popup_rect.is_some_and(|r| r.contains(pos));
        if self.search_open
            && ui.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !inside(pos))
            })
        {
            self.search_open = false;
        }
    }

    /// The right-hand group, in document order: the Simulated badge, notifications,
    /// theme, and the application menu.
    fn top_actions(&mut self, ui: &mut Ui) {
        let sim = badge::sim_badge(ui, Some(Lead::Icon(Icon::Shield, 12.0)), "Simulated");
        overlay::tip(
            ui,
            &sim,
            "Prototype: no real PC operations run",
            TipSide::Below,
        );

        let bell = button::icon_button(ui, Icon::Bell, 18.0);
        name(&bell, "Notifications, 0 unread");
        let mut go = None;
        overlay::menu_gap(&bell, 340.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Recent notifications");
            overlay::menu_sep(ui);
            if overlay::menu_item(ui, None, "View all notifications", false).clicked() {
                go = Some(Route::page(Page::Notifications));
            }
            // Nothing is unread until notifications are recorded (roadmap item 15).
            overlay::menu_item(ui, None, "Mark all as read", false);
        });

        let preference = ui.ctx().options(|o| o.theme_preference);
        let theme_icon = match preference {
            ThemePreference::Light => Icon::Sun,
            ThemePreference::Dark => Icon::Moon,
            ThemePreference::System => Icon::Devices,
        };
        let theme_button = button::icon_button(ui, theme_icon, 18.0);
        name(
            &theme_button,
            &format!("Theme: {}", theme::preference_key(preference)),
        );
        overlay::tip(ui, &theme_button, "Theme", TipSide::Below);
        overlay::menu_gap(&theme_button, 0.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Theme");
            for (choice, label, icon) in [
                (ThemePreference::Light, "Light", Icon::Sun),
                (ThemePreference::Dark, "Dark", Icon::Moon),
                (ThemePreference::System, "System", Icon::Devices),
            ] {
                let item = overlay::menu_item(ui, Some(icon), label, false);
                if choice == preference {
                    trailing_check(ui, &item);
                }
                if item.clicked() {
                    ui.ctx().set_theme(choice);
                }
            }
        });

        let user = avatar_button(ui);
        name(&user, "Application menu");
        let mut dialog = None;
        overlay::menu_gap(&user, 230.0, RectAlign::BOTTOM_END, MENU_GAP, |ui| {
            overlay::menu_heading(ui, "Local workspace");
            if overlay::menu_item(ui, Some(Icon::Settings), "Settings", false).clicked() {
                go = Some(Route::page(Page::Settings));
            }
            if overlay::menu_item(ui, Some(Icon::Activity), "System diagnostics", false).clicked() {
                go = Some(Route::new(Page::Devices, "diagnostics"));
            }
            if overlay::menu_item(ui, Some(Icon::Info), "About MigrateX", false).clicked() {
                dialog = Some(Dialog::About);
            }
            overlay::menu_sep(ui);
            if overlay::menu_item(ui, Some(Icon::Logout), "Quit MigrateX", false).clicked() {
                dialog = Some(Dialog::Quit);
            }
        });
        if let Some(to) = go {
            self.go(to);
        }
        if dialog.is_some() {
            self.dialog = dialog;
        }
    }

    /// `.content`: `bg`, scrolling, padding 24; the `.page` inside is at most 1440 wide
    /// and centered.
    fn content(&mut self, ui: &mut Ui, rect: Rect) {
        let mut area = ui.new_child(
            UiBuilder::new()
                .id_salt("content")
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let route = self.route;
        let mut scroll = ScrollArea::vertical()
            .id_salt("content")
            .auto_shrink([false, false]);
        // `nav()` sets `scrollTop = 0`.
        if self.scrolled_for != Some(route) {
            scroll = scroll.vertical_scroll_offset(0.0);
            self.scrolled_for = Some(route);
        }
        scroll.show(&mut area, |ui| {
            let inner = rect.width() - 2.0 * CONTENT_PADDING;
            let width = inner.min(PAGE_MAX_WIDTH);
            let left = (inner - width) / 2.0;
            let page = Rect::from_min_size(
                ui.cursor().min + vec2(CONTENT_PADDING + left, CONTENT_PADDING),
                vec2(width, 0.0),
            );
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(page)
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(width);
            pages::show(&mut col, route);
            let used = col.min_rect().height();
            ui.allocate_space(vec2(rect.width(), used + 2.0 * CONTENT_PADDING));
        });
    }

    /// The shell's `.modal` (`dlg`): About, or the Quit confirmation.
    fn dialog(&mut self, ui: &mut Ui) {
        let Some(dialog) = self.dialog else {
            return;
        };
        let ctx = ui.ctx().clone();
        let mut close = false;
        let mut quit = false;
        let response = overlay::modal(&ctx, Id::unique("shell-dialog"), false, |ui| match dialog {
            Dialog::About => {
                overlay::modal_header(ui, Tone::Info, Icon::Info, "About MigrateX");
                overlay::modal_body(ui, |ui| {
                    overlay::modal_text(
                        ui,
                        &format!(
                            "MigrateX {}\nRust + egui, Windows desktop, offline first.\n\n\
                             Every operation in this build is simulated. No files, apps or \
                             settings on this PC are read or changed.",
                            env!("CARGO_PKG_VERSION")
                        ),
                    );
                });
                overlay::modal_footer(ui, |ui| {
                    if Button::new("Close").primary().show(ui).clicked() {
                        close = true;
                    }
                });
            }
            Dialog::Quit => {
                overlay::modal_header(ui, Tone::Err, Icon::Alert, "Quit MigrateX?");
                overlay::modal_body(ui, |ui| {
                    overlay::modal_text(
                        ui,
                        "Running jobs keep their last checkpoint and can be resumed on next \
                         start.",
                    );
                });
                overlay::modal_footer(ui, |ui| {
                    if Button::new("Cancel").show(ui).clicked() {
                        close = true;
                    }
                    if Button::new("Quit").kind(Kind::Danger).show(ui).clicked() {
                        quit = true;
                    }
                });
            }
        });
        if close || response.should_close() {
            self.dialog = None;
        }
        if quit {
            self.dialog = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

/// The application menu button: a 32px `.icon-btn` holding a 26px round `.logo` with
/// the workspace initials (11px 600, `surface` on `text`).
fn avatar_button(ui: &mut Ui) -> Response {
    let response = button::icon_button(ui, Icon::User, 0.0);
    let p = theme::palette(ui);
    let center = response.rect.center();
    ui.painter().circle_filled(center, 13.0, p.text);
    let g = typography::control(11.0, 600.0).galley(ui, "AC", p.surface, None);
    ui.painter().galley(center - g.size() / 2.0, g, p.surface);
    response
}

/// An icon-only control's `aria-label`.
fn name(response: &Response, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
}

/// A theme option's trailing 14px check in the item's `text` color.
fn trailing_check(ui: &Ui, item: &Response) {
    let p = theme::palette(ui);
    let at = Rect::from_center_size(
        pos2(item.rect.right() - 10.0 - 7.0, item.rect.center().y),
        Vec2::splat(14.0),
    );
    icons::paint(ui.painter(), at, Icon::Check, p.text);
}

/// A search result's `.t-cap` kind at the item's end.
fn caption_at_end(ui: &Ui, item: &Response, caption: &str) {
    let p = theme::palette(ui);
    let g = typography::T_CAP.galley(ui, caption, p.text3, None);
    let at = pos2(
        item.rect.right() - 10.0 - g.size().x,
        item.rect.center().y - g.size().y / 2.0,
    );
    ui.painter().galley(at, g, p.text3);
}

/// `.mi.faint` with `padding:12px 10px`: the empty search.
fn no_results(ui: &mut Ui, query: &str) {
    let p = theme::palette(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            text::text(
                ui,
                typography::T_BODY13,
                p.text3,
                &format!("No results for “{}”. Try a screen name.", query.trim()),
            );
        });
}

#[cfg(test)]
mod tests {
    use eframe::egui::{
        Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Shape,
    };

    use super::*;
    use crate::ui::theme::colors::LIGHT;

    fn ctx() -> Context {
        let ctx = Context::default();
        theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    /// One frame of the shell in a `size` window (the probe's viewport is 1416×808).
    fn frame(ctx: &Context, shell: &mut Shell, size: Vec2, events: Vec<Event>) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| shell.show(ui));
        output.textures_delta.clear();
        output
    }

    const PROBE: Vec2 = vec2(1416.0, 808.0);

    fn settle(ctx: &Context, shell: &mut Shell) -> Vec<Shape> {
        frame(ctx, shell, PROBE, vec![]);
        frame(ctx, shell, PROBE, vec![])
            .shapes
            .into_iter()
            .map(|c| c.shape)
            .collect()
    }

    fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
        fn walk(s: &Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                Shape::Text(t) => out.push((
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(s, &mut out));
        out
    }

    fn text_rect(shapes: &[Shape], label: &str) -> Rect {
        texts(shapes)
            .into_iter()
            .find(|t| t.0 == label)
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("no {label}"))
    }

    /// The brand image: the one textured mesh in the frame.
    fn logo_rect(shapes: &[Shape]) -> Rect {
        fn walk(shape: &Shape, out: &mut Vec<Rect>) {
            match shape {
                Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => out.push(
                    Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>()),
                ),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(s, &mut out));
        assert_eq!(out.len(), 1, "{out:?}");
        out[0]
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 0.1
    }

    fn click(ctx: &Context, shell: &mut Shell, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, shell, PROBE, vec![Event::PointerMoved(at)]);
        frame(ctx, shell, PROBE, vec![button(true)]);
        frame(ctx, shell, PROBE, vec![button(false)]);
    }

    /// Edge, `frag_shell` on Devices: nav labels at x 46 centered on their 36px rows from
    /// y 58, 2 apart; the brand name at 54; crumbs at 300, 380.23 and 453.91 centered on
    /// the bar's 55px; the 400px search at 584.17; the menu buttons end 16 from the right.
    #[test]
    fn the_shell_matches_the_probe() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::page(Page::Devices));
        let shapes = settle(&ctx, &mut shell);
        for (i, label) in ["Dashboard", "Migration", "Devices", "Settings"]
            .iter()
            .zip([0.0, 1.0, 2.0, 8.0])
            .map(|(l, i)| (i, *l))
        {
            let r = text_rect(&shapes, label);
            assert_eq!(r.left(), 46.0, "{label}");
            assert!(near(r.center().y, 58.0 + 38.0 * i + 18.0), "{label} {r:?}");
        }
        // Every `.nav` label is `text` (`button{color:inherit}`, Q-007).
        let label_color = |label: &str| {
            shapes
                .iter()
                .find_map(|s| match s {
                    Shape::Text(t) if t.galley.text() == label && t.pos.x == 46.0 => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .expect(label)
        };
        assert_eq!(label_color("Migration"), LIGHT.text);
        assert_eq!(label_color("Devices"), LIGHT.text);
        // `.nav.on::before`: 3×20 at the sidebar's edge, 8 inside the 36px row.
        assert!(shapes.iter().any(|s| matches!(s, Shape::Rect(r)
            if r.rect == Rect::from_min_size(pos2(0.0, 134.0 + 8.0), vec2(3.0, 20.0))
                && r.fill == LIGHT.text)));
        let brand = text_rect(&shapes, "MigrateX");
        assert_eq!(brand.left(), 54.0);
        assert!(near(brand.center().y, 28.0));
        let crumb = |label: &str| {
            texts(&shapes)
                .into_iter()
                .filter(|t| t.0 == label && t.1.top() < 56.0)
                .map(|t| t.1)
                .next_back()
                .expect(label)
        };
        assert_eq!(crumb("MigrateX").left(), 300.0);
        assert!(
            near(crumb("Devices").left(), 380.23),
            "{:?}",
            crumb("Devices")
        );
        assert!(near(crumb("Device Manager").left(), 453.91));
        assert!(near(crumb("Device Manager").center().y, 27.5));
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.rect.size() == vec2(400.0, 32.0) => Some(r.rect),
                _ => None,
            })
            .expect("search box");
        assert!(near(search.left(), 584.17), "{search:?}");
        assert_eq!(search.top(), 11.5);
        let avatar = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Circle(c) if c.radius == 13.0 => Some(c.center),
                _ => None,
            })
            .expect("avatar");
        assert_eq!(avatar, pos2(1384.0, 27.5));
        // The version caption: `padding:8px` at the sidebar's bottom.
        let caption = text_rect(&shapes, &version_caption());
        assert_eq!(caption.min, pos2(16.0, 808.0 - 12.0 - 8.0 - 16.0));
    }

    #[test]
    fn the_toggle_and_a_narrow_window_collapse_the_sidebar() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        assert!(shell.expanded(PROBE.x));
        // The toggle: 32px at 16 past the sidebar, centered on the bar.
        click(&ctx, &mut shell, pos2(240.0 + 16.0 + 16.0, 27.5));
        assert!(!shell.expanded(PROBE.x));
        let shapes = settle(&ctx, &mut shell);
        assert!(
            !texts(&shapes)
                .iter()
                .any(|t| t.0 == "Dashboard" && t.1.left() < 64.0),
            "collapsed: icons only"
        );
        // The 28px logo stays 8 into the 12-padded rail.
        let logo = logo_rect(&shapes);
        assert_eq!(
            logo,
            Rect::from_min_size(pos2(16.0, 12.0 + 2.0), vec2(28.0, 28.0))
        );
        // The Dashboard's empty crumbs keep their flex slot: the search starts at
        // 64 + 16 + 32 + 12 + 0 + 12 + 16 (328 expanded).
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r) if r.rect.size() == vec2(400.0, 32.0) => Some(r.rect),
                _ => None,
            })
            .expect("search box");
        assert_eq!(search.left(), 152.0);
        click(&ctx, &mut shell, pos2(64.0 + 16.0 + 16.0, 27.5));
        assert!(shell.expanded(PROBE.x));
        assert!(!shell.expanded(NARROW_WIDTH - 1.0));
    }

    #[test]
    fn nav_crumbs_and_menus_navigate() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        // Packages, the fourth `.nav`.
        click(&ctx, &mut shell, pos2(100.0, 58.0 + 38.0 * 3.0 + 18.0));
        assert_eq!(shell.route, Route::page(Page::Packages));
        // The `MigrateX` crumb leads home.
        click(&ctx, &mut shell, pos2(310.0, 27.5));
        assert_eq!(shell.route, Route::page(Page::Dashboard));
        // The application menu: Settings is its first item.
        click(&ctx, &mut shell, pos2(1384.0, 27.5));
        settle(&ctx, &mut shell);
        let shapes = settle(&ctx, &mut shell);
        let settings = texts(&shapes)
            .into_iter()
            .filter(|t| t.0 == "Settings" && t.1.left() > 1000.0)
            .map(|t| t.1)
            .next()
            .expect("menu item");
        click(&ctx, &mut shell, settings.center());
        assert_eq!(shell.route, Route::page(Page::Settings));
    }

    fn type_in_search(ctx: &Context, shell: &mut Shell, text: &str) {
        click(ctx, shell, pos2(700.0, 27.5));
        frame(ctx, shell, PROBE, vec![Event::Text(text.to_owned())]);
        settle(ctx, shell);
    }

    #[test]
    fn search_lists_screens_and_opens_the_pick() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        type_in_search(&ctx, &mut shell, "backup");
        assert!(shell.search_open);
        let shapes = settle(&ctx, &mut shell);
        let item = text_rect(&shapes, "Backup Configuration");
        assert!(item.top() > 56.0, "under the box");
        click(&ctx, &mut shell, item.center());
        assert_eq!(shell.route, Route::new(Page::Migration, "backup"));
        assert!(!shell.search_open && shell.query.is_empty());
    }

    #[test]
    fn search_keys_and_outside_clicks() {
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        type_in_search(&ctx, &mut shell, "plug");
        frame(&ctx, &mut shell, PROBE, vec![key(Key::Enter)]);
        assert_eq!(
            shell.route,
            Route::page(Page::Plugins),
            "Enter opens the first"
        );

        type_in_search(&ctx, &mut shell, "zzz");
        let shapes = settle(&ctx, &mut shell);
        assert!(
            texts(&shapes)
                .iter()
                .any(|t| t.0 == "No results for “zzz”. Try a screen name.")
        );
        frame(&ctx, &mut shell, PROBE, vec![key(Key::Escape)]);
        assert!(
            !shell.search_open && shell.query.is_empty(),
            "Escape clears"
        );

        type_in_search(&ctx, &mut shell, "rep");
        click(&ctx, &mut shell, pos2(800.0, 600.0));
        assert!(!shell.search_open, "a click outside closes");
        assert_eq!(shell.route, Route::page(Page::Plugins));
    }

    #[test]
    fn the_theme_menu_sets_the_preference() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        click(&ctx, &mut shell, pos2(1344.0, 27.5));
        settle(&ctx, &mut shell);
        let shapes = settle(&ctx, &mut shell);
        // `.menu` at `right:0;top:38px` under the button (right edge 1360), 200 wide:
        // the heading sits 1 + 4 + 10 in and 1 + 4 + 6 down.
        let heading = text_rect(&shapes, "THEME");
        // egui places popups on whole pixels: 61 for CSS's 60.5.
        assert_eq!(heading.left(), 1360.0 - 200.0 + 15.0);
        assert!(
            (heading.top() - (11.5 + 38.0 + 11.0)).abs() <= 0.5,
            "{heading:?}"
        );
        click(&ctx, &mut shell, text_rect(&shapes, "Dark").center());
        assert_eq!(ctx.options(|o| o.theme_preference), ThemePreference::Dark);
    }

    #[test]
    fn quit_asks_first_then_closes_the_window() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        shell.dialog = Some(Dialog::Quit);
        let shapes = settle(&ctx, &mut shell);
        click(&ctx, &mut shell, text_rect(&shapes, "Cancel").center());
        assert_eq!(shell.dialog, None, "Cancel keeps the app open");

        shell.dialog = Some(Dialog::Quit);
        let shapes = settle(&ctx, &mut shell);
        let at = text_rect(&shapes, "Quit").center();
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, &mut shell, PROBE, vec![Event::PointerMoved(at)]);
        frame(&ctx, &mut shell, PROBE, vec![button(true)]);
        let out = frame(&ctx, &mut shell, PROBE, vec![button(false)]);
        let closes = out
            .viewport_output
            .values()
            .any(|v| v.commands.contains(&ViewportCommand::Close));
        assert!(closes);
    }

    /// At the minimum window (960×640, sidebar expanded) a long breadcrumb shrinks, as
    /// `.crumbs{min-width:0;overflow:hidden}` does: the search keeps 120 and stays clear
    /// of the right-hand group, and the current screen ends in `…`.
    #[test]
    fn a_long_breadcrumb_shrinks_at_the_minimum_window() {
        let ctx = ctx();
        let mut shell = Shell::default();
        shell.go(Route::new(Page::Migration, "transfer"));
        let size = vec2(960.0, 640.0);
        frame(&ctx, &mut shell, size, vec![]);
        let shapes: Vec<Shape> = frame(&ctx, &mut shell, size, vec![])
            .shapes
            .into_iter()
            .map(|c| c.shape)
            .collect();
        let search = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Rect(r)
                    if r.rect.height() == 32.0
                        && r.rect.top() == 11.5
                        && r.rect.width() >= 100.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("search box");
        assert_eq!(search.width(), SEARCH_MIN);
        let badge = text_rect(&shapes, "Simulated");
        // The badge's text starts 8 + 12 + 4 into the badge.
        assert!(
            search.right() + 12.0 <= badge.left() - 24.0,
            "{search:?} {badge:?}"
        );
        let last = shapes
            .iter()
            .find_map(|s| match s {
                Shape::Text(t) if t.galley.text().starts_with("Transfer") && t.pos.y < 56.0 => {
                    Some(t.clone())
                }
                _ => None,
            })
            .expect("current crumb");
        assert!(last.galley.elided, "ends in …");
        let right = last.pos.x + last.galley.size().x;
        assert!(
            right + 12.0 + 16.0 <= search.left() + 0.01,
            "{right} {search:?}"
        );
    }

    /// The sidebar's Migration returns to the step last shown (`nav('migration',
    /// st.step)`); other pages open at their default.
    #[test]
    fn migration_remembers_its_step() {
        let ctx = ctx();
        let mut shell = Shell::default();
        settle(&ctx, &mut shell);
        shell.go(Route::new(Page::Migration, "methods"));
        shell.go(Route::page(Page::Dashboard));
        click(&ctx, &mut shell, pos2(100.0, 58.0 + 38.0 + 18.0));
        assert_eq!(shell.route, Route::new(Page::Migration, "methods"));
        shell.go(Route::new(Page::Devices, "details"));
        shell.go(Route::page(Page::Dashboard));
        click(&ctx, &mut shell, pos2(100.0, 58.0 + 38.0 * 2.0 + 18.0));
        assert_eq!(shell.route, Route::page(Page::Devices));
    }

    /// A new route starts scrolled to the top (`scrollTop = 0`).
    #[test]
    fn a_new_route_scrolls_to_the_top() {
        let ctx = ctx();
        let mut shell = Shell::default();
        let size = vec2(1416.0, 200.0);
        let title_y = |shapes: &[Shape], label: &str| {
            texts(shapes)
                .into_iter()
                // The placeholder's centered title, not the crumb.
                .find(|t| t.0 == label && t.1.center().x > 700.0)
                .map(|t| t.1.top())
                .unwrap_or(f32::NAN)
        };
        let run = |shell: &mut Shell, events| -> Vec<Shape> {
            frame(&ctx, shell, size, events)
                .shapes
                .into_iter()
                .map(|c| c.shape)
                .collect()
        };
        run(&mut shell, vec![]);
        let top = title_y(&run(&mut shell, vec![]), "Dashboard");
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        };
        run(
            &mut shell,
            vec![Event::PointerMoved(pos2(800.0, 150.0)), wheel],
        );
        for _ in 0..30 {
            run(&mut shell, vec![]);
        }
        let scrolled = title_y(&run(&mut shell, vec![]), "Dashboard");
        assert!(scrolled < top, "the page scrolled: {scrolled} < {top}");
        shell.go(Route::page(Page::Reports));
        run(&mut shell, vec![]);
        assert_eq!(title_y(&run(&mut shell, vec![]), "Reports"), top);
    }

    /// Icon-only controls carry the mockup's `aria-label`s.
    #[test]
    fn icon_controls_have_accessible_names() {
        let ctx = ctx();
        ctx.enable_accesskit();
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, PROBE, vec![]);
        let out = frame(&ctx, &mut shell, PROBE, vec![]);
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        for name in [
            "Toggle sidebar",
            "Notifications, 0 unread",
            "Theme: light",
            "Application menu",
            "Job Center",
        ] {
            assert!(labels.iter().any(|l| l == name), "{name} in {labels:?}");
        }
    }
}
