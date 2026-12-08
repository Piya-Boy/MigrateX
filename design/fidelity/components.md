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

### Not Yet Ported

Cards, callouts, insets, stats, key/value, icon tiles, timelines, logs, progress bars, inputs, selects, search, switches, checkboxes, radios, segmented controls, tabs, option cards, tables, empty states, menus, modals, drawers, toasts, tooltips, and the stepper. Each lands with its own section here.
