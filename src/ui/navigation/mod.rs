//! Sidebar and page navigation (`design/mockups/Main.dc.html`): the pages, their
//! sub-screens, the breadcrumb, the screen search, and the `.sb` sidebar.

use eframe::egui::{
    Align, Color32, ColorImage, CornerRadius, CursorIcon, Id, Layout, Rect, Response, Role, Sense,
    TextureFilter, TextureHandle, TextureOptions, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::ui::components::badge;
use crate::ui::components::overlay::{self, TipSide};
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::typography::{self, TextSpec};
use crate::ui::theme::{self};

/// A sidebar destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Migration,
    Devices,
    Packages,
    Jobs,
    Notifications,
    Reports,
    Plugins,
    Settings,
}

impl Page {
    /// Sidebar order.
    pub const ALL: [Page; 9] = [
        Page::Dashboard,
        Page::Migration,
        Page::Devices,
        Page::Packages,
        Page::Jobs,
        Page::Notifications,
        Page::Reports,
        Page::Plugins,
        Page::Settings,
    ];

    /// The sidebar label.
    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Dashboard",
            Page::Migration => "Migration",
            Page::Devices => "Devices",
            Page::Packages => "Packages",
            Page::Jobs => "Job Center",
            Page::Notifications => "Notifications",
            Page::Reports => "Reports",
            Page::Plugins => "Plugins",
            Page::Settings => "Settings",
        }
    }

    /// The breadcrumb label (`pageLabel`).
    pub fn title(self) -> &'static str {
        match self {
            Page::Packages => "Package Manager",
            Page::Plugins => "Plugin Manager",
            _ => self.label(),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Page::Dashboard => Icon::Dashboard,
            Page::Migration => Icon::Migrate,
            Page::Devices => Icon::Devices,
            Page::Packages => Icon::Package,
            Page::Jobs => Icon::Jobs,
            Page::Notifications => Icon::Bell,
            Page::Reports => Icon::Reports,
            Page::Plugins => Icon::Plugins,
            Page::Settings => Icon::Settings,
        }
    }
}

/// A wizard step (`D.steps`): its key, stepper group and label, and screen title.
pub struct Step {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub title: &'static str,
}

const fn step(
    key: &'static str,
    group: &'static str,
    label: &'static str,
    title: &'static str,
) -> Step {
    Step {
        key,
        group,
        label,
        title,
    }
}

/// The migration wizard's steps, in order.
pub const STEPS: [Step; 16] = [
    step("start", "Setup", "Devices", "New Migration"),
    step(
        "diagnostics",
        "Setup",
        "Diagnostics",
        "Read-only Diagnostics",
    ),
    step("scan", "Setup", "Scan", "Application Scanner"),
    step("items", "Select", "Items", "Item Selection"),
    step("methods", "Select", "Methods", "Migration Methods"),
    step("deps", "Select", "Dependencies", "Dependencies"),
    step("package", "Package", "Package", "Package Configuration"),
    step("backup", "Package", "Backup", "Backup Configuration"),
    step("transfer", "Package", "Transfer", "Transfer Configuration"),
    step("validate", "Package", "Validate", "Package Validation"),
    step("preview", "Review", "Preview", "Migration Preview"),
    step("conflicts", "Review", "Conflicts", "Conflict Resolution"),
    step("confirm", "Review", "Confirm", "Final Confirmation"),
    step("progress", "Run", "Progress", "Migration Progress"),
    step("verify", "Run", "Verify", "Verification"),
    step("results", "Run", "Results", "Migration Results"),
];

/// The Devices page's views, key and title (`devSubLabel`).
pub const DEVICE_VIEWS: [(&str, &str); 4] = [
    ("manager", "Device Manager"),
    ("discovery", "Device Discovery"),
    ("details", "Device Details"),
    ("diagnostics", "Diagnostics"),
];

/// Where the shell is: a page and, for Migration and Devices, the step or view key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub page: Page,
    pub sub: &'static str,
}

impl Route {
    pub const fn new(page: Page, sub: &'static str) -> Self {
        Self { page, sub }
    }

    /// The page's default screen: the first step, the device manager, or the page.
    pub const fn page(page: Page) -> Self {
        let sub = match page {
            Page::Migration => "start",
            Page::Devices => "manager",
            _ => "",
        };
        Self { page, sub }
    }

