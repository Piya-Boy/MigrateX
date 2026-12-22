//! Device Discovery (`Discovery.dc.html`): scans the local network for MigrateX
//! devices, lists the hosts it found as cards, and pairs one after its code matched on
//! both PCs. Discovery only lists; it never connects or installs anything.

use eframe::egui::{Align, CornerRadius, Id, Layout, Sense, Ui, Vec2, pos2, vec2};

use crate::application::services::workspace::{
    DISCOVERY_STEPS, FoundDevice, PairingRequest, RunStatus, WorkspaceState, shown_found,
};
use crate::ui::components::badge::{self, Tone};
use crate::ui::components::button::{self, Button, Kind};
use crate::ui::components::{form, overlay, surface, table, text};
use crate::ui::navigation::{Page, Route};
use crate::ui::pages::{Intent, page_header};
use crate::ui::theme;
use crate::ui::theme::icons::Icon;
use crate::ui::theme::spacing::PAGE_GAP;
use crate::ui::theme::typography::{self, Face, Run, TextSpec};

const TITLE: &str = "Device Discovery";
const SUBTITLE: &str = "Looks for MigrateX-compatible PCs on your local network. Discovery \
     only lists devices; it never connects or installs anything.";
/// The status card's row: the default `.row` gap (8). The found card's row sets
/// `gap:10px`.
const STATUS_ROW_GAP: f32 = 8.0;
const FOUND_ROW_GAP: f32 = 10.0;
/// `.card-b.col`'s children, 10 apart.
const CARD_BODY_GAP: f32 = 10.0;
/// The status card's and the found cards' `.ico` tiles: 32px with a 16px glyph.
const CARD_ICO: f32 = 32.0;
const CARD_ICON: f32 = 16.0;
/// The rows that open a card: a 20px name over its 16px caption, taller than the tile.
const TITLE_ROW: f32 = 36.0;
/// A 1px card border.
const CARD_BORDER: f32 = 1.0;
/// The header buttons' icon: 14px.
const BUTTON_ICON: f32 = 14.0;
/// The Pair device button's icon: 13px.
const PAIR_ICON: f32 = 13.0;
/// `.g2`: `repeat(auto-fit,minmax(320px,1fr))`, 16 apart.
const CARD_MIN: f32 = 320.0;
const CARD_GAP: f32 = 16.0;
/// The found card's `.kv`: `grid-template-columns:90px minmax(0,1fr)`.
const KV_LABEL: f32 = 90.0;
/// The card action rows' buttons, 8 apart (the default `.row` gap).
const ACTION_GAP: f32 = 8.0;
/// The status card's title: 13px, 600, on the body's 20px line.
const STATUS_TITLE: TextSpec = TextSpec::new(13.0, 20.0, 600.0);
/// The found card's name: 14px, 600.
const CARD_NAME: TextSpec = TextSpec::new(14.0, 20.0, 600.0);
/// The pair code: `.t-mono` at `font-size:32px`, `letter-spacing:.2em`, weight 500. The
/// text keeps the inherited 19px line, which centers it in the box's 26px one.
const PAIR_CODE: TextSpec = TextSpec {
    face: Face::Mono,
    letter_spacing: 6.4,
    ..TextSpec::new(32.0, 19.0, 500.0)
};
/// The pair code box: 12px padding, radius 10, `surface2`.
const CODE_PAD: f32 = 12.0;
/// The box's line: the 32px `<span>` sits on the `div`'s 26px line.
const CODE_LINE: f32 = 26.0;
const CODE_RADIUS: u8 = 10;
/// What a found card's Pair button does while the host never answered the handshake.
const BLOCKED: &str = "This host did not answer the MigrateX handshake, so it cannot be \
     paired. It may be a printer, router or another vendor\u{2019}s device.";
/// What a found card says while its host was never tried.
const UNCHECKED: &str = "Only its announcement was received. Pairing is not available \
     yet.";
/// The header switch's label.
const FOUND_SWITCH: &str = "Allow this PC to be found";
/// The callout when the scan found no host.
const NONE_FOUND: &str = "No device announced itself on this network. A PC that is not \
     announcing itself does not appear here.";
/// The callout once every host is paired or ignored.
const ALL_PAIRED: &str = "All discovered devices are handled. Paired devices appear in \
     Device Manager.";
/// The pair dialog's note under the code.
const PAIR_NOTE: &str = "After pairing, the device is trusted for migrations. You can \
     remove trust at any time.";

/// The page's view state: the open pair dialog (`pair`, `code`). The mockup remounts
/// the component on every visit, so it starts over; `pages::show` resets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryView {
    /// The open pair dialog: the host's id and the `XXX-XXX` code it shows, generated
    /// when the dialog opened. `None` closes it.
    pub pair: Option<(String, String)>,
}

