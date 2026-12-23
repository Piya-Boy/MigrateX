//! Item Selection (`Items.dc.html` in the wizard): what to migrate from the source.
//! Items that cannot be migrated are listed but locked, so nothing is dropped silently.

use eframe::egui::{Align, CursorIcon, Id, Layout, Response, Sense, Ui, Vec2, vec2};

use super::MigrationPage;
use crate::application::services::workspace::{
    CatalogItem, Method, Support, WorkspaceState, item_size, total_size,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::button_name;
use crate::ui::components::form::{self, Input};
use crate::ui::components::table::{self, Col, Table};
use crate::ui::components::{measure_width, overlay, surface, text};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::{PAGE_GAP, SPACE_2};
use crate::ui::theme::typography::{self, Run, TextSpec};

const TITLE: &str = "Item Selection";
const SUBTITLE_AFTER: &str = ". Items that cannot be migrated automatically are shown, but locked, so nothing is silently dropped.";
pub(super) const RECOMMENDED: &str = "Select recommended";
pub(super) const CLEAR: &str = "Clear selection";
pub(super) const NO_MATCH: &str = "No items match";
const NO_MATCH_TEXT: &str = "Clear the filters to see every scanned item.";
const HINT_SOME: &str = "Next: choose a method for each selected item.";
const HINT_NONE: &str = "Select at least one item to continue.";
const DRAWER_NOTE: &str =
    "The recommendation is a suggestion. You choose the method for each item in the next step.";
/// `.row.wrap{gap:8px}`: the search, the chips, then the Support filter, each on its own
/// line at every page width (the chips alone are wider than what the search leaves).
const TOOLBAR_GAP: f32 = SPACE_2;
const SEARCH_WIDTH: f32 = 280.0;
/// `.chips{gap:6px}` across and down.
const CHIP_GAP: f32 = 6.0;
/// `label.row{gap:6px;font-size:12px}` around the `<select>`.
const LABEL_GAP: f32 = 6.0;
const LABEL_TEXT: TextSpec = TextSpec::new(12.0, 20.0, 400.0);
/// The `<select>`'s automatic width in Edge: its widest option, "Unsupported", padding,
/// and the arrow.
const SUPPORT_WIDTH: f32 = 123.0;
const SUPPORT_OPTIONS: [&str; 4] = ["All", "Supported", "Partial", "Unsupported"];
const BUTTON_ICON: f32 = 14.0;
const CHEVRON: f32 = 16.0;
/// `.rowbtn` inherits the cell's 13px, at the inline `font-weight:500`.
const NAME_TEXT: TextSpec = TextSpec::new(13.0, 20.0, 500.0);
/// `.card-f`'s `.t-sub` line.
const FOOTER_LINE: f32 = 18.0;
/// `.drawer-h`: the name over its caption; `.ico` 32 with a 16px icon.
const DRAWER_HEAD: f32 = 36.0;
const DRAWER_ICO: f32 = 32.0;
const DRAWER_ICON: f32 = 16.0;
/// `.kv` at the drawer's width: `minmax(110px,160px)` resolves to 160.
const KV_LABEL: f32 = 160.0;
const COLUMNS: [Col; 7] = [
    Col::CHECK,
    Col::AUTO,
    Col::AUTO,
    Col::AUTO,
    Col::NUM,
    Col::AUTO,
    Col::AUTO.right(),
];

/// What the table is sorted by (`key`, `dir`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Name,
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Sort {
    /// Name toggles its direction; from another column it starts ascending.
    fn by_name(self) -> Self {
        Self {
            key: SortKey::Name,
            descending: self.key == SortKey::Name && !self.descending,
        }
    }

    /// Size toggles its direction; from another column it starts descending.
    fn by_size(self) -> Self {
        Self {
            key: SortKey::Size,
            descending: self.key != SortKey::Size || !self.descending,
        }
    }

    /// The header icon: the direction on the sorted column, a dash on the other.
    fn icon(self, key: SortKey) -> Icon {
        match (self.key == key, self.descending) {
            (false, _) => Icon::Minus,
            (true, false) => Icon::ArrowU,
            (true, true) => Icon::ArrowD,
        }
    }
}

/// The step's own view state (`Items` component state): filters, sort, and the open
/// details drawer. It starts over each time the step is shown, as the component does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemsView {
    pub query: String,
    /// The category chip picked: 0 is All, then the categories in catalog order.
    pub category: usize,
    /// The Support filter: an index into `SUPPORT_OPTIONS`.
    pub support: usize,
    pub sort: Sort,
    /// The item whose details are open.
    pub open: Option<String>,
}