    /// The screen's title: the step's or view's for Migration and Devices (`Recovery`
    /// for the recovery screen), the page's otherwise.
    pub fn title(self) -> &'static str {
        match self.page {
            Page::Migration if self.sub == "recovery" => "Recovery",
            Page::Migration => STEPS
                .iter()
                .find(|s| s.key == self.sub)
                .map_or(self.page.title(), |s| s.title),
            Page::Devices => DEVICE_VIEWS
                .iter()
                .find(|v| v.0 == self.sub)
                .map_or(self.page.title(), |v| v.1),
            _ => self.page.title(),
        }
    }

    /// Breadcrumb parts, each with where it leads; the last is the current screen.
    /// The Dashboard has none (`crumbs` there renders nothing). The page crumb keeps the
    /// current wizard step but takes Devices back to its manager (`nav(st.page, …)`).
    pub fn crumbs(self) -> Vec<(&'static str, Route)> {
        let home = ("MigrateX", Route::page(Page::Dashboard));
        match self.page {
            Page::Dashboard => Vec::new(),
            Page::Migration => vec![home, (self.page.title(), self), (self.title(), self)],
            Page::Devices => vec![
                home,
                (self.page.title(), Route::page(Page::Devices)),
                (self.title(), self),
            ],
            _ => vec![home, (self.page.title(), self)],
        }
    }
}

/// The screens the global search finds (`scr`): label, icon, destination.
pub const SCREENS: [(&str, Icon, Route); 28] = [
    ("Dashboard", Icon::Dashboard, Route::page(Page::Dashboard)),
    (
        "New Migration",
        Icon::Migrate,
        Route::new(Page::Migration, "start"),
    ),
    (
        "Read-only Diagnostics",
        Icon::Activity,
        Route::new(Page::Migration, "diagnostics"),
    ),
    (
        "Application Scanner",
        Icon::Scan,
        Route::new(Page::Migration, "scan"),
    ),
    (
        "Item Selection",
        Icon::List,
        Route::new(Page::Migration, "items"),
    ),
    (
        "Migration Methods",
        Icon::Sliders,
        Route::new(Page::Migration, "methods"),
    ),
    (
        "Dependencies",
        Icon::Layers,
        Route::new(Page::Migration, "deps"),
    ),
    (
        "Package Configuration",
        Icon::Package,
        Route::new(Page::Migration, "package"),
    ),
    (
        "Backup Configuration",
        Icon::Archive,
        Route::new(Page::Migration, "backup"),
    ),
    (
        "Transfer Configuration",
        Icon::Link,
        Route::new(Page::Migration, "transfer"),
    ),
    (
        "Package Validation",
        Icon::Shieldcheck,
        Route::new(Page::Migration, "validate"),
    ),
    (
        "Migration Preview",
        Icon::Eye,
        Route::new(Page::Migration, "preview"),
    ),
    (
        "Conflict Resolution",
        Icon::Alert,
        Route::new(Page::Migration, "conflicts"),
    ),
    (
        "Final Confirmation",
        Icon::Checkc,
        Route::new(Page::Migration, "confirm"),
    ),
    (
        "Migration Progress",
        Icon::Loader,
        Route::new(Page::Migration, "progress"),
    ),
    (
        "Recovery",
        Icon::Undo,
        Route::new(Page::Migration, "recovery"),
    ),
    (
        "Verification",
        Icon::Shieldcheck,
        Route::new(Page::Migration, "verify"),
    ),
    (
        "Migration Results",
        Icon::Flag,
        Route::new(Page::Migration, "results"),
    ),
    (
        "Device Manager",
        Icon::Devices,
        Route::new(Page::Devices, "manager"),
    ),
    (
        "Device Discovery",
        Icon::Radio,
        Route::new(Page::Devices, "discovery"),
    ),
    (
        "Device Details",
        Icon::Cpu,
        Route::new(Page::Devices, "details"),
    ),
    (
        "Diagnostics",
        Icon::Activity,
        Route::new(Page::Devices, "diagnostics"),
    ),
    ("Job Center", Icon::Jobs, Route::page(Page::Jobs)),
    (
        "Package Manager",
        Icon::Package,
        Route::page(Page::Packages),
    ),
    (
        "Notifications",
        Icon::Bell,
        Route::page(Page::Notifications),
    ),
    ("Reports", Icon::Reports, Route::page(Page::Reports)),
    ("Plugin Manager", Icon::Plugins, Route::page(Page::Plugins)),
    ("Settings", Icon::Settings, Route::page(Page::Settings)),
];

/// Screens whose label contains `query`, case ignored, at most five (`pushG`); every
/// screen's first five when the query is blank.
pub fn search_screens(query: &str) -> Vec<&'static (&'static str, Icon, Route)> {
    let q = query.trim().to_lowercase();
    SCREENS
        .iter()
        .filter(|s| s.0.to_lowercase().contains(&q))
        .take(5)
        .collect()
}