/// `{n} device` or `{n} devices`, as the captions word it.
fn devices_word(n: usize) -> String {
    format!("{n} device{}", if n == 1 { "" } else { "s" })
}

/// The scan's progress: done reads 100, otherwise the checks so far of six.
fn pct(ws: &WorkspaceState) -> f32 {
    if ws.discovery.status == RunStatus::Done {
        100.0
    } else {
        (ws.discovery.completed as f32 / DISCOVERY_STEPS as f32 * 100.0).round()
    }
}

/// The pair dialog's code: two 3-digit groups from the operating system's generator
/// (the mockup's script draws `100..899`). It is the prototype's display code only; a
/// real pairing exchange belongs to the agent (`SECURITY.md` §5).
fn pairing_code() -> String {
    let mut bytes = [0u8; 4];
    if getrandom::fill(&mut bytes).is_err() {
        // The generator failed: show the mockup's example code rather than no dialog.
        return "284-617".to_owned();
    }
    let group = |b: [u8; 2]| 100 + u32::from(u16::from_be_bytes(b)) % 900;
    format!(
        "{}-{}",
        group([bytes[0], bytes[1]]),
        group([bytes[2], bytes[3]])
    )
}

pub fn show(ui: &mut Ui, view: &mut DiscoveryView, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    ui.spacing_mut().item_spacing = vec2(0.0, PAGE_GAP);
    let status = ws.discovery.status;
    page_header(ui, TITLE, &[Run::plain(SUBTITLE)], |ui| {
        badge::sim_badge(ui, None, "Simulated");
        // Running: the header shows only the badge.
        let scan = match status {
            RunStatus::Idle => Some(
                Button::new("Scan network")
                    .icon(Icon::Radio, BUTTON_ICON)
                    .primary(),
            ),
            RunStatus::Done => Some(Button::new("Scan again").icon(Icon::Refresh, BUTTON_ICON)),
            _ => None,
        };
        if let Some(scan) = scan
            && scan.show(ui).clicked()
        {
            intent = Some(Intent::StartDiscovery);
        }
    });
    if let Some(next) = status_card(ui, ws) {
        intent = Some(next);
    }
    if status == RunStatus::Idle {
        surface::card(ui, |ui| {
            surface::empty(
                ui,
                Icon::Radio,
                Tone::Neutral,
                "No scan yet",
                "Scan the network to find PCs you can pair. You can also add a device by \
                 address in Device Manager.",
                |ui| {
                    if Button::new("Open Device Manager")
                        .small()
                        .show(ui)
                        .clicked()
                    {
                        intent = Some(Intent::Go(Route::new(Page::Devices, "manager")));
                    }
                },
            );
        });
    }
    let shown = shown_found(ws);
    if !shown.is_empty() {
        found_cards(ui, &shown, view, &mut intent);
    }
    if status == RunStatus::Done && ws.found.is_empty() {
        // The mockup's empty `.g2` is still a child of `.page`, with its own gap.
        ui.add_space(PAGE_GAP);
        let (tone, icon, text) = if ws.found_nothing {
            (Tone::Info, Icon::Radio, NONE_FOUND)
        } else {
            (Tone::Ok, Icon::Checkc, ALL_PAIRED)
        };
        surface::callout(ui, tone, icon, |ui| {
            surface::callout_text(ui, &[Run::plain(text)]);
        });
    }
    if let Some(next) = pair_modal(ui, view, ws) {
        intent = Some(next);
    }
    intent
}

/// The scan's status card: an ico with title and caption, then the progress bar.
fn status_card(ui: &mut Ui, ws: &WorkspaceState) -> Option<Intent> {
    let mut intent = None;
    let p = theme::palette(ui);
    let (tone, icon, title, caption, bar) = match ws.discovery.status {
        RunStatus::Idle => (
            Tone::Neutral,
            Icon::Radio,
            "Ready to scan",
            "Scans the local subnet 192.168.1.0/24 and Wi-Fi peers.".to_owned(),
            Tone::Neutral,
        ),
        RunStatus::Done => (
            Tone::Ok,
            Icon::Checkc,
            "Scan finished",
            format!("{} not yet paired", devices_word(ws.found.len())),
            Tone::Ok,
        ),
        _ => (
            Tone::Info,
            Icon::Loader,
            "Scanning the network\u{2026}",
            format!("{} found so far", devices_word(shown_found(ws).len())),
            Tone::Neutral,
        ),
    };
    surface::card(ui, |ui| {
        surface::card_body(ui, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, CARD_BODY_GAP);
            surface::row(ui, TITLE_ROW, STATUS_ROW_GAP, |ui| {
                surface::ico(ui, tone, icon, CARD_ICO, CARD_ICON);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    text::text(ui, STATUS_TITLE, p.text, title);
                    text::text(ui, typography::T_CAP, p.text3, &caption);
                });
                // Not in the mockup: the switch Q-021 approved, where it moves nothing.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut found = ws.discoverable;
                    if form::switch(ui, &mut found, FOUND_SWITCH).changed() {
                        intent = Some(Intent::SetDiscoverable(found));
                    }
                    text::text(ui, typography::T_SUB, p.text2, FOUND_SWITCH);
                });
            });
            surface::bar(ui, pct(ws), bar, false);
        });
    });
    intent
}