/// The catalog's categories in the order they first appear.
pub(super) fn categories(items: &[CatalogItem]) -> Vec<&str> {
    let mut cats: Vec<&str> = Vec::new();
    for item in items {
        if !cats.contains(&item.category.as_str()) {
            cats.push(&item.category);
        }
    }
    cats
}

/// Indices of the items the filters let through, in the sorted order. Names compare
/// case-insensitively, as `localeCompare` does for these names.
pub(super) fn visible(items: &[CatalogItem], view: &ItemsView) -> Vec<usize> {
    let cats = categories(items);
    let category = view
        .category
        .checked_sub(1)
        .and_then(|i| cats.get(i).copied());
    let support = match view.support {
        1 => Some(Support::Full),
        2 => Some(Support::Partial),
        3 => Some(Support::None),
        _ => None,
    };
    let query = view.query.trim().to_lowercase();
    let mut rows: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| category.is_none_or(|c| i.category == c))
        .filter(|(_, i)| support.is_none_or(|s| i.support == s))
        .filter(|(_, i)| {
            query.is_empty()
                || format!("{} {}", i.name, i.publisher)
                    .to_lowercase()
                    .contains(&query)
        })
        .map(|(n, _)| n)
        .collect();
    rows.sort_by(|&a, &b| {
        let (a, b) = (&items[a], &items[b]);
        let order = match view.sort.key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size_mb.cmp(&b.size_mb),
        };
        if view.sort.descending {
            order.reverse()
        } else {
            order
        }
    });
    rows
}

/// `supMap`: the badge's tone, icon, and label.
fn support_badge(support: Support) -> (Tone, Icon, &'static str) {
    match support {
        Support::Full => (Tone::Ok, Icon::Checkc, "Supported"),
        Support::Partial => (Tone::Warn, Icon::Alert, "Partial"),
        Support::None => (Tone::Err, Icon::Ban, "Unsupported"),
    }
}

pub(super) fn show(ui: &mut Ui, page: &mut MigrationPage, ws: &WorkspaceState) -> Option<Intent> {
    let items = &ws.items;
    let name = page
        .choice
        .source
        .as_deref()
        .and_then(|id| ws.devices.iter().find(|d| d.id == id))
        .map_or("—", |d| d.name.as_str());
    let count = items.iter().filter(|i| i.selected).count();
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let subtitle = [
        Run::plain("Choose what to migrate from "),
        Run::bold(name),
        Run::plain(SUBTITLE_AFTER),
    ];
    page_header(ui, TITLE, &subtitle, |ui| {
        let recommended = Button::new(RECOMMENDED).icon(Icon::Checkc, BUTTON_ICON);
        if recommended.show(ui).clicked() {
            intent = Some(Intent::SelectRecommended);
        }
        let clear = Button::new(CLEAR).kind(Kind::Ghost).enabled(count > 0);
        if clear.show(ui).clicked() {
            intent = Some(Intent::ClearSelection);
        }
    });
    let view = &mut page.items;
    toolbar(ui, view, items);
    let rows = visible(items, view);
    if let Some(asked) = table_card(ui, view, items, &rows, count, ws.simulated) {
        intent = Some(asked);
    }
    if let Some(asked) = drawer(ui, view, items) {
        intent = Some(asked);
    }
    intent
}