/// `.sb` widths: expanded and `.min`.
pub const SIDEBAR_WIDTH: f32 = 240.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 64.0;
/// Below this window width the sidebar stays collapsed (`narrow`).
pub const NARROW_WIDTH: f32 = 900.0;

/// `.nav`: 36 high, radius 7, 13px 500 (600 when on).
const NAV_HEIGHT: f32 = 36.0;
const NAV_GAP: f32 = 2.0;
const NAV_TEXT: TextSpec = typography::control(13.0, 500.0);
/// `.sb-brand`: 15px 600 on a 20px line.
const BRAND_TEXT: TextSpec = TextSpec::new(15.0, 20.0, 600.0);
/// The brand image's side.
pub const LOGO_SIZE: f32 = 28.0;

/// The `.sb` sidebar, filling `ui`'s height: the brand, one `.nav` per page (`counts`
/// gives each page's badge, 0 for none), and the version caption. Collapsed, it shows
/// icons only, with tooltips. Returns the page clicked.
pub fn sidebar(
    ui: &mut Ui,
    current: Page,
    expanded: bool,
    counts: &dyn Fn(Page) -> usize,
    version: &str,
) -> Option<Page> {
    let p = theme::palette(ui);
    let width = if expanded {
        SIDEBAR_WIDTH
    } else {
        SIDEBAR_MIN_WIDTH
    };
    let full = Rect::from_min_size(ui.cursor().min, vec2(width, ui.available_height()));
    ui.allocate_rect(full, Sense::hover());
    ui.painter().rect_filled(full, 0, p.surface);
    // `border-right:1px solid var(--border)`, inside the width.
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(full.right() - 1.0, full.top()), full.max),
        0,
        p.border,
    );
    // Padding 12px 8px; the border takes the last pixel.
    let inner = Rect::from_min_max(
        full.min + vec2(8.0, 12.0),
        pos2(full.right() - 1.0 - 8.0, full.bottom() - 12.0),
    );
    let mut col = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    col.spacing_mut().item_spacing = vec2(0.0, NAV_GAP);
    brand(&mut col, expanded);
    // `.sb-brand{margin-bottom:12px}` on top of the 2px gap.
    col.add_space(12.0);
    let mut clicked = None;
    for page in Page::ALL {
        let count = if expanded && page != Page::Migration {
            counts(page)
        } else {
            0
        };
        if nav_item(&mut col, page, page == current, expanded, count).clicked() {
            clicked = Some(page);
        }
    }
    if expanded {
        // `.sp` pushes the caption to the bottom: `padding:8px`, 12/16 `text3`.
        let g = typography::T_CAP.galley(&col, version, p.text3, None);
        let at = pos2(inner.left() + 8.0, inner.bottom() - 8.0 - 16.0);
        col.painter().galley(at, g, p.text3);
    }
    clicked
}

/// `.sb-brand`: 32 high, padding 0 8, the logo and, expanded, the name 10px after it.
fn brand(ui: &mut Ui, expanded: bool) {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let logo = Rect::from_min_size(
        pos2(rect.left() + 8.0, rect.center().y - LOGO_SIZE / 2.0),
        vec2(LOGO_SIZE, LOGO_SIZE),
    );
    paint_logo(ui, logo);
    if expanded {
        let g = BRAND_TEXT.galley(ui, crate::app::APP_NAME, p.text, None);
        let at = pos2(logo.right() + 10.0, rect.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, p.text);
    }
}

/// The brand image (`Icon.png`, byte-identical to the mockup's `/_blob/142d91e7…`) at
/// 28px, from `assets/brand/logo-56.png` (`scripts/brand/logo.ps1`), loaded once per
/// context. Mipmaps keep it smooth below 2x. Settings' About card draws it at 56px.
pub fn paint_logo(ui: &Ui, rect: Rect) {
    let id = Id::unique("brand-logo");
    // Load outside `data_mut`: `load_texture` takes the context lock too.
    let texture = match ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        Some(texture) => texture,
        None => {
            let texture = ui
                .ctx()
                .load_texture("brand-logo", logo_image(), LOGO_OPTIONS);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        }
    };
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
}

const LOGO_PNG: &[u8] = include_bytes!("../../../assets/brand/logo-56.png");

const LOGO_OPTIONS: TextureOptions = TextureOptions {
    mipmap_mode: Some(TextureFilter::Linear),
    ..TextureOptions::LINEAR
};

