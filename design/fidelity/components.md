# Components: Fidelity Notes

Source: `design/mockups/shared.css` class rules and the Edge-rendered mockups (`README.md`). Code: `src/ui/components/`.

## Buttons and Marks (2026-12-08)

Compared: a probe page with the same markup on `shared.css` against the app, Light and Dark, at 96 DPI, plus the Dashboard top bar and header in the rendered `Main.dc.html`. Sizes and default colors are compared by screenshot and by `getBoundingClientRect`; hover, disabled, and focus colors are checked by unit tests against the class rules.

| Class | Size | Color | States | Result |
|---|---|---|---|---|
| `.btn` | Match (widths within 0.05px of the browser) | Match | hover, `[disabled]`, `:focus-visible` | Match |
| `.btn-p`, `.btn-d`, `.btn-g` | Match | Match; label color pending Q-007 | hover | Match |
| `.btn-s`, `.btn-i` | Match | Match | | Match |
| `.icon-btn` | Match | Match | hover, focus | Match |
| `.lnk` | Match (156.59×16 in Edge, 156.56×16 in the app) | Match | hover | Match |
| `.badge` and `b-ok`, `b-warn`, `b-err`, `b-info` | Match. The 12px label, half a pixel off the grid in its 20px box, goes to the pixel above (`Inline::text_up`), as Edge draws a span on the page's 20px line; glyph rows match on Transfer (178 to 186), Package (440 to 451), and Dependencies (356 to 367); on the Dashboard a table cell's "Valid" and a device row's "LAN" start 5px under the fill's top, as in Edge | Match | | Match |
| `.badge.b-sim` | Match | Match | | Match |
| `.dot`, `.count` | Match | Match | | Match |
| `.chip`, `.chip.on` | Match | Match | | Match |
| `.pill` | Match | Match | hover | Match |

### Cascade Findings

The rendered mockups differ from a plain reading of the class rules. Computed styles in Edge are the reference:

- `:is(.mx,.page) button{color:inherit;font-size:13px}` has specificity (0,1,1). It outranks single-class rules, so every `<button>`, `.btn-p` and `.btn-d` included, shows its label in the inherited `text` color at 13px. `.btn-s`, `.chip`, `.pill`, and `.st` declare 12px but render at 13px; `.icon-btn`, `.chip`, `.pill`, `.tab`, and `.nav` declare `text2` but render in `text`. Two-class rules such as `.chip.on`, `.st.cur`, and `.seg button` still apply.
- `box-sizing:border-box` with an auto width adds the 1px border to the width on both sides, transparent borders included (`.btn-g`).
- `[disabled]` fades the whole button at once (`opacity:.45`). A primary or danger button's border is the fill's color, so the app no longer draws it: drawn faded over the faded fill, it showed a darker 1px edge. Compared on Final Confirmation's Start (2026-12-09). An inline `height` and `font-size` (`Button::size`) and a stretched width (`Button::full_width`) are supported.

### Approximations

- Icon strokes: egui antialiases the 1.9-unit Lucide stroke slightly heavier than the browser's SVG renderer, and round joins are egui's default (see `src/ui/theme/icons/mod.rs`).
- `[disabled]` opacity: CSS fades the whole button as one layer; egui fades the fill, border, and content separately. Label pixels over the fill differ slightly.
- Hover transitions (`.12s`) are not animated.
- Text rasterization differs at the sub-pixel level (`design/UI_PORT_PROMPT.md` gap 4).

## Surfaces and Content (2026-12-08)

Compared: a fragment with each class, rendered by `scripts/fidelity/probe.py` in a 420px column, against the same layout in the app, Light and Dark, at 96 DPI. Boxes come from `getBoundingClientRect`. `scripts/fidelity/diff.ps1 -Threshold 16 -Mask` marked every differing pixel; each marked shape was zoomed or sampled. What remains is antialiasing: text (ClearType in Edge, grayscale in egui; glyph positions and baselines agree) and shape edges (egui feathers edges over about 1px, Edge draws circle and corner edges crisper; bar, meter, tile, and button edges sit on the same pixels with partial coverage within a few levels). Unit tests in `src/ui/components/surface.rs` pin the measured heights and fills.

