//! Application Scanner (`Scanner.dc.html` in the wizard): a read-only snapshot of the
//! source, one category a second, that a change on the source makes stale.

use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::{CHECK_ICO, CHECK_ICON, MigrationPage, NAME_TEXT};
use crate::application::services::workspace::{
    CategoryKind, CategoryState, RunStatus, Scan, WorkspaceState,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::Button;
use crate::ui::components::{Lead, surface, text};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::{self, Icon};
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_1_5, SPACE_2, SPACE_3, SPACE_4};
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Application Scanner";
const SUBTITLE_AFTER: &str = ": applications, development tools, settings and user data. Nothing is installed, moved or deleted.";
pub(super) const STALE_TITLE: &str = "Source changed after this snapshot";
/// The change list is fixed text, as in the mockup, its count with it.
const STALE_BEFORE: &str = "2 applications were updated on ";
const STALE_AFTER: &str = " (Docker Desktop 4.33.1 to 4.34.0, Node.js 20.16.0 to 20.17.0). The snapshot below is stale and not safe to migrate from until it is re-validated.";
const EMPTY_TEXT: &str = "Start the scan to list what can be migrated. It usually takes a few minutes on a real PC; this prototype simulates about ten seconds.";
pub(super) const DOES_NOT: [&str; 3] = [
    "Does not read file contents of private data.",
    "Does not export passwords or private keys.",
    "Does not need the internet.",
];
/// Icons: header buttons 14, the badge's lock 12, the aside's checks 14.
const BUTTON_ICON: f32 = 14.0;
const BADGE_ICON: f32 = 12.0;
const CHECK_MARK: f32 = 14.0;
/// `.split{grid-template-columns:minmax(0,1fr) 320px;gap:16px;align-items:start}`, one
/// column when the window is at most 1100 wide (`@media (max-width:1100px)`).
const ASIDE_WIDTH: f32 = 320.0;
const SPLIT_GAP: f32 = SPACE_4;
const SPLIT_MAX_WINDOW: f32 = 1100.0;
/// `.card-b.col` and the aside's column: 8 and 16 apart.
const BODY_GAP: f32 = SPACE_2;
const ASIDE_GAP: f32 = SPACE_4;
/// Category rows: `padding:9px 0;border-bottom:1px`, children 12 apart, centered; the
/// count `min-width:64px` at the end.
const ROW_PAD: f32 = 9.0;
/// The title's 20px line over the caption's 16.
const ROW_CONTENT: f32 = 36.0;
const RULE: f32 = 1.0;
const COUNT_WIDTH: f32 = 64.0;
const COUNT_TEXT: TextSpec = TextSpec::new(14.0, 20.0, 600.0);
/// `.kv` with `grid-template-columns:90px minmax(0,1fr)`; the ID in `.t-mono` 12px.
const KV_LABEL: f32 = 90.0;
/// A `<dd>` holding only a badge is 21 high: the inline badge sits on the text baseline
/// of its 20px line, 1 below its top.
const BADGE_DROP: f32 = 1.0;
const MONO_TEXT: TextSpec = TextSpec {
    face: Face::Mono,
    ..TextSpec::new(12.0, 20.0, 400.0)
};