/// The search, the category chips with their counts, and the Support filter.
fn toolbar(ui: &mut Ui, view: &mut ItemsView, items: &[CatalogItem]) {
    let p = theme::palette(ui);
    let cats = categories(items);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, TOOLBAR_GAP);
        Input::new(&mut view.query, "Filter items")
            .placeholder("Filter by name or publisher")
            .width(SEARCH_WIDTH)
            .search()
            .show(ui);
        let chip = |i: usize| match i {
            0 => ("All", items.len()),
            _ => {
                let cat = cats[i - 1];
                (cat, items.iter().filter(|it| it.category == cat).count())
            }
        };
        let chips = cats.len() + 1;
        // The chips' one-line width (`.chips` max-content).
        let chips_width = measure_width(ui, "item-chips", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = CHIP_GAP;
                for i in 0..chips {
                    let (label, n) = chip(i);
                    badge::chip_count(ui, label, &n.to_string(), false);
                }
            });
        });
        surface::wrap_row(ui, CHIP_GAP, chips, |i, ui| {
            let (label, n) = chip(i);
            if badge::chip_count(ui, label, &n.to_string(), view.category == i).clicked() {
                view.category = i;
            }
        });
        // `label.row`, the text centered on the 32px select, after `.sp`. While the chips
        // fit on one line, `.sp` stays on it and the filter starts the next line on its
        // own; once they wrap, `.sp` wraps with the filter and pushes it to the end.
        let pushed = chips_width + TOOLBAR_GAP > ui.available_width();
        let layout = if pushed {
            Layout::right_to_left(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), form::CONTROL_HEIGHT),
            layout,
            |ui| {
                ui.spacing_mut().item_spacing.x = LABEL_GAP;
                ui.set_min_height(form::CONTROL_HEIGHT);
                let label = |ui: &mut Ui| {
                    text::text(ui, LABEL_TEXT, p.text, "Support");
                };
                let mut select = |ui: &mut Ui| {
                    form::select(
                        ui,
                        "item-support",
                        "Support",
                        &mut view.support,
                        &SUPPORT_OPTIONS,
                        Some(SUPPORT_WIDTH),
                        true,
                    );
                };
                if pushed {
                    select(ui);
                    label(ui);
                } else {
                    label(ui);
                    select(ui);
                }
            },
        );
    });
}