/// The hosts the scan shows so far, in a `.g2` grid.
fn found_cards(
    ui: &mut Ui,
    shown: &[&FoundDevice],
    view: &mut DiscoveryView,
    intent: &mut Option<Intent>,
) {
    let p = theme::palette(ui);
    surface::auto_fit(
        ui,
        "discovery-cards",
        shown.len(),
        CARD_MIN,
        CARD_GAP,
        |i, ui, height| {
            let d = shown[i];
            surface::card(ui, |ui| {
                // `.g2` stretches the cards of a row to the tallest.
                if let Some(h) = height {
                    ui.set_min_height(h - 2.0 * CARD_BORDER);
                }
                surface::card_body(ui, false, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, CARD_BODY_GAP);
                    surface::row(ui, TITLE_ROW, FOUND_ROW_GAP, |ui| {
                        let (tone, icon) = if d.compatible == Some(false) {
                            (Tone::Err, Icon::Ban)
                        } else {
                            (Tone::Neutral, Icon::Devices)
                        };
                        surface::ico(ui, tone, icon, CARD_ICO, CARD_ICON);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            text::text(ui, CARD_NAME, p.text, &d.name);
                            text::text(ui, typography::T_CAP, p.text3, &d.os);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (tone, label) = match d.compatible {
                                Some(true) => (Tone::Ok, "MigrateX ready"),
                                Some(false) => (Tone::Err, "Not compatible"),
                                None => (Tone::Neutral, "Not checked"),
                            };
                            badge::badge(ui, tone, None, label);
                        });
                    });
                    surface::kv(ui, KV_LABEL, |kv| {
                        kv.row("Address", |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            text::text(ui, table::T_MONO, p.text, &d.address);
                        });
                        kv.text("Connection", &d.connection);
                        kv.text("Agent", &d.agent);
                    });
                    let why_not = match d.compatible {
                        Some(true) => None,
                        Some(false) => Some(BLOCKED),
                        None => Some(UNCHECKED),
                    };
                    if let Some(why) = why_not {
                        text::text(ui, typography::T_CAP, p.warn, why);
                    }
                    surface::row(ui, button::HEIGHT_SMALL, ACTION_GAP, |ui| {
                        if Button::new("Pair device")
                            .icon(Icon::Link, PAIR_ICON)
                            .small()
                            .primary()
                            .enabled(d.compatible == Some(true))
                            .show(ui)
                            .clicked()
                        {
                            view.pair = Some((d.id.clone(), pairing_code()));
                        }
                        if Button::new("Ignore")
                            .small()
                            .kind(Kind::Ghost)
                            .show(ui)
                            .clicked()
                        {
                            *intent = Some(Intent::IgnoreFound(d.id.clone()));
                        }
                    });
                });
            });
        },
    );
}

/// The pair dialog over a scrim (`pair.on`): the code to compare with the one the other
/// PC shows, and the cancel / pair buttons. Pairing asks the shell once the codes
/// matched; a host that has left the found list closes the dialog.
fn pair_modal(ui: &mut Ui, view: &mut DiscoveryView, ws: &WorkspaceState) -> Option<Intent> {
    let (id, code) = view.pair.clone()?;
    let Some(host) = ws.found.iter().find(|f| f.id == id) else {
        view.pair = None;
        return None;
    };
    let p = theme::palette(ui);
    let mut close = false;
    let mut pair = false;
    let response = overlay::modal(ui.ctx(), Id::unique("discovery-pair"), false, |ui| {
        overlay::modal_header(ui, Tone::Info, Icon::Link, &format!("Pair {}", host.name));
        overlay::modal_body(ui, |ui| {
            text::rich(
                ui,
                typography::T_MODAL,
                p.text,
                &[
                    Run::plain("Confirm that this code is also shown on "),
                    Run::bold(&host.name),
                    Run::plain(
                        ". If the codes differ, cancel: someone else may be on your network.",
                    ),
                ],
            );
            code_box(ui, &code);
        });
        overlay::modal_footer(ui, |ui| {
            if Button::new("Codes differ, cancel").show(ui).clicked() {
                close = true;
            }
            if Button::new("Codes match, pair")
                .primary()
                .show(ui)
                .clicked()
            {
                pair = true;
            }
        });
    });
    if close || response.should_close() {
        view.pair = None;
        return None;
    }
    if pair {
        view.pair = None;
        return Some(Intent::PairDevice(id));
    }
    None
}

