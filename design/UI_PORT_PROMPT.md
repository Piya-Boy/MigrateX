# UI Port Prompt: HTML Mockups to Rust + egui

Use this prompt for roadmap item 1 (UI shell) and for every later UI screen. Start with: `Read design/UI_PORT_PROMPT.md and follow it for <Screen>.dc.html.`

## Goal

Port each mockup in `design/mockups/` to Rust + egui so that it matches the mockup exactly. A user who puts the mockup and the app side by side must see the same screen.

"Matches exactly" means all of these are identical:

1. **Structure.** Same regions, same order, same nesting: page header, cards, rows, columns, tables, menus, dialogs.
2. **Content.** Same text, character for character: titles, subtitles, labels, buttons, help text, empty states, badges, and units. Same icons (Lucide names from `<dc-import name="Icon" n="...">`) at the same sizes.
3. **Measurements.** Same widths, heights, gaps, paddings, radii, borders, and font sizes and weights. Use the values in inline `style="..."` attributes, the board sizes in `canvas.json`, and the tokens in `DESIGN.md` §4.
4. **Color.** Same colors in Light and Dark themes, taken from `DESIGN.md` §4.1 and §4.5. Never invent a color.
5. **States.** Every `sc-if` branch is reachable: hover, active, selected, disabled, focused, loading, empty, error, edit mode, open menus, and dialogs.
6. **Behavior.** Every handler in the `DCLogic` script works the same way: clicks, toggles, drag to reorder, resize, add, remove, hide, show, reset, navigation, and persistence ("changes save automatically").

## Read Before Porting a Screen

1. `design/mockups/README.md`.
2. The target `<Screen>.dc.html`: markup, inline styles, and the `<script type="text/x-dc">` block.
3. `Main.dc.html` for the shell, the theme switch, and how the screen is mounted.
4. `DESIGN.md` §4 (tokens), §5 (components), §10 (egui guidance), §11 (checklist).
5. The Rust code already ported, to reuse components.

## Mapping Rules

| Mockup | Rust + egui |
|---|---|
| `class="..."` (`btn`, `btn-p`, `card`, `card-h`, `card-b`, `badge`, `chip`, `callout`, `field`, `input`, `select`, `switch`, `chk`, `tbl`, `stat`, `kv`, `bar`, `empty`, `menu`, `scrim`, `icon-btn`) | One reusable widget function per class in `src/ui/components/`. Build each once, then reuse it. |
| `t-page`, `t-sub`, `t-card`, `t-cap`, `t-mono`, `t-num` | Named text styles in `src/ui/theme/`, built from `DESIGN.md` §4.2. |
| `row`, `col`, `grow`, `wrap`, `gap:` | `ui.horizontal`, `ui.vertical`, `ui.horizontal_wrapped`, and item spacing taken from the gap value. |
| `{{name}}` | A field, or a value derived from a field, in the screen's view state. |
| `sc-if value="{{x}}"` | `if x { ... }` |
| `sc-for list="{{xs}}" as="x"` | `for x in &xs { ... }` |
| `onClick="{{handler}}"` | `if response.clicked() { ... }`. The handler sends an intent to the application layer, or changes view state only. |
| `dc-import name="Icon" n="plus" size="14"` | `icon(ui, Icon::Plus, 14.0)` (`src/ui/theme/icons/`), drawn from the Lucide path data in `Icon.dc.html`. |
| `DCLogic` `this.state` | The screen's view state struct. |
| JSON in `this.props.s` and `renderVals()` | Fixture data behind an application-layer trait (ADR 0001). |

## Architecture Rules

- UI code lives in `src/ui/`. Migration business logic never goes there. Handlers that do more than change view state call application-layer use cases.
- Fixture data comes through application-layer traits, never hard-coded in widgets. Label it as simulated, as the mockup does.
- Never block the UI thread. Simulated real-time updates use `ctx.request_repaint_after`.
- Use the centralized tokens. Writing a color or size literal in a screen file is a defect. Add it to the theme instead.
- Persist window size, position, theme, sidebar state, and dashboard layout (`DESIGN.md` §2).

## Known Gaps: Research First, Then Escalate

Do not paper over these. Research per `RESEARCH.md`. If a gap blocks an exact match, write it to `QUESTIONS.md` with the closest option you can build.

1. **Missing stylesheet.** The canvas's shared stylesheet (`/_blob/481e2c95...`) was not exported. Class styles come from `DESIGN.md` §4 and §5 plus the inline styles. If a value is in neither, ask. Do not guess. Recovered 2026-12-08 as `design/mockups/shared.css`. Q-002 (answered 2026-12-08) makes it the source for every value `DESIGN.md` §4.1–§4.4 does not define (`DESIGN.md` §4.5).
2. **Thai text shaping.** Check whether the egui version in use places Thai vowel and tone marks correctly with Noto Sans Thai. Test it with real Thai strings. If rendering is wrong, escalate. Checked 2026-12-08 with egui 0.38: correct, because egui shapes text with harfrust (`ui::theme::fonts` tests, `assets/fonts/README.md`).
3. **CSS effects egui lacks.** Blurred shadows, gradients, transitions, and `backdrop-filter` need custom painting or an approved approximation. Record each approximation in the screen's fidelity notes.
4. **Font rendering.** egui rasterizes text differently from a browser. Sub-pixel differences are acceptable. Differences in size, weight, line height, or wrapping are not.

## Verification for Each Screen

1. All five commands from `CLAUDE.md` pass.
2. Run the app. Visit the screen in Light and Dark themes at the mockup's board size from `canvas.json`.
3. Walk every `sc-if` state and every handler. Each one must be reachable and must behave as the script does.
4. Compare against the mockup region by region, using the six areas under Goal. Fix each difference, or record it as an approved approximation.
5. Write fidelity notes in `design/fidelity/<Screen>.md`. Use one checklist line per region, and list approximations and open questions.
6. Run the `DESIGN.md` §11 checklist.

Mark a screen done only when every region matches or has a recorded, approved approximation. Never report "100% match" for a screen with open gaps.

## Order

1. Theme and tokens, fonts, and icons.
2. Shared components (one per class in the Mapping Rules table).
3. `Main.dc.html` shell: sidebar (expanded and collapsed), navigation, and the theme switch.
4. `Dashboard.dc.html`, complete with widget customization (`DESIGN.md` §2: Dashboard first).
5. The remaining pages, as screens with fixture data or as labeled placeholders, per ADR 0001.
