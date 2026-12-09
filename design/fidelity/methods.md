# Migration Methods (`Methods.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Methods step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'methods'"`). The fourteen items Select recommended picks are seeded with `--replace "sel: {}, methods: {}" "sel: { … }, methods: { … }"`, in three states:
- no method chosen: screenshots, Light and Dark;
- every row on its recommended method (Apply recommended): screenshots, Light and Dark;
- Visual Studio Code set to Reinstall and PostgreSQL to Skip: probe boxes only, at 1464 and 984.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `items.md`, then Select recommended, Continue, and for the third state Apply recommended.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks text antialiasing only (Edge draws ClearType fringes, egui grayscale): borders, badges, selects, and backgrounds do not differ. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Apply recommended to unset rows (263.08) at the right of the title at 1152, under the subtitle at 174 at 672; disabled when no selected row is unset | Match | Match within 0.05 |
| `.callout.info` | 1152 × 62 at 160 (80 high at 672): bold "Why not just copy everything?" and the reason | Match | Match |
| `.tbl` | 1152 × 903 at 242 (1703 at 672). Columns from max-content: Item, Recommended (info badge, or "None"), Method (`min-width:230px`, the select `w-full`), What will happen (`max-width:420px`). Rows by catalog order; each row's height follows its tallest cell, the select centered | Match | Columns within 0.15 at 1152 (glyph widths), exact at 672; all fourteen selects at Edge's y at both widths |
| Select | 32 high, the label from +15, cut 27px from the right edge (border, padding, and the arrow's 16px box); options "Choose a method…", then the item's methods with "(recommended)" on the recommended one | Match | Match |
| `.card-f` | "**2** of **14** methods chosen" at 17,1116; "Items set to “Skip this item” are kept in the report as Skipped." right-aligned at 1117 | Match | Match |
| Empty state | No items selected, with Back to Item Selection (primary) | Match | Match (by test) |
| `footer.foot` | "N selected item(s) still need a migration method." while any row is unset (`stepGate`) | Match | Match |

### Findings

- **The chosen method lives in the application layer:** `CatalogItem.method`, `Workspace::set_method` and `apply_recommended_methods`.
  - Only a selected item has a method, and only one its row offers; anything else is refused.
  - Deselecting an item drops its method (`selectItem`, `selectMany`); New Migration clears them with the selection.
  - Apply recommended fills only unset rows and shows "Recommended methods applied to unset items. Review each row before continuing." Nothing is chosen until the user asks.
- **Text wraps by CSS line breaking (`typography::css_breaks`).** egui moved a word to the next row when the space after it did not fit; a browser lets that space hang. At 672 that broke "cache or winget," in the Reinstall note, seven lines instead of Edge's six, and the Adobe Photoshop callout in the Item Selection drawer. Lines now break at the last space or hyphen before the overflow, measured on unrounded glyph advances and rounded as egui rounds a galley's width, so text laid out at its own width keeps its lines. A word wider than the line overflows whole, so min-content is the text laid out at width 0; `typography::min_content` is gone. The Dashboard's wrap workarounds (one space wider for card titles, a pixel inside for shrunk captions) were removed: its Edge tests pass without them.
- **`blocked` returns a `Cow`:** the Methods gate counts the unset rows. Its singular keeps the mockup's wording, "1 selected item still need a migration method."

### Deviations

- PLACEHOLDER: steps 15 and 16 (6 since `deps.md`, 7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- The select's menu is the app's own menu (as on every select), not the operating system's list.

### Approximations

- `<b>` and labels render in egui's Inter with grayscale antialiasing; Edge uses ClearType. Glyph edges differ, positions do not.
- With methods chosen, the Method column is 0.22px narrower than Edge's (glyph widths), so each select's right border and arrow land one pixel left of Edge's after snapping.
- Break opportunities are spaces and hyphens only. Chromium's line breaker (UAX #14) also breaks after `/` and dashes and not before a digit after a hyphen (`2026-12-01`); text that needs those breaks would wrap differently. None does in the built pages.
- `.kv dd{word-break:break-word}` lets a browser split a value too long for its line; the app never splits a word, so such a value would overflow. No drawer value in the fixtures is that long.

### Not Compared

- The table below the 760px crop by screenshot: its boxes are pinned by `methods_match_edge_at_1152` and `methods_match_edge_at_672`.
- The open select menu: Edge draws the operating system's list.
- Hover and focus rings.
