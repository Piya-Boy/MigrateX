# Dashboard (`Dashboard.dc.html`)

Compared 2026-12-08: the board with its own snapshot data (`scripts/fidelity/board_probe.py`, tick 0) rendered by Edge, Light and Dark, against the app at 1440×900 and 96 DPI (`capture.ps1`, Dark picked through the theme menu with `-Clicks`). The probe measured at a 1176px viewport gives the app's 1152px page; the screenshots compare the page area, 1152×820 from the top of `.page`. `diff.ps1 -Threshold 16` marks text antialiasing only: the worst tiles (device names, package figures) differ in glyph edges, not in position, size, or color. The two removed widgets (Active Job, Needs Attention) were measured with `--replace 'vis\":\"removed' 'vis\":\"shown'`. Unit tests in `src/ui/pages/dashboard/mod.rs` pin the probe's boxes on the fixture at tick 0.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Match: title 24/32 at 0,0; subtitle at 36; buttons at 770.67, 895.55, 1015.58 (within 0.05px) | Match | Match |
| `.dash` grid | Match: 12 columns 16 apart; rows at 74, 463, 853 (and 1263 with all widgets); rows as tall as their tallest widget | Match | Match |
| Container queries | Match at the app's minimum 672px page (probe at 696): cards at 140/709/1099/1629, 553/374/514/451 tall; tiles 2×2; device rows 73–89 with wrapped text; legend wraps to 451; agent rows stack 10 apart; with all widgets, Active Job beside System Status and Needs Attention at 2096, its rows 77/61/61/77. At most 620 stacks all (unit math at 600, not compared) | n/a | Match |
| `.card-h` | Match: title at card + 41, 15 down; Live badge 17 from the right | Match | Match |
| Migration Overview | Match: tiles 126 wide at 17/153/289/425, wrapped caption, values at 174/158; stack at 251 | Match | Match |
| Connected Devices | Match: rows 53 high from 125; status column 72; buttons at 402 | Match | Match |
| Packages & Storage | Match: figures at 514/530; stack at 570 (segments within 0.05px); table header 36.5, rows 42 | Match | Column starts within 0.2px |
| Quick Actions | Match: 339.34 wide from 514, 38 apart; count at 1104,635 | Match | Match |
| Migration Activity | Match: items 50 apart from 904; button at 1202 | Match | Match |
| System Status | Match: values at 920/968/1036/1084, RAM wraps; sparklines 394×36 at 741; rule at 1116; agent row at 1129; note's "just now" at 1078.67, two lines | Match | Match |
| System Status: the agent and jobs cells | The shorter one centered in the row (1137 and 1157 beside a wrapped jobs note at 1129) | Match | Fixed 2026-12-23: the agent's texts sat 8px high at 1152 |
| Active Job | Match: id row at 1314, title at 1346, bar at 1376, buttons at 1398 | Match | Match |
| Needs Attention | Match: rows 61 apart from 1314, `.ico` at 1324; buttons at the row end | Match | Match |
| Customize: callout | Match (`--replace "edit: false" "edit: true"`): `.callout.info` at 74, 80 tall; with Quick Actions hidden, `Hidden:` at 41,119; chip at 91.06 (162.97×26); Reset layout at 260.03 (117.2×28). With every widget hidden the chips wrap to a second line and the callout is 112 tall. At 672: 98 tall, Reset at 41,197 | Match | Match |
| Customize: card headers | Match: rows at 174/575/977, cards 385/386/406 (headers 32); grip 17, icon 41, title 65; `.seg` at 282.28,189 (132.72×32, labels 0.06px narrower); buttons at 423/457/491/525, y 192; Live badge before the `.seg`. Small cards: the title shrinks to its longest word and wraps (header 40), the tools run past the card's edge (Quick Actions: `.seg` at 911.17, Hide at 1119.89). At 672: cards at 258/847/1249/1799, 573/386/534/471 tall | Match | Match |
| Customize: header buttons | Match: Add widget at 804 (two widgets are removed by default); Done (primary, check icon) at 928.88, 78.70 wide | Match | Match |
| Customize: empty state | Match: `.card` at 206 (1152×216), icon 40 at 556,247, title at 295, primary Reset layout at 524.89,349 (102.2×32) | Match | Match |

### Findings