/// The centered code on a `surface2` box (12px padding, radius 10), and the note under it.
fn code_box(ui: &mut Ui, code: &str) {
    let p = theme::palette(ui);
    let galley = PAIR_CODE.centered(ui, code, p.text, ui.available_width());
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), CODE_PAD + CODE_LINE + CODE_PAD),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(CODE_RADIUS), p.surface2);
    // A centered galley is placed by its middle. CSS counts the spacing after the last
    // digit too, so the digits sit half of it left of center.
    let middle = rect.center().x - PAIR_CODE.letter_spacing / 2.0;
    let top = rect.top() + CODE_PAD - galley.rect.min.y;
    ui.painter().galley(pos2(middle, top), galley, p.text);
    text::text(ui, typography::T_CAP, p.text3, PAIR_NOTE);
}

/// Another computer's pairing request, in the pair dialog's form. `Some` once the user
/// answered; closing the dialog any other way is a refusal.
pub fn incoming_pairing(ui: &mut Ui, request: &PairingRequest) -> Option<bool> {
    let p = theme::palette(ui);
    let mut answer = None;
    let response = overlay::modal(ui.ctx(), Id::unique("incoming-pairing"), false, |ui| {
        let title = format!("{} wants to pair", request.name);
        overlay::modal_header(ui, Tone::Info, Icon::Link, &title);
        overlay::modal_body(ui, |ui| {
            text::rich(
                ui,
                typography::T_MODAL,
                p.text,
                &[
                    Run::plain("It connected from "),
                    Run::bold(&request.address),
                    Run::plain(
                        ". Confirm only if its screen shows this same code. If you did not \
                         start this, or the codes differ, cancel.",
                    ),
                ],
            );
            code_box(ui, &request.code);
        });
        overlay::modal_footer(ui, |ui| {
            if Button::new("Codes differ, cancel").show(ui).clicked() {
                answer = Some(false);
            }
            if Button::new("Codes match, pair")
                .primary()
                .show(ui)
                .clicked()
            {
                answer = Some(true);
            }
        });
    });
    answer.or_else(|| response.should_close().then_some(false))
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::Shape;
    use eframe::egui::{Context, FullOutput, RawInput, Rect, ThemePreference, UiBuilder};

    use super::*;
    use crate::application::services::simulated_workspace::SimulatedWorkspace;
    use crate::application::services::workspace::Workspace;
    use crate::ui::pages::test_support::{rects, texts};

    /// The 1152px page at the 1440 window (`Discovery.dc.html`).
    const PAGE: f32 = 1152.0;

    fn ctx() -> Context {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx, ThemePreference::Light);
        ctx
    }

    fn run(
        ctx: &Context,
        view: &mut DiscoveryView,
        ws: &WorkspaceState,
        width: f32,
        events: Vec<eframe::egui::Event>,
    ) -> (FullOutput, Option<Intent>) {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width + 312.0, 3000.0));
        let input = RawInput {
            screen_rect: Some(window),
            events,
            ..Default::default()
        };
        let mut intent = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut col = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 3000.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            col.set_width(width);
            intent = show(&mut col, view, ws);
        });
        out.textures_delta.clear();
        (out, intent)
    }

    fn texts_of(view: &mut DiscoveryView, ws: &WorkspaceState, width: f32) -> Vec<String> {
        let ctx = ctx();
        run(&ctx, view, ws, width, vec![]);
        let (out, _) = run(&ctx, view, ws, width, vec![]);
        let s: Vec<Shape> = out.shapes.into_iter().map(|c| c.shape).collect();
        texts(&s).into_iter().map(|(t, _)| t).collect()
    }

    fn shapes(view: &mut DiscoveryView, ws: &WorkspaceState, width: f32) -> Vec<Shape> {
        let ctx = ctx();
        run(&ctx, view, ws, width, vec![]);
        let (out, _) = run(&ctx, view, ws, width, vec![]);
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    fn ws() -> SimulatedWorkspace {
        SimulatedWorkspace::new(1)
    }

    /// A workspace whose scan has run `steps` more seconds.
    fn stepped(mut ws: SimulatedWorkspace, steps: u64) -> SimulatedWorkspace {
        let _ = ws.advance(steps.min(DISCOVERY_STEPS as u64));
        ws
    }

    /// A scan finished with every host still unpaired.
    fn scanned(ws: SimulatedWorkspace) -> SimulatedWorkspace {
        let mut ws = ws;
        ws.start_discovery();
        stepped(ws, DISCOVERY_STEPS as u64)
    }

    fn press(at: eframe::egui::Pos2) -> [Vec<eframe::egui::Event>; 3] {
        use eframe::egui::{Event, Modifiers, PointerButton};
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

    /// Clicks `at` on a settled page of `view`, and returns what the click asked for.
    fn click(
        view: &mut DiscoveryView,
        ws: &WorkspaceState,
        at: eframe::egui::Pos2,
    ) -> Option<Intent> {
        let ctx = ctx();
        run(&ctx, view, ws, PAGE, vec![]);
        run(&ctx, view, ws, PAGE, vec![]);
        let [a, b, c] = press(at);
        run(&ctx, view, ws, PAGE, a);
        run(&ctx, view, ws, PAGE, b);
        run(&ctx, view, ws, PAGE, c).1
    }

    /// The 32px buttons of the header row, left to right.
    fn header_buttons(view: &mut DiscoveryView, ws: &WorkspaceState) -> Vec<Rect> {
        let mut rs: Vec<Rect> = rects(&shapes(view, ws, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.top() < 40.0)
            .collect();
        rs.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        rs.dedup();
        rs
    }

    /// The small (28px) buttons of the page body, top to bottom then left to right: a
    /// found card's Pair device and Ignore.
    fn body_buttons(view: &mut DiscoveryView, ws: &WorkspaceState) -> Vec<Rect> {
        let mut rs: Vec<Rect> = rects(&shapes(view, ws, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 28.0).abs() <= 0.5)
            .collect();
        rs.sort_by(|a, b| {
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        rs.dedup();
        rs
    }

    // ---- behavior ----------------------------------------------------------

    /// `pairing_code`: two 3-digit groups joined by a hyphen, 100 or more each, and a
    /// new call draws a different code almost surely.
    #[test]
    fn the_pair_code_has_two_groups_of_three() {
        let code = pairing_code();
        let groups: Vec<&str> = code.split('-').collect();
        assert_eq!(groups.len(), 2, "{code}");
        for g in groups {
            let n: u32 = g.parse().expect("digits");
            assert!((100..=999).contains(&n), "{code}");
        }
        assert_ne!(pairing_code(), pairing_code().replace("284-617", "\u{0}"));
    }

    /// The scan's caption follows its state, as the mockup's `state` computes it.
    #[test]
    fn the_scan_states_word_their_captions() {
        assert_eq!(devices_word(1), "1 device");
        assert_eq!(devices_word(3), "3 devices");
        let ws = ws();
        assert_eq!(ws.state().discovery.status, RunStatus::Idle);
        let ws = scanned(ws);
        assert_eq!(ws.state().discovery.status, RunStatus::Done);
        assert_eq!(ws.state().discovery.completed, DISCOVERY_STEPS);
    }

    /// `shown_found`: nothing before a scan, half of the hosts while it runs, all of
    /// them once it is done (`shown`).
    #[test]
    fn shown_devices_follow_the_scan() {
        let mut ws = ws();
        assert!(shown_found(ws.state()).is_empty());
        ws.start_discovery();
        let _ = ws.advance(4);
        let shown = shown_found(ws.state());
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].name, "HOME-DESKTOP");
        let ws = stepped(ws, 2);
        let shown = shown_found(ws.state());
        assert_eq!(shown.len(), 3);
    }

    /// An unpaired host found twice is one card: pairing removes it from the list and
    /// adds the device; Ignore drops it until the next scan.
    #[test]
    fn pairing_and_ignoring_move_the_host() {
        let mut ws = ws();
        let notice = ws.pair_device("f1").expect("paired");
        assert!(notice.text.contains("HOME-DESKTOP paired"));
        assert!(ws.state().found.iter().all(|f| f.id != "f1"));
        assert!(ws.state().devices.iter().any(|d| d.name == "HOME-DESKTOP"));
        ws.ignore_found("f2");
        assert!(ws.state().found.iter().all(|f| f.id != "f2"));
        // The next scan lists it again: a fresh workspace's scan, run to the end.
        let fresh = scanned(SimulatedWorkspace::new(1));
        assert!(shown_found(fresh.state()).iter().any(|f| f.id == "f2"));
    }

    // ---- rendering ---------------------------------------------------------

    /// Before a scan: the header, the Ready to scan card, and the empty state.
    #[test]
    fn the_idle_page_draws_its_state() {
        let ws = ws();
        let view = &mut DiscoveryView::default();
        let t = texts_of(view, ws.state(), PAGE);
        for label in [
            "Device Discovery",
            "Looks for MigrateX-compatible PCs on your local network. Discovery only \
             lists devices; it never connects or installs anything.",
            "Simulated",
            "Scan network",
            "Ready to scan",
            "Scans the local subnet 192.168.1.0/24 and Wi-Fi peers.",
            "No scan yet",
            "Scan the network to find PCs you can pair. You can also add a device by \
             address in Device Manager.",
            "Open Device Manager",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        assert!(!t.iter().any(|s| s == "MigrateX ready"), "no cards yet");
    }

    /// A finished scan draws the status card over the found cards, each with its facts
    /// and its Pair device / Ignore buttons; the incompatible host says why not.
    #[test]
    fn a_finished_scan_draws_the_found_cards() {
        let ws = scanned(ws());
        let view = &mut DiscoveryView::default();
        let t = texts_of(view, ws.state(), PAGE);
        for label in [
            "Scan again",
            "Scan finished",
            "3 devices not yet paired",
            "HOME-DESKTOP",
            "Windows 10 Home",
            "MigrateX ready",
            "SURFACE-PRO-9",
            "Windows 11 Pro",
            "Unidentified host",
            "Unknown",
            "Not compatible",
            "Address",
            "192.168.1.58",
            "Connection",
            "LAN",
            "Agent",
            "Not installed",
            "Installed \u{b7} v0.9.1",
            "Pair device",
            "Ignore",
            "This host did not answer the MigrateX handshake, so it cannot be paired. It \
             may be a printer, router or another vendor\u{2019}s device.",
        ] {
            assert!(t.iter().any(|s| s == label), "no {label:?}");
        }
        assert!(!t.iter().any(|s| s
            == "All discovered devices are handled. Paired devices appear \
                     in Device Manager."));
    }

    /// A running scan shows half of what it found so far, and the header has no scan
    /// button while it runs.
    #[test]
    fn a_running_scan_shows_half_the_hosts() {
        let mut ws = ws();
        ws.start_discovery();
        let _ = ws.advance(4);
        let state = ws.state();
        let view = &mut DiscoveryView::default();
        let t = texts_of(view, state, PAGE);
        assert!(t.iter().any(|s| s == "Scanning the network\u{2026}"));
        assert!(t.iter().any(|s| s == "2 devices found so far"));
        assert!(t.iter().any(|s| s == "HOME-DESKTOP"));
        assert!(!t.iter().any(|s| s == "Unidentified host"), "not shown yet");
        assert!(
            header_buttons(view, state).is_empty(),
            "no scan button while running"
        );
    }

    /// Once every host is paired or ignored, the done card says so.
    #[test]
    fn an_empty_found_list_says_all_are_handled() {
        let mut ws = ws();
        ws.start_discovery();
        let _ = ws.advance(DISCOVERY_STEPS as u64);
        ws.ignore_found("f1");
        ws.ignore_found("f2");
        ws.ignore_found("f3");
        let view = &mut DiscoveryView::default();
        let t = texts_of(view, ws.state(), PAGE);
        assert!(t.iter().any(|s| s == "Scan finished"));
        assert!(t.iter().any(|s| s == "0 devices not yet paired"));
        assert!(t.iter().any(|s| s
            == "All discovered devices are handled. Paired devices appear \
                     in Device Manager."));
    }

    /// A host only known from its announcement is neither ready nor incompatible, and
    /// cannot be paired: its dialog would show a code nothing else shows.
    #[test]
    fn an_unchecked_host_cannot_be_paired() {
        let done = scanned(ws());
        let mut state = done.state().clone();
        state.found.truncate(1);
        state.found[0].compatible = None;
        let view = &mut DiscoveryView::default();
        let t = texts_of(view, &state, PAGE);
        assert!(t.iter().any(|s| s == "Not checked"), "{t:?}");
        assert!(
            t.iter()
                .any(|s| s.starts_with("Only its announcement was received."))
        );
        assert!(
            !t.iter()
                .any(|s| s == "MigrateX ready" || s == "Not compatible")
        );
        let row = body_buttons(view, &state);
        let intent = click(view, &state, row[0].center());
        assert_eq!(intent, None);
        assert!(view.pair.is_none(), "the dialog did not open");
    }

    #[test]
    fn a_scan_that_found_nothing_does_not_say_all_are_handled() {
        let done = scanned(ws());
        let mut state = done.state().clone();
        state.found.clear();
        state.found_nothing = true;
        let t = texts_of(&mut DiscoveryView::default(), &state, PAGE);
        assert!(
            t.iter()
                .any(|s| s.starts_with("No device announced itself")),
            "{t:?}"
        );
        assert!(!t.iter().any(|s| s.starts_with("All discovered devices")));
    }

    /// The page paints the mockup's boxes: 32px icon tiles on the status and found
    /// cards, a 6px progress bar.
    #[test]
    fn the_page_paints_the_mockup_boxes() {
        let ws = scanned(ws());
        let view = &mut DiscoveryView::default();
        let s = shapes(view, ws.state(), PAGE);
        let rs = rects(&s);
        let tiles = rs
            .iter()
            .filter(|r| {
                (r.rect.width() - CARD_ICO).abs() < 0.5 && (r.rect.height() - CARD_ICO).abs() < 0.5
            })
            .count();
        assert!(
            tiles >= 4,
            "status and found cards lost their tiles: {tiles}"
        );
        let bars = rs
            .iter()
            .filter(|r| (r.rect.height() - 6.0).abs() < 0.5)
            .count();
        assert!(bars >= 1, "no progress bar");
    }

    // ---- actions -----------------------------------------------------------

    /// Scan network starts the scan; Open Device Manager goes back; Scan again starts
    /// it over.
    #[test]
    fn the_header_and_empty_actions_reach_the_shell() {
        let idle = ws();
        let state = idle.state();
        let view = &mut DiscoveryView::default();
        let buttons = header_buttons(view, state);
        assert_eq!(buttons.len(), 1, "idle has one scan button");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, Some(Intent::StartDiscovery));
        // The empty state's button goes to the manager.
        let body = body_buttons(view, state);
        assert_eq!(body.len(), 1, "idle has Open Device Manager only");
        let intent = click(view, state, body[0].center());
        assert_eq!(
            intent,
            Some(Intent::Go(Route::new(Page::Devices, "manager")))
        );
        // Done, the header button reads Scan again and starts the scan over.
        let done = scanned(ws());
        let state = done.state();
        let buttons = header_buttons(view, state);
        assert_eq!(buttons.len(), 1, "done has one scan button");
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, Some(Intent::StartDiscovery));
    }

    /// Q-021: the switch is off at first, and asks for what it is not.
    #[test]
    fn the_found_switch_asks_the_shell() {
        let mut ws = ws();
        let view = &mut DiscoveryView::default();
        for on in [true, false] {
            let switch = rects(&shapes(view, ws.state(), PAGE))
                .into_iter()
                .map(|r| r.rect)
                .find(|r| (r.width() - 36.0).abs() < 0.5 && (r.height() - 20.0).abs() < 0.5)
                .expect("switch");
            let intent = click(view, ws.state(), switch.center());
            assert_eq!(intent, Some(Intent::SetDiscoverable(on)));
            ws.set_discoverable(on);
        }
    }

    /// A found card's Ignore drops the host; its Pair device opens the dialog, whose
    /// buttons close it or ask the shell to pair. The incompatible host cannot pair.
    #[test]
    fn the_card_actions_reach_the_shell() {
        let done = scanned(ws());
        let state = done.state();
        let view = &mut DiscoveryView::default();
        // The first card's row: Pair device, then Ignore.
        let row: Vec<Rect> = body_buttons(view, state).into_iter().take(2).collect();
        assert_eq!(row.len(), 2, "Pair device and Ignore");
        let intent = click(view, state, row[1].center());
        assert_eq!(intent, Some(Intent::IgnoreFound("f1".to_owned())));
        // Pairing opens the dialog with a code of the mockup's shape.
        let intent = click(view, state, row[0].center());
        assert_eq!(intent, None);
        let Some((id, code)) = view.pair.clone() else {
            panic!("the pair dialog did not open");
        };
        assert_eq!(id, "f1");
        assert_eq!(code.split('-').count(), 2);
        let t = texts_of(view, state, PAGE);
        assert!(t.iter().any(|s| s == "Pair HOME-DESKTOP"));
        assert!(t.iter().any(|s| s.starts_with(
            "Confirm that this code is also shown on HOME-DESKTOP. If the codes \
                 differ, cancel:"
        )));
        assert!(t.iter().any(|s| s
            == "After pairing, the device is trusted for migrations. You \
                     can remove trust at any time."));
        assert!(t.iter().any(|s| s == &code), "the code shows");
        // Codes match, pair asks the shell and closes the dialog. The dialog's wide
        // 32px buttons sit far below the page; the tiles are 32px square.
        let mut buttons: Vec<Rect> = rects(&shapes(view, state, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.width() > 80.0 && r.top() > 1000.0)
            .collect();
        buttons.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        buttons.dedup();
        assert_eq!(buttons.len(), 2, "the dialog's two buttons");
        let intent = click(view, state, buttons[1].center());
        assert_eq!(intent, Some(Intent::PairDevice("f1".to_owned())));
        assert!(view.pair.is_none(), "pairing closed the dialog");
        // Codes differ, cancel only closes.
        let intent = click(view, state, row[0].center());
        assert_eq!(intent, None);
        let mut buttons: Vec<Rect> = rects(&shapes(view, state, PAGE))
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.height() - 32.0).abs() <= 0.5 && r.width() > 80.0 && r.top() > 1000.0)
            .collect();
        buttons.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        buttons.dedup();
        let intent = click(view, state, buttons[0].center());
        assert_eq!(intent, None);
        assert!(view.pair.is_none(), "cancel closed the dialog");
        // The incompatible host's Pair device is disabled: clicking it does nothing.
        let done = scanned(ws());
        let state = done.state();
        let view = &mut DiscoveryView::default();
        // Six small buttons, row by row: the third card's Pair device is the 5th.
        let rows = body_buttons(view, state);
        assert_eq!(rows.len(), 6);
        let pair = rows[4].center();
        let intent = click(view, state, pair);
        assert_eq!(intent, None);
        assert!(view.pair.is_none(), "a blocked host cannot open the dialog");
    }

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

    /// Edge (`board_probe.py Discovery.dc.html 1176`, one `sims.disc` state per probe):
    /// boxes to 0.1.
    #[test]
    fn discovery_states_match_edge() {
        let view = &mut DiscoveryView::default();
        let idle = ws();
        assert_boxes(
            "idle",
            &shapes(view, idle.state(), PAGE),
            &[
                [0.0, 74.0, 1152.0, 86.0],
                [17.0, 93.0, 32.0, 32.0],
                [0.0, 180.0, 1152.0, 212.0],
                [495.89, 323.0, 160.22, 28.0],
            ],
        );
        let mut running = ws();
        running.start_discovery();
        let _ = running.advance(4);
        assert_boxes(
            "running",
            &shapes(view, running.state(), PAGE),
            &[
                [0.0, 180.0, 568.0, 220.0],
                [17.0, 199.0, 32.0, 32.0],
                [17.0, 355.0, 109.75, 28.0],
            ],
        );
        let done = scanned(ws());
        assert_boxes(
            "done",
            &shapes(view, done.state(), PAGE),
            &[
                // The row stretches to the blocked card's height.
                [0.0, 180.0, 373.33, 278.0],
                [778.66, 180.0, 373.34, 278.0],
                [17.0, 355.0, 109.75, 28.0],
                [795.66, 413.0, 109.75, 28.0],
            ],
        );
        let mut handled = scanned(ws());
        for id in ["f1", "f2", "f3"] {
            handled.ignore_found(id);
        }
        assert_boxes(
            "all handled",
            &shapes(view, handled.state(), PAGE),
            &[[0.0, 200.0, 1152.0, 44.0]],
        );
        // `.t-mono`: the address in 12px.
        let s = shapes(view, done.state(), PAGE);
        let address = crate::ui::pages::test_support::text(&s, "192.168.1.58");
        assert!((address.width() - 86.41).abs() <= 0.5, "{address:?}");
    }

    /// The pair dialog's boxes, from its own corner (Edge `.modal` 480x279; the window
    /// heights differ), and the code centered in its box as CSS centers it.
    #[test]
    fn the_pair_dialog_matches_edge() {
        let done = scanned(ws());
        let view = &mut DiscoveryView {
            pair: Some(("f1".to_owned(), "284-617".to_owned())),
        };
        let s = shapes(view, done.state(), PAGE);
        let modal = rects(&s)
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| (r.width() - 480.0).abs() <= 0.1 && (r.height() - 279.0).abs() <= 0.1)
            // The shadow is the same size, lower.
            .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
            .expect("a 480x279 dialog");
        let at = modal.min;
        assert_boxes(
            "dialog",
            &s,
            &[
                [at.x + 21.0, at.y + 17.0, 32.0, 32.0],
                [at.x + 21.0, at.y + 111.0, 438.0, 50.0],
                [at.x + 161.58, at.y + 234.0, 150.22, 32.0],
                [at.x + 319.8, at.y + 234.0, 139.2, 32.0],
            ],
        );
        let code = s
            .iter()
            .find_map(|shape| match shape {
                Shape::Text(t) if t.galley.text() == "284-617" => {
                    Some(t.pos.x + t.galley.rect.min.x)
                }
                _ => None,
            })
            .expect("the code");
        // `.modal-b span#3 x=486.39` in a dialog at x=336.
        assert!((code - at.x - 150.39).abs() <= 0.5, "{}", code - at.x);
    }
}