/// `.rowbtn`: the item's name as a borderless button.
fn row_button(ui: &mut Ui, label: &str) -> Response {
    let p = theme::palette(ui);
    // An inline button: its text wraps in the cell like the text around it.
    let g = NAME_TEXT.galley(ui, label, p.text, Some(ui.available_width()));
    let (rect, response) = ui.allocate_exact_size(g.size(), Sense::click());
    button_name(&response, label);
    ui.painter().galley(rect.min, g, p.text);
    if response.has_focus() {
        crate::ui::components::focus_ring(ui.painter(), rect, 0);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The table, its empty state when the filters match nothing, and the selection footer.
fn table_card(
    ui: &mut Ui,
    view: &mut ItemsView,
    items: &[CatalogItem],
    rows: &[usize],
    count: usize,
    simulated: bool,
) -> Option<Intent> {
    let p = theme::palette(ui);
    let selectable: Vec<&CatalogItem> = rows
        .iter()
        .map(|&r| &items[r])
        .filter(|i| !i.locked())
        .collect();
    let all_on = !selectable.is_empty() && selectable.iter().all(|i| i.selected);
    let mut head_intent = None;
    let mut cell_intent = None;
    let mut sort = None;
    let mut open = None;
    surface::card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let selected = |r: usize| items[rows[r]].selected;
        Table::new(&COLUMNS, rows.len()).selected(&selected).show(
            ui,
            |ui, c| match c {
                0 => {
                    let mut on = all_on;
                    if table::th_check(ui, &mut on, "Select all visible supported items").changed()
                    {
                        let ids = selectable.iter().map(|i| i.id.clone()).collect();
                        head_intent = Some(Intent::SetSelected(ids, !all_on));
                    }
                }
                1 => {
                    let icon = view.sort.icon(SortKey::Name);
                    if table::th_sort(ui, "Name", Some(icon)).clicked() {
                        sort = Some(view.sort.by_name());
                    }
                }
                2 => {
                    table::th(ui, "Category");
                }
                3 => {
                    table::th(ui, "Version");
                }
                4 => {
                    let icon = view.sort.icon(SortKey::Size);
                    if table::th_sort(ui, "Size", Some(icon)).clicked() {
                        sort = Some(view.sort.by_size());
                    }
                }
                5 => {
                    table::th(ui, "Support");
                }
                _ => {}
            },
            |ui, r, c| {
                let item = &items[rows[r]];
                match c {
                    0 => {
                        let mut on = item.selected;
                        let name = format!("Select {}", item.name);
                        if table::td_check(ui, &mut on, !item.locked(), &name).changed() {
                            cell_intent = Some(Intent::ToggleItem(item.id.clone()));
                        }
                    }
                    1 => {
                        ui.vertical(|ui| {
                            if row_button(ui, &item.name).clicked() {
                                open = Some(item.id.clone());
                            }
                            text::text(ui, typography::T_CAP, p.text3, &item.publisher);
                        });
                    }
                    2 => {
                        table::td(ui, p.text2, &item.category);
                    }
                    3 => {
                        table::td(ui, p.text2, &item.version);
                    }
                    4 => {
                        table::td_num(ui, &item_size(item.size_mb));
                    }
                    5 => {
                        let (tone, icon, label) = support_badge(item.support);
                        table::td_badge(ui, tone, Some(icon), label);
                    }
                    _ => {
                        let details = button::icon_button(ui, Icon::ChevR, CHEVRON);
                        button_name(&details, &format!("Details for {}", item.name));
                        if details.clicked() {
                            open = Some(item.id.clone());
                        }
                    }
                }
            },
        );
        if rows.is_empty() {
            surface::empty(
                ui,
                Icon::Search,
                Tone::Neutral,
                NO_MATCH,
                NO_MATCH_TEXT,
                |ui| {
                    if Button::new("Clear filters").small().show(ui).clicked() {
                        view.query.clear();
                        view.category = 0;
                        view.support = 0;
                    }
                },
            );
        }
        surface::card_footer(ui, FOOTER_LINE, |ui| {
            let size = total_size(items.iter().filter(|i| i.selected));
            let n = count.to_string();
            text::rich(
                ui,
                typography::T_SUB,
                p.text2,
                &[
                    Run::bold(&n),
                    Run::plain(" selected · "),
                    Run::bold(&size),
                    Run::plain(if simulated {
                        " to transfer (before compression)"
                    } else {
                        " to transfer"
                    }),
                ],
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = if count > 0 { HINT_SOME } else { HINT_NONE };
                text::text(ui, typography::T_CAP, p.text3, hint);
            });
        });
    });
    if let Some(sort) = sort {
        view.sort = sort;
    }
    if open.is_some() {
        view.open = open;
    }
    cell_intent.or(head_intent)
}