/// The decoded logo. The PNG is built into the binary, so failure is a build defect: a
/// test decodes it.
fn logo_image() -> ColorImage {
    match eframe::icon_data::from_png_bytes(LOGO_PNG) {
        Ok(icon) => ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        ),
        Err(_) => ColorImage::filled([1, 1], Color32::TRANSPARENT),
    }
}

/// One `.nav` button: an 18px icon and, expanded, the label 10px after it and a
/// `.count` at the end. `.on` fills `surface2`, turns 600, and draws a 3px bar on the
/// sidebar's left edge; hover fills `surface2`. Content is always `text`:
/// `:is(.mx,.page) button{color:inherit}` outranks `.nav{color:var(--text2)}` (Q-007).
fn nav_item(ui: &mut Ui, page: Page, on: bool, expanded: bool, count: usize) -> Response {
    let p = theme::palette(ui);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), NAV_HEIGHT), Sense::click());
    let hovered = response.hovered();
    let color = p.text;
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if on || hovered {
            painter.rect_filled(rect, CornerRadius::same(7), p.surface2);
        }
        if on {
            // `::before`: left -8px, top and bottom 8px, 3 wide, radius 0 3 3 0.
            let bar = Rect::from_min_max(
                pos2(rect.left() - 8.0, rect.top() + 8.0),
                pos2(rect.left() - 5.0, rect.bottom() - 8.0),
            );
            painter.rect_filled(
                bar,
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 3,
                    se: 3,
                },
                p.text,
            );
        }
        // Collapsed: `justify-content:center;padding:0`.
        let icon_x = if expanded {
            rect.left() + 10.0
        } else {
            rect.center().x - 9.0
        };
        let icon = Rect::from_min_size(pos2(icon_x, rect.center().y - 9.0), vec2(18.0, 18.0));
        icons::paint(painter, icon, page.icon(), color);
        if expanded {
            let weight = if on { 600.0 } else { 500.0 };
            let g = NAV_TEXT
                .with_weight(weight)
                .galley(ui, page.label(), color, None);
            let at = pos2(icon.right() + 10.0, rect.center().y - g.size().y / 2.0);
            ui.painter().galley(at, g, color);
        }
    }
    if count > 0 {
        let label = count.to_string();
        let mut end = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    rect.min,
                    pos2(rect.right() - 10.0, rect.bottom()),
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        badge::count(&mut end, &label);
    }
    if !expanded {
        overlay::tip(ui, &response, page.label(), TipSide::Right);
    }
    // `aria-label`: the page name, shown or not.
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, page.label()));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crumbs_follow_the_mockup() {
        assert!(Route::page(Page::Dashboard).crumbs().is_empty());
        let labels = |r: Route| r.crumbs().iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(
            labels(Route::page(Page::Devices)),
            ["MigrateX", "Devices", "Device Manager"]
        );
        assert_eq!(
            labels(Route::new(Page::Migration, "methods")),
            ["MigrateX", "Migration", "Migration Methods"]
        );
        assert_eq!(
            labels(Route::new(Page::Migration, "recovery")),
            ["MigrateX", "Migration", "Recovery"]
        );
        assert_eq!(
            labels(Route::page(Page::Packages)),
            ["MigrateX", "Package Manager"]
        );
        assert_eq!(
            Route::page(Page::Packages).crumbs()[0].1,
            Route::page(Page::Dashboard)
        );
        // `nav(st.page, st.page === 'migration' ? st.step : undefined)`.
        let methods = Route::new(Page::Migration, "methods");
        assert_eq!(methods.crumbs()[1].1, methods);
        assert_eq!(
            Route::new(Page::Devices, "details").crumbs()[1].1,
            Route::page(Page::Devices)
        );
    }

    #[test]
    fn search_finds_screens_by_label() {
        let found = |q: &str| search_screens(q).iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(
            found("  CONFIG "),
            [
                "Package Configuration",
                "Backup Configuration",
                "Transfer Configuration"
            ]
        );
        assert_eq!(found("").len(), 5, "at most five per group");
        assert!(found("zzz").is_empty());
        assert_eq!(search_screens("plugin")[0].2, Route::page(Page::Plugins));
    }

    /// The built-in logo decodes to the 56px RGBA image `scripts/brand/logo.ps1` writes.
    #[test]
    fn the_logo_decodes() {
        let image = logo_image();
        assert_eq!(image.resolution(), [56, 56]);
        // Corners are transparent; the center is the opaque blue tile.
        assert_eq!(image[(0, 0)].a(), 0);
        assert_eq!(image[(28, 28)].a(), 255);
    }
}