pub(super) fn show(ui: &mut Ui, page: &MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let scan = &ws.scan;
    let source = page
        .choice
        .source
        .as_deref()
        .and_then(|id| ws.devices.iter().find(|d| d.id == id));
    let name = source.map_or("—", |d| d.name.as_str());
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::plain("Builds a read-only snapshot of "),
        Run::bold(name),
        Run::plain(SUBTITLE_AFTER),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        badge::badge(
            ui,
            Tone::Neutral,
            Some(Lead::Icon(Icon::Lock, BADGE_ICON)),
            "Read-only",
        );
        let start = || source.map(|d| Intent::StartScan(d.id.clone()));
        match scan.status {
            RunStatus::Idle => {
                let b = Button::new("Start scan")
                    .icon(Icon::Scan, BUTTON_ICON)
                    .primary();
                if b.show(ui).clicked() {
                    intent = start();
                }
            }
            RunStatus::Done => {
                let change = Button::new("Simulate source change")
                    .icon(Icon::Zap, BUTTON_ICON)
                    .enabled(!scan.stale);
                if change.show(ui).clicked() {
                    intent = Some(Intent::SimulateSourceChange);
                }
                let again = Button::new("Scan again").icon(Icon::Refresh, BUTTON_ICON);
                if again.show(ui).clicked() {
                    intent = start();
                }
            }
            RunStatus::Running | RunStatus::Blocked => {}
        }
    });
    if scan.stale {
        surface::callout(ui, Tone::Warn, Icon::Alert, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1_5);
            surface::callout_text(ui, &[Run::bold(STALE_TITLE)]);
            surface::callout_text(
                ui,
                &[
                    Run::plain(STALE_BEFORE),
                    Run::plain(name),
                    Run::plain(STALE_AFTER),
                ],
            );
            let b = Button::new("Re-validate snapshot").small().primary();
            if b.show(ui).clicked() {
                intent = Some(Intent::RevalidateScan);
            }
        });
    }
    let split = ui.ctx().viewport_rect().width() > SPLIT_MAX_WINDOW;
    if split {
        let width = ui.available_width();
        let main = width - ASIDE_WIDTH - SPLIT_GAP;
        let top = ui.cursor().min;
        let left = column(
            ui,
            "scan-main",
            Rect::from_min_size(top, vec2(main, 0.0)),
            |ui| {
                categories(ui, scan);
            },
        );
        let aside_rect = Rect::from_min_size(
            pos2(top.x + main + SPLIT_GAP, top.y),
            vec2(ASIDE_WIDTH, 0.0),
        );
        let right = column(ui, "scan-aside", aside_rect, |ui| aside(ui, scan, name));
        let bottom = left.max(right);
        ui.allocate_rect(
            Rect::from_min_max(top, pos2(top.x + width, bottom)),
            Sense::hover(),
        );
    } else {
        // One column: the grid's 16 between the cards, not the page's 20.
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = SPLIT_GAP;
            categories(ui, scan);
            aside(ui, scan, name);
        });
    }
    intent
}

/// A column of the `.split` grid at `rect`'s width; returns its bottom.
fn column(ui: &mut Ui, salt: &str, rect: Rect, add: impl FnOnce(&mut Ui)) -> f32 {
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
    child.spacing_mut().item_spacing.y = ASIDE_GAP;
    add(&mut child);
    child.min_rect().bottom()
}

/// The Scan categories card: status badge, thick bar, progress caption, the empty state
/// before the first scan, then a row per category.
fn categories(ui: &mut Ui, scan: &Scan) {
    let p = theme::palette(ui);
    let done = scan.status == RunStatus::Done;
    let (label, tone) = if scan.stale {
        ("Stale", Tone::Warn)
    } else if done {
        ("Snapshot ready", Tone::Ok)
    } else if scan.status == RunStatus::Running {
        ("Scanning", Tone::Info)
    } else {
        ("Not scanned", Tone::Neutral)
    };
    let bar = match (done, scan.stale) {
        (true, true) => Tone::Warn,
        (true, false) => Tone::Ok,
        (false, _) => Tone::Neutral,
    };
    let total = scan.categories.len();
    // A finished scan has scanned them all: "100% · 10 of 10 categories".
    let caption = format!(
        "{}% · {} of {total} categories",
        scan.percent(),
        scan.completed
    );
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Scan categories");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge::badge(ui, tone, None, label);
            });
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
            surface::bar(ui, scan.percent() as f32, bar, true);
            text::text(ui, typography::T_CAP, p.text3, &caption);
            if scan.status == RunStatus::Idle {
                surface::empty(
                    ui,
                    Icon::Scan,
                    Tone::Neutral,
                    "No snapshot yet",
                    EMPTY_TEXT,
                    |_| {},
                );
            }
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for (c, state) in scan.categories.iter().zip(scan.states()) {
                    let (tone, icon, detail, count) = match state {
                        CategoryState::Waiting => (Tone::Neutral, Icon::Circle, "Waiting", None),
                        CategoryState::Scanning => (Tone::Neutral, Icon::Loader, "Scanning…", None),
                        CategoryState::Found => (
                            Tone::Ok,
                            kind_icon(c.kind),
                            c.detail.as_str(),
                            Some(c.count),
                        ),
                        CategoryState::Changed => (
                            Tone::Warn,
                            kind_icon(c.kind),
                            c.detail.as_str(),
                            Some(c.count),
                        ),
                    };
                    let count = count.map_or_else(|| "—".to_owned(), thousands);
                    row(ui, tone, icon, &c.title, detail, &count);
                }
            });
        });
    });
}

