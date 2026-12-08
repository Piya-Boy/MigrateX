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
| `.badge` and `b-ok`, `b-warn`, `b-err`, `b-info` | Match | Match | | Match |
| `.badge.b-sim` | Match | Match | | Match |
| `.dot`, `.count` | Match | Match | | Match |
| `.chip`, `.chip.on` | Match | Match | | Match |
| `.pill` | Match | Match | hover | Match |

### Cascade Findings

The rendered mockups differ from a plain reading of the class rules. Computed styles in Edge are the reference:

- `:is(.mx,.page) button{color:inherit;font-size:13px}` has specificity (0,1,1). It outranks single-class rules, so every `<button>`, `.btn-p` and `.btn-d` included, shows its label in the inherited `text` color at 13px. `.btn-s`, `.chip`, `.pill`, and `.st` declare 12px but render at 13px; `.icon-btn`, `.chip`, `.pill`, `.tab`, and `.nav` declare `text2` but render in `text`. Two-class rules such as `.chip.on`, `.st.cur`, and `.seg button` still apply.
- `box-sizing:border-box` with an auto width adds the 1px border to the width on both sides, transparent borders included (`.btn-g`).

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
- `.stat b`, `.t-num`, and `.tbl .num` use `tabular-nums`. Inter's tabular figures differ in width (1328/2048 em) and in design: the tabular `1` has a foot. The app draws them from `assets/fonts/InterTabularFigures.ttf`.
- A button inside `.empty` inherits `text2` (`color:inherit`), so `Button::color` sets the label color from the parent.
- `.callout .ci` has a 1px top margin, so the icon sits 1px below the first line's top.
- A transparent border still takes 1px, and the background shows under it (`.callout.info`, `.tl-d.ok`, and the other tones). The app draws these with no stroke: callouts take the 1px into their padding, and toned timeline dots fill the whole 24px circle. The first port filled the dots to 23px; sampling the dot edge found it.
- A CSS `margin-top` after a flex `gap` maps to `ui.add_space(margin)`: egui has already added the item spacing (the gap) when the next item starts. For `.stat`'s `margin-top:6px` bar that is `add_space(6.0)` with the 2px gap.

### Approximations

- Pages pass the tallest child's height to `card_header` and `card_footer`: egui centers a row's children as it places them, so it must know the row height first. CSS finds it after layout.
- `columns` does not stretch its cells to the row height as CSS grid does, so a `.stat` in a grid row takes the row height as `min_height` (88 in the probe, where one stat holds a bar).
- `.log` scrolls with egui's scroll bar, not the browser's.
- `.stack` segments wider than the remaining track are cut at its end; CSS would shrink every segment (`flex-shrink`). The mockups' segments sum to 100% or less.

### Not Yet Ported

Insets (no mockup uses `.inset`), the drop zone (`.dz`), inputs, selects, search, switches, checkboxes, radios, segmented controls, tabs, option cards, tables, menus, modals, drawers, toasts, tooltips, and the stepper. Each lands with its own section here.