| Class | Size (Edge) | Color | Result |
|---|---|---|---|
| `.card`, `.card-h`, `.card-b`, `.card-f` | Match: header 34, footer 39, the probe card 195 | Match, shadow included | Match |
| `.callout` and `info`, `warn`, `err`, `ok` | Match: one line 44, three lines 80 at 420px | Match | Match |
| `.stat`, `.stat b` | Match: 74 high alone | Match; tabular figures match | Match |
| `.kv` | Match: rows 20 high, 8 apart, value column at 176; `<dl>` margins 13 | Match | Match |
| `.ico` and tones | Match: 32×32 | Match | Match |
| `.empty`, `.eic` | Match: 214 high with a button | Match | Match |
| `.bar`, `.bar.thick`, tones | Match: 6 and 10 high, fill inside the border | Match | Match |
| `.stack` | Match: 10 high, 2px gaps | Match | Match |
| `.tl`, `.tl-i`, `.tl-d` | Match: items 50, last 36 | Match | Match |
| `.log` | Match: 74 high for three lines | Match | Match |
| `.meter` and `mid`, `weak` | Match: 4 high, 4px gaps | Match | Match |
| `.hr` | Match | Match | Match |

### Findings

- `<b>` asks for weight 700, but the mockups load Inter only up to 600, so it renders the 600 face. `typography::BOLD` is 600.
- `.stat b`, `.t-num`, and `.tbl .num` use `tabular-nums`. Inter's tabular figures differ in width (1328/2048 em) and in design: the tabular `1` has a foot. The browser applies all of Inter's `tnum`, which also gives the hyphen the figure width and the space 550/2048 em (Inter's own is 576): in the probe, Validation's Package value (15px, 600, -0.15px letter spacing) is 105.11 wide as eleven zeros and 143.89 with a space between each, 3.878 a space, so 4.028 = 550/2048 em before the spacing; a no-break space measures the same. The app draws all 38 characters the feature covers from `assets/fonts/InterTabularFigures.ttf`: "dev-workstation-2026-12" in Validation's Package stat now spans the same ink as Edge (x 14 to 208).
- A button inside `.empty` inherits `text2` (`color:inherit`), so `Button::color` sets the label color from the parent.
- A `.t-mono` ID inside a 13px paragraph (`Run::mono`) is JetBrains Mono 12px and makes the line a pixel deeper: Chrome rounds each font's ascent and descent to whole pixels, and the mono descent is 4 against Inter's 3. Migration Progress's `.t-sub` is 19 high, not 18 (2026-12-09).
- A `.chip` led by a `.t-mono` job id (Recovery) is `badge::chip_id`: the id in JetBrains Mono 12px 500, the chip's 4px gap, then the label. `Inline::first` gives the label's first part its own face (2026-12-09).
- In a flex row, egui adds the item spacing in force when an item is placed, after it. To get a different gap before the next item, as with Recovery's caption 8px before the chips and the chips 6px apart, change the spacing before placing the item the gap follows.
- `.callout .ci` has a 1px top margin, so the icon sits 1px below the first line's top.
- A transparent border still takes 1px, and the background shows under it (`.callout.info`, `.tl-d.ok`, and the other tones). The app draws these with no stroke: callouts take the 1px into their padding, and toned timeline dots fill the whole 24px circle. The first port filled the dots to 23px; sampling the dot edge found it.
- A CSS `margin-top` after a flex `gap` maps to `ui.add_space(margin)`: egui has already added the item spacing (the gap) when the next item starts. For `.stat`'s `margin-top:6px` bar that is `add_space(6.0)` with the 2px gap.

### Approximations

- Pages pass the tallest child's height to `card_header` and `card_footer`: egui centers a row's children as it places them, so it must know the row height first. CSS finds it after layout.
- `columns` does not stretch its cells to the row height as CSS grid does, so a `.stat` in a grid row takes the row height as `min_height` (88 in the probe, where one stat holds a bar).
- `.log` scrolls with egui's scroll bar, not the browser's.
- `.stack` segments wider than the remaining track are cut at its end; CSS would shrink every segment (`flex-shrink`). The mockups' segments sum to 100% or less.

## Form Controls (2026-12-08)

Compared: a fragment with each control (`.field` with a select and an input, a placeholder input, `.input.err`, a disabled input, `.search`, three `.chk`, three switches, a range, two `.seg`, `.tabs` with a count and an icon, three `.opt`), rendered by `scripts/fidelity/probe.py` in two 420px columns, against the same layout in the app, Light and Dark, at 96 DPI. `diff.ps1 -Threshold 16 -Mask` marked the differences; each marked shape was zoomed or sampled. What remains is text antialiasing (glyph boxes agree within 1px) and edge feathering. Unit tests in `src/ui/components/form.rs` pin the measured sizes, colors, and click and keyboard behavior.

| Class | Size (Edge) | Color | Result |
|---|---|---|---|
| `.field` | Match: label 20, gap 6, control 32 (58) | Match | Match |
| `.input`, `.err`, `[disabled]`, placeholder | Match: 32 high, text 11px in | Match | Match |
| `.input.t-mono` | 13px JetBrains Mono (computed) | Match | Not compared on screen |
| `.search` | Match: text 31px in, icon at (9, 9) | Match | Match |
| `.select` | Match: 32 high, text 15px in | Match; arrow sampled | Match (closed) |
| `.chk`, checkbox | Match: box 16 at +1, label 24px in, 18px lines | Edge's native colors sampled, both themes | Match |
| `.switch` | Match: 36×20, knob 16 at 2 or 18 | Match | Match |
| range | Match: 20 high with margins, track 8, thumb 16 | Edge's native colors sampled | Match |
| `.seg` | Match: 132.72 wide for S/M/L/XL, buttons 26 | Match | Match |
| `.tabs`, `.cnt` | Match: 36 high, Overview 83.02, Items 94.78 | Match | Match |
| `.opt`, `.on`, `[disabled]` | Match: 64 high for two lines and a tile | Match | Match |

### Findings

- `:is(.mx,.page) button{color:inherit;font-size:13px}` outranks `.tab`: tabs render 13px in `text`. `.seg button` comes later with the same specificity and keeps 12px `text2`.
- `.cnt` inherits the tab's weight 500.
- The selected tab's underline is 1px, not the 2px `.tab` declares: `.tabs{overflow-x:auto}` clips the pixel `margin-bottom:-1px` pushes out, leaving one accent row above the 1px `border` line. Found 2026-12-23 in full-window screenshots; the app drew 2px.
- A `.seg` in a `.col` (Migration Progress's speed) is stretched across the column by `align-items:stretch`; its buttons stay at the start (`form::seg_stretched`, 2026-12-09).
- `.input` comes after `.t-mono` in `shared.css`, so a mono input is 13px, not 12px.
- `.opt:hover:not([disabled])` outranks `.opt.on`: a hovered selected option shows a `border2` border while its 1px `primary` inset shadow stays.
- Chromium pads a `<select>`'s text 4px inside its own padding (15px from the box edge).
- Native controls: Edge draws the checkbox, the select arrow, and the range with its own colors, not the page's. The app draws them from colors sampled in both themes (`CheckColors`; range track `#EFEFEF` with a `#B2B2B2` border, `primary` fill and thumb). The range thumb shows about 7.4px of radius at its edge pixels, and the check mark sits inside the box less 1px.

### Approximations

- The select's open list: Edge shows an OS list, which a screenshot cannot capture. The app opens a `.menu`-style popup (`elev`, `border2`, radius 10, `pop` shadow) and marks the current option with a check. Arrow keys step through options while the select has focus.
- Native hover and pressed states of the checkbox, select, and range were not sampled; the app does not change them on hover.
- `.switch[disabled]` fades the whole control as one layer; egui fades each shape, which would turn the knob grey. No mockup disables a switch, so `switch` has no disabled state.
- Text selection color and caret follow egui (caret 1px in `text`).
- `.textarea` and radio inputs: no mockup uses them; not ported.

## Table, Menu, Toast, Tooltip, Stepper (2026-12-08)

Compared: a fragment with the Dashboard's packages table (link, `.num`, `.muted`, and icon-badge cells, one `tr.sel`), an Items-style table with the Conflicts page's inline border (`.cb` checkboxes, a `.th-b` sort header, a two-line name cell, an icon button), a `.menu` with a `.mh` heading, icon items and a `.sep`, a two-line `.toast`, a tooltip box, and two `.sg` stepper groups, in a 640px and a 360px column, Light and Dark, at 96 DPI. Table cells were also probed one kind at a time (text, link, plain badge, icon badge, icon button, checkbox, two-line). `diff.ps1 -Threshold 16 -Mask` marked the differences; element boxes, darkness centroids, and edge pixels were compared. Text columns land on the same pixels; vertical centroids agree within 0.5px; tooltip and current-step edges match exactly in Dark. Unit tests in `src/ui/components/table.rs`, `overlay.rs`, and `form.rs` pin the measured sizes and behavior.

| Class | Size (Edge) | Color | Result |
|---|---|---|---|
| `.tbl`, `th`, `td`, `tr.sel`, hover | Match: header 36, rows 41 with a badge, 40 with text; column edges within 0.75px of 271.78/88.09/124.02/156.11 | Match | Match |
| `.tbl` with inline border | Match: 155 for a header and two two-line rows | Match | Match; square corners as in Edge |
| `.cb`, `.th-b`, `.num` | Match: `.cb` grows from 36 to 40; header 23 high with a checkbox | Match | Match |
| `.menu`, `.mh`, `.sep`, items | Match: 240×143 | Match | Match |
| `.toast`, `.toasts` | Match: 61 for two lines at 360; message 47px in | Match | Match |
| `.tip`, `.tip-b` | Match: 24 high, 8px right or 6px below | Match | Match |
| `.stepper`, `.sg`, `.st`, `.n` | Match: group 64, `Source` 82 wide, `Scan` 69.23 | Match | Match |

### Findings

- Table columns follow the browser's automatic layout: each column takes its widest cell, and the spare width goes to auto columns in proportion to that width. A `min-width` counts as content (Edge: 150px against "bbbb" in 400px splits 291.47/108.53). A set width (`.cb{width:36px}`) grows to content that cannot wrap (40) and takes no spare. Percent widths are exact.
- Cell content sits on CSS line boxes, measured cell by cell: text and links make a 20px line, a 16px `.lnk` centered on it. A plain badge's baseline is 1px below the line's, so the line is 21px with the badge 1px down. A badge with a leading icon takes its baseline from the icon's bottom edge: 21px with the badge at the top. A checkbox's baseline is its bottom margin edge: 22px in a 13px cell, 23px in the 12px header, the box 1px down. `.th-b`'s 13px label makes a 21px header line.
- `vertical-align:middle` keeps half pixels: a 20px line in a 21px row sits 0.5px down (darkness centroid 74.10 in Edge).
- `:is(.mx,.page) button{font-size:13px}` outranks `.th-b{font:inherit}` and `.st{font-size:12px}`: sort headers and steps are 13px.
- `border-radius` does not apply to a collapsed-border table: the Conflicts table has square corners.
- A step can be done and locked at once (`.st.done[disabled]`, after the migration starts): `Step::locked` is separate from `StepState`.
- A collapsed 1px frame (`Table::bordered`): the columns share the inside width plus half the frame on each side, and the first and last columns count that half border in their intrinsic widths (Edge, on the Conflicts tables: within 0.06px; without it, up to 0.44px off).
- `.st:hover:not([disabled])` outranks `.st.cur`: a hovered current step is `surface` text on `surface2`.
- A flex item's `z-index` applies without positioning, so the probe's menu shadow falls over the toast below it. Pages open menus as popups, so this does not arise.

### Approximations

- Each table cell is drawn more than once a frame: hidden passes measure max-content (and min-content for set widths, or when columns overflow), then the visible pass draws. Min-content is measured at zero width, where egui breaks a word that does not fit; CSS keeps a word whole, so a text cell's min-content is smaller than Edge's. It matters only when a table is too narrow for its content.
- Widgets that fill the available width (`Input`, `select` without a width, `bar`, `meter`) take the whole table in the max-content pass. CSS gives them their own min-content. The Methods table's `select.w-full` cell needs this handled when that page is ported.
- `max-width` on table cells is not modeled; Edge's handling of it in automatic layout was not probed.
- Menus open through egui's popup, which fades in over egui's animation time and spends its first frame on sizing; CSS shows them at once. Toasts disable the fade.
- `title` tooltips on steps are not shown.
- The stepper scrolls with egui's scroll bar.

## Modal, Drawer, Scrim (2026-12-08)

Compared: the Devices page's "Add device manually" modal (`.modal-h` with an `.ico` tile and `.t-sec` title, a `.field` and an info `.callout` in `.modal-b`, two buttons in `.modal-f`) and the Items page's detail drawer (`.drawer-h` with a tile, a bold name over a caption and an `.icon-btn`; a badge, callout, `.kv` and caption in `.drawer-b`; `.drawer-f`), each over `.scrim`, in a 1440×900 window, Light and Dark, at 96 DPI. Crops of the dialog regions were compared with `diff.ps1 -Threshold 16 -Mask`: only text antialiasing and the primary button's subpixel edge differ; callout text rows match Edge row for row. Unit tests in `src/ui/components/overlay.rs` pin the measured boxes on the probe's 1416×808 viewport.

| Class | Size (Edge) | Color | Result |
|---|---|---|---|
| `.scrim` | Match: covers the window | Match: `--scrim` | Match |
| `.modal`, `.modal-h`, `.modal-b`, `.modal-f` | Match: 480×266 centered; header 48, body 159, footer 57; buttons at 753.86 and 831.03 (within 0.05px) | Match | Match |
| `.modal.lg`, `max-height:90vh` | Match: 640 wide; 727.19 high at most on 808 | Match | Match |
| `.drawer`, `.drawer-h`, `.drawer-b`, `.drawer-f` | Match: 460 wide, full height; header 65 with its line; body 16 padding and gaps; footer 57 | Match | Match |

### Findings

- `.modal-b` sets `line-height:19px`, and a `.field` label inside inherits it: the field is 57 high, not 58. `form::field_on` takes the inherited line height.
- `.callout` sets its own 13/18 type, so callouts are the same in a modal and a drawer.
- `.modal-f` and `.drawer-f` are `justify-content:flex-end` with the buttons in document order, so Tab reaches Cancel before the primary button. An egui right-to-left row would reverse that; the footers measure the buttons in a hidden pass and lay them out left to right instead.
- The drawer's `<dl class="kv">` keeps its 13px margins inside the flex body, as on cards: the caption after it sits 13 + 16 below.

### Approximations

- Modals and drawers are egui modals: Escape and a click on the scrim close them. The mockups close on the scrim and the buttons only; Escape is added for keyboard use.
- egui places a centered area on whole pixels: a modal whose free space is odd sits up to 0.5px higher than in CSS (40 for Edge's 40.4).
- Pages put a drawer header's text column in a top-down child `w` wide; egui cannot grow a flex item, so the width is the row's remainder minus the close button.

### Not Yet Ported

Insets (no mockup uses `.inset`) and the drop zone (`.dz`, with the Packages page). Each lands with its own section here.

- **Half-pixel labels (2026-12-09).** A 12px `.badge` label is centered 2.5px into its 20px box. Edge draws it on the pixel above (a span on the page's `line-height:20px`); egui rounds it to the pixel below, so `Inline` floors it for badges only (`text_up`). A `.seg` button's 12px label (5.5px into 26, `line-height:normal`) and an 11px `.count` (2.5px into 18) land on the pixel below in Edge too, so they keep egui's rounding: compared row by row on the Dependencies screenshots. Tests: `labels_sit_where_edge_draws_them` (badge.rs) and `a_segment_label_stays_half_a_pixel_down` (form.rs).