- `.stack>i` are flex items with `flex-shrink:1`: when the segments fill the track, the 2px gaps come out of each segment in proportion to its width (Packages & Storage). `surface::stack` now does the same; Migration Overview's segments do not fill the track, so nothing shrinks there.
- The mockup writes the agent line ("Running · v0.9.2 · started on demand"), the 32 GB of RAM, the background tasks, and "GPU temperature: Unavailable" into the widget code. The app takes them from the workspace (`AgentSummary`, `Metrics::ram_total_gb`, `WorkspaceState::background_tasks`, set by the simulation, `Metrics::gpu_temperature_c`), so a real agent can fill them later.
- `.top` does not clip: when the right-hand group does not fit beside the 120px search, it follows the search and runs past the window's edge, as in the browser. The shell's connection pill was missing (`main-shell.md`, Findings) and lands with this slice.
- A legend item is a `.row{gap:4px}` of the dot, the label, and the figure: `{{g.label}} {{g.n}}` makes two flex items, so the space between them collapses into the 4px gap. Drawing "Running 1" as one string drifted 0.6px per item.
- A `{{binding}}` inside text renders as its own element, so `GPU temperature: … updated {{w.fresh}}.` is three flex items 6px apart. They shrink like flex items: even at 1152 "just now" gives up 0.67px and wraps to two lines. `icon_caption` lays the parts out with the same shrink rule (`flex_shrink`).
- Narrow pages (672, the app's minimum window): device rows grow with their wrapped name and caption instead of a fixed 53; the "5 online · 1 offline" count keeps its longest word's width (min-content), wraps to four lines, and runs 20px past the card's edge, as in the browser; the `.g2` agent rows stack 10 apart. `.content` clips at its padding box, so the overflowing count stays visible (shell test at 960).
- Tiles, device rows, and Quick Actions carry their button text as an accessible name ("Running: 1", "WORKSTATION-OLD, Online", "View Notifications, 4 unread").
- Completion toasts last 5 ticks and action toasts 4 (`ttl`); both count down before new ones arrive.
- Customize mode: `Show {{h.title}}` is two flex items 4px apart, like the legend; the chip was 0.57px narrow as one string. `Inline` labels split at `BINDING` to draw them so.
- A card header is a flex row 8 apart in which only the title shrinks (to its longest word, `min-width:auto`) and wraps; the `.sp` takes what is left and the badge and tools keep their width, running past the card's edge in Small cards. The header row grows to the wrapped title (40). The overflowing tools must not widen the card's body, so the header is laid out in a child UI.
- egui gave a trailing space that did not fit a row of its own, so "Migration Overview" wrapped at "Migration"'s width became three lines. Text now wraps by CSS line breaking (`typography::css_breaks`, since `methods.md`): the space hangs, and the title wraps at its shrunk width (Edge at a 1010 page: "Migration Overview" gives up 2px, two lines, cards 393).
- egui sizes a `horizontal` row by `interact_size` (here 28 or more): the `.seg` came out 35 tall and pushed edit headers 3px down. The `.seg` row is now its buttons' 26.
- Reset layout says "Dashboard layout reset to default." in an info toast (`dashReset`); `Intent::Inform` replaces the placeholder intent.

### Approximations

- `table-layout:auto` column starts in Packages & Storage are within 0.2px.
- A shrunk caption item wraps at its flex width (never below its longest word), which reproduces Edge's breaks at 1152 and 672. egui's glyph advances differ from Edge's by fractions of a pixel, so a word ending within that fraction of the line's end could break differently.
- The data moves once per second of app time; after the window sleeps, the missed seconds run at once.
- The drop outline is a 2px dashed line with 6px dashes and gaps (3× the width, as for 1px borders) along the card's rounded corners; Edge's dash pattern for `outline:2px dashed` was not measured.
- The drag uses egui's pointer drag, not HTML drag and drop: no drag image follows the pointer, the target outline follows on the next frame, and over a gap between widgets no widget is outlined (Edge keeps the last one until the next `dragover`). Releasing over a gap moves nothing in both.

### Not Compared

- Customize mode while dragging (dimmed card, outline) and the tooltips on the grip, `.seg` buttons, and tools: checked by unit tests against the CSS values, not by screenshot. Customize mode itself was compared by screenshot, Light and Dark, at 1152 (`diff.ps1`: text antialiasing only).
- Hover and focus states of tiles and rows (`.rowbtn`) were checked in code against `shared.css`, not by screenshot.
- Device, package and job targets open their pages without the item selected until those pages land (marked PLACEHOLDER in the code). Recover opens Recovery on its job (2026-12-09, `recovery.md`).