/// The details drawer of `view.open`, over a scrim that closes it.
fn drawer(ui: &mut Ui, view: &mut ItemsView, items: &[CatalogItem]) -> Option<Intent> {
    let item = view
        .open
        .as_deref()
        .and_then(|id| items.iter().find(|i| i.id == id))?;
    let mut close = false;
    let mut toggle = false;
    let response = overlay::drawer(ui.ctx(), Id::unique("item-details"), |ui| {
        let p = theme::palette(ui);
        let (tone, _, label) = support_badge(item.support);
        overlay::drawer_header(ui, DRAWER_HEAD, |ui| {
            surface::ico(ui, Tone::Neutral, Icon::Package, DRAWER_ICO, DRAWER_ICON);
            let width = ui.available_width() - SPACE_2 - DRAWER_ICO;
            ui.allocate_ui_with_layout(
                vec2(width, DRAWER_HEAD),
                Layout::top_down(Align::Min),
                |ui| {
                    // `.col.grow`: the rest of the row, so the close button ends it.
                    ui.set_min_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::rich(ui, typography::T_BODY, p.text, &[Run::bold(&item.name)]);
                    let caption = format!("{} · {}", item.publisher, item.version);
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                },
            );
            let x = button::icon_button(ui, Icon::X, DRAWER_ICON);
            button_name(&x, "Close");
            if x.clicked() {
                close = true;
            }
        });
        overlay::drawer_body(ui, |ui| {
            badge::badge(ui, tone, None, label);
            let (callout, icon) = match item.support {
                Support::Full => (Tone::Info, Icon::Info),
                Support::Partial => (Tone::Warn, Icon::Alert),
                Support::None => (Tone::Err, Icon::Alert),
            };
            surface::callout(ui, callout, icon, |ui| {
                surface::callout_text(ui, &[Run::plain(&item.note)]);
            });
            let methods = methods_label(&item.methods);
            let recommended = item.recommended.map_or("Not available", Method::label);
            surface::kv(ui, KV_LABEL, |kv| {
                kv.text("Category", &item.category);
                kv.text("Size", &item_size(item.size_mb));
                kv.text("Available methods", &methods);
                kv.text("Recommended", recommended);
            });
            let g = typography::T_CAP.galley(ui, DRAWER_NOTE, p.text3, Some(ui.available_width()));
            let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(rect.min, g, p.text3);
        });
        overlay::drawer_footer(ui, |ui| {
            if Button::new("Close").show(ui).clicked() {
                close = true;
            }
            let action = if item.locked() {
                "Cannot be migrated"
            } else if item.selected {
                "Remove from selection"
            } else {
                "Add to selection"
            };
            let b = Button::new(action).primary().enabled(!item.locked());
            if b.show(ui).clicked() {
                toggle = true;
            }
        });
    });
    if close || response.should_close() {
        view.open = None;
    }
    toggle.then(|| Intent::ToggleItem(item.id.clone()))
}

/// `methods`: every way but skipping, or "None".
pub(super) fn methods_label(methods: &[Method]) -> String {
    let labels: Vec<&str> = methods
        .iter()
        .filter(|&&m| m != Method::Skip)
        .map(|m| m.label())
        .collect();
    if labels.is_empty() {
        "None".to_owned()
    } else {
        labels.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sortName` toggles, starting ascending from Size; `sortSize` toggles, starting
    /// descending from Name. The sorted column shows its direction, the other a dash.
    #[test]
    fn sorting_follows_the_mockup() {
        let asc = |key| Sort {
            key,
            descending: false,
        };
        let desc = |key| Sort {
            key,
            descending: true,
        };
        assert_eq!(asc(SortKey::Name).by_name(), desc(SortKey::Name));
        assert_eq!(desc(SortKey::Name).by_name(), asc(SortKey::Name));
        assert_eq!(desc(SortKey::Size).by_name(), asc(SortKey::Name));
        assert_eq!(asc(SortKey::Size).by_name(), asc(SortKey::Name));
        assert_eq!(asc(SortKey::Name).by_size(), desc(SortKey::Size));
        assert_eq!(desc(SortKey::Name).by_size(), desc(SortKey::Size));
        assert_eq!(desc(SortKey::Size).by_size(), asc(SortKey::Size));
        assert_eq!(asc(SortKey::Size).by_size(), desc(SortKey::Size));
        assert_eq!(asc(SortKey::Name).icon(SortKey::Name), Icon::ArrowU);
        assert_eq!(desc(SortKey::Name).icon(SortKey::Name), Icon::ArrowD);
        assert_eq!(asc(SortKey::Name).icon(SortKey::Size), Icon::Minus);
    }

    /// `supMap`: ok, warn, and err badges.
    #[test]
    fn support_badges_follow_the_mockup() {
        assert_eq!(
            support_badge(Support::Full),
            (Tone::Ok, Icon::Checkc, "Supported")
        );
        assert_eq!(
            support_badge(Support::Partial),
            (Tone::Warn, Icon::Alert, "Partial")
        );
        assert_eq!(
            support_badge(Support::None),
            (Tone::Err, Icon::Ban, "Unsupported")
        );
    }
}