/// A category row: the tile, the title over its caption, and the count, all centered.
fn row(ui: &mut Ui, tone: Tone, icon: Icon, title: &str, detail: &str, count: &str) {
    let p = theme::palette(ui);
    ui.add_space(ROW_PAD);
    let size = vec2(ui.available_width(), ROW_CONTENT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing = vec2(SPACE_3, 0.0);
        surface::ico(ui, tone, icon, CHECK_ICO, CHECK_ICON);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let g = COUNT_TEXT.galley(ui, count, p.text, None);
            let (rect, _) = ui.allocate_exact_size(
                vec2(COUNT_WIDTH.max(g.size().x), g.size().y),
                Sense::hover(),
            );
            ui.painter()
                .galley(pos2(rect.right() - g.size().x, rect.top()), g, p.text);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                text::text(ui, NAME_TEXT, p.text, title);
                text::text(ui, typography::T_CAP, p.text3, detail);
            });
        });
    });
    ui.add_space(ROW_PAD);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), RULE), Sense::hover());
    ui.painter().rect_filled(rule, 0, p.border);
}

/// The Snapshot card and what the scan does not do.
fn aside(ui: &mut Ui, scan: &Scan, device: &str) {
    let p = theme::palette(ui);
    let done = scan.status == RunStatus::Done;
    let (label, tone) = if scan.stale {
        ("Stale", Tone::Warn)
    } else if done {
        ("Valid", Tone::Ok)
    } else {
        ("None", Tone::Neutral)
    };
    let taken = if done {
        let when = if scan.stale { "out of date" } else { "current" };
        format!("{} ({when})", scan.taken)
    } else {
        "—".to_owned()
    };
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "Snapshot");
        });
        surface::card_body(ui, false, |ui| {
            surface::kv(ui, KV_LABEL, |kv| {
                kv.row("ID", |ui| {
                    let id = if done { scan.snapshot.as_str() } else { "—" };
                    text::text(ui, MONO_TEXT, p.text, id);
                });
                kv.text("Device", device);
                kv.row("State", |ui| {
                    ui.add_space(BADGE_DROP);
                    badge::badge(ui, tone, None, label);
                });
                kv.text("Taken", &taken);
                kv.text("Method", "Read-only inventory");
            });
        });
    });
    surface::card(ui, |ui| {
        surface::card_header(ui, 20.0, |ui| {
            surface::card_title(ui, "What the scan does not do");
        });
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, BODY_GAP);
            for line in DOES_NOT {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(SPACE_2, 0.0);
                    // `align-items:flex-start`: the icon at the top of the first line.
                    let (icon, _) =
                        ui.allocate_exact_size(vec2(CHECK_MARK, CHECK_MARK), Sense::hover());
                    icons::paint(ui.painter(), icon, Icon::Check, p.text);
                    let g =
                        typography::T_BODY13.galley(ui, line, p.text, Some(ui.available_width()));
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, p.text);
                });
            }
        });
    });
}

/// The page's icon for a category (`CAT`).
fn kind_icon(kind: CategoryKind) -> Icon {
    match kind {
        CategoryKind::Applications => Icon::Package,
        CategoryKind::DevTools => Icon::Code,
        CategoryKind::Services => Icon::Zap,
        CategoryKind::Environment | CategoryKind::Wsl => Icon::Terminal,
        CategoryKind::Registry => Icon::Database,
        CategoryKind::Browsers => Icon::Globe,
        CategoryKind::UserFolders => Icon::Folder,
        CategoryKind::PackageManagers => Icon::Layers,
        CategoryKind::Drivers => Icon::Cpu,
    }
}

/// A count with `,` between thousands, as the mockup writes "12,480".
pub(super) fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
