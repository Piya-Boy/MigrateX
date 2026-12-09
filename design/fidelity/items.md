# Item Selection (`Items.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Items step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'items'"`) in Light and Dark. Three states:
- nothing selected;
- the fourteen items Select recommended picks, seeded with `--replace "sel: {}, methods" "sel: { … }, methods"`;
- the details drawer open, seeded with `open: 'ps'` (or `'pg'` for the probes) in a temporary copy of `Items.dc.html` in the probe site. The copy was restored afterwards.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps: New Migration, the agent approval, Run diagnostics, Grant elevation, Start scan. Then Continue, then Select recommended, or the first row's chevron.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots compare the page area (1152×760 from the top of the stepper) and the drawer (460×900 at the window's right edge). `diff.ps1 -Threshold 16` marks text antialiasing and icon strokes only, about 4% of the page, apart from the findings below. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Select recommended (178.38) and Clear selection (`.btn-g`, 118.89, disabled with nothing selected) under the subtitle at y 156; 174 at 672 | Match | Match |
| `.row.wrap` toolbar | Search 280 wide at 208. Ten category chips with faint counts on the next line at 248, 6 apart: two lines at 672 (the seventh at 0,298). Support label and select (123 wide) on the third line at 282: at the start at 1152, at the end at 672 (`.sp` wraps with it once the chips wrap) | Match | Match; chips drift by at most 0.11 across a row (glyph positions) |
| `.tbl` | 1150 wide at 1,335. Header row 39.5, rows 57 (77 at 672, where names wrap). Columns 40 / 400.30 / 176.84 / 160.41 / 114.33 / 180.86 / 77.27. Checkboxes at 13 (header 344, first row 393). Rows by name, case-insensitive (`localeCompare`): "Node.js" before "NVIDIA" | Match: `tr.sel` rows `surface2`, badges ok, warn and err with check-circle, alert and ban icons | Match at 1152; at 672 the Name/Category/Version columns land within 0.5 (min-content of glyph-wide words) |
| Empty state | No items match, the header row kept, Clear filters (small) resetting search, category and support | Match | Match (by test) |
| `.card-f` | 39 high: count and size in `.t-sub` at 17,1354, the hint right-aligned at 1355 ("Select at least one item to continue." / "Next: choose a method…") | Match | Match |
| `.drawer` | 460 wide at the window's right edge. Header 65: tile 32 at +17,16, name over "publisher · version" at +57,14, close at +412. Body from 81: badge, callout (117, 62 high), `.kv` with 160px labels from 208 (Available methods wraps to 40), the note at 361. Footer 57: Close and the primary action, 8 apart, 16 from the right | Match | Match; see Approximations |
| `footer.foot` | "Select at least one item to migrate." until one item is selected (`stepGate`) | Match | Match |

### Findings

- **The selection lives in the application layer:** `WorkspaceState.items` with `CatalogItem.selected`, and `Workspace::toggle_item`, `set_selected`, `select_recommended`, `clear_selection`.
  - Locked (unsupported) items can never be selected, whatever the caller asks. The mockup only disables their checkbox.
  - Select recommended leaves Secrets and Drivers alone and shows "Recommended items selected. Secrets stay unselected on purpose.".
  - A new source keeps the selection (`setSrc`); New Migration clears it (`freshW`).
- **Filters, sort and the open drawer are page state (`ItemsView`).** They start over whenever the wizard leaves the step, as the component's state does when it unmounts.
- **Table columns now follow CSS min-content.** `Table` measured min-content by laying text out at width 0, and egui breaks a word that does not fit while a browser lets it overflow. That made every column's min-content a single glyph.
  - Text now wraps by CSS line breaking (`typography::css_breaks`, since `methods.md`): a word wider than the line overflows whole, so text laid out at width 0 is min-content. Nowrap labels (no wrap width) stay whole.
  - This fixes the 672 table, which had overflowed by 58px. `.rowbtn` names wrap in their cell.
- **`tests/architecture.rs` blanks string literal contents before looking for `unsafe` and crate names.** The fixture note "Copying the data directory is unsafe." is UI text, not code. Char literals `'"'` and `'\"'` do not open a string.

### Deviations

- PLACEHOLDER: steps 15 and 16 (5 since `methods.md`, 6 since `deps.md`, 7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- Thai text has no break opportunities in the app (spaces and hyphens only, since `methods.md`): Edge breaks Thai by dictionary. A Thai run stays whole at min-content and in every wrap, so a run longer than its line overflows. The one Thai name is narrower than the widest word in its column, so no width changes.

### Approximations

- **Glyph widths.** Chips and columns move by fractions of a pixel: egui's advances differ slightly from Edge's. The drawer callout used to wrap after "sign in" where Edge keeps "to"; the cause was egui's wrapping of a trailing space, not shaping, and since `methods.md` it wraps as Edge does (screenshot 2026-12-09).
- `<b>` renders in Inter Bold from egui; glyph edges differ from Edge's, as elsewhere.

### Not Compared

- The drawer footer by screenshot: Edge's window is 1400 high, so its footer lies outside the 900px crop. Its boxes are pinned by `items_drawer_matches_edge`.
- Hover and focus rings on rows, names and chevrons.
- The scrim behind the drawer: it is the shared `overlay::drawer`, compared in `components.md`.
