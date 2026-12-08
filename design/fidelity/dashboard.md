# Dashboard (`Dashboard.dc.html`)

Compared 2026-12-08: the board with its own snapshot data (`scripts/fidelity/board_probe.py`, tick 0) rendered by Edge, Light and Dark, against the app at 1440×900 and 96 DPI (`capture.ps1`, Dark picked through the theme menu with `-Clicks`). The probe measured at a 1176px viewport gives the app's 1152px page; the screenshots compare the page area, 1152×820 from the top of `.page`. `diff.ps1 -Threshold 16` marks text antialiasing only: the worst tiles (device names, package figures) differ in glyph edges, not in position, size, or color. The two removed widgets (Active Job, Needs Attention) were measured with `--replace 'vis\":\"removed' 'vis\":\"shown'`. Unit tests in `src/ui/pages/dashboard/mod.rs` pin the probe's boxes on the fixture at tick 0.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Match: title 24/32 at 0,0; subtitle at 36; buttons at 770.67, 895.55, 1015.58 (within 0.05px) | Match | Match |
| `.dash` grid | Match: 12 columns 16 apart; rows at 74, 463, 853 (and 1263 with all widgets); rows as tall as their tallest widget | Match | Match |
| Container queries | Match: at most 980 halves small and medium widgets and widens large ones; at most 620 stacks all | n/a | Match (unit test at 900 and 600) |
| `.card-h` | Match: title at card + 41, 15 down; Live badge 17 from the right | Match | Match |
| Migration Overview | Match: tiles 126 wide at 17/153/289/425, wrapped caption, values at 174/158; stack at 251 | Match | Match |
| Connected Devices | Match: rows 53 high from 125; status column 72; buttons at 402 | Match | Match |
| Packages & Storage | Match: figures at 514/530; stack at 570 (segments within 0.05px); table header 36.5, rows 42 | Match | Column starts within 0.2px |
| Quick Actions | Match: 339.34 wide from 514, 38 apart; count at 1104,635 | Match | Match |
| Migration Activity | Match: items 50 apart from 904; button at 1202 | Match | Match |
| System Status | Match: values at 920/968/1036/1084, RAM wraps; sparklines 394×36 at 741; rule at 1116; agent row at 1129 | Match | Match |
| Active Job | Match: id row at 1314, title at 1346, bar at 1376, buttons at 1398 | Match | Match |
| Needs Attention | Match: rows 61 apart from 1314, `.ico` at 1324; buttons at the row end | Match | Match |

### Findings

- `.stack>i` are flex items with `flex-shrink:1`: when the segments fill the track, the 2px gaps come out of each segment in proportion to its width (Packages & Storage). `surface::stack` now does the same; Migration Overview's segments do not fill the track, so nothing shrinks there.
- The mockup writes the agent line ("Running · v0.9.2 · started on demand"), the 32 GB of RAM, the background tasks, and "GPU temperature: Unavailable" into the widget code. The app takes them from the workspace (`AgentSummary`, `Metrics::ram_total_gb`, `WorkspaceState::background_tasks`, `Metrics::gpu_temperature_c`), so a real agent can fill them later.
- `.top` does not clip: when the right-hand group does not fit beside the 120px search, it follows the search and runs past the window's edge, as in the browser. The shell's connection pill was missing (`main-shell.md`, Findings) and lands with this slice.
- A legend item is a `.row{gap:4px}` of the dot, the label, and the figure: `{{g.label}} {{g.n}}` makes two flex items, so the space between them collapses into the 4px gap. Drawing "Running 1" as one string drifted 0.6px per item.
- Completion toasts last 5 ticks and action toasts 4 (`ttl`); both count down before new ones arrive.

### Approximations

- `table-layout:auto` column starts in Packages & Storage are within 0.2px.
- The data moves once per second of app time; after the window sleeps, the missed seconds run at once.

### Not Compared

- Customize mode (sizes, order, drag, hide, remove, reset, the hidden-widget chips, the empty state): the next slice. Its button shows a "not built yet" tip.
- Hover and focus states of tiles and rows (`.rowbtn`) were checked in code against `shared.css`, not by screenshot.
- Device, package, job, and recovery targets open their pages without the item selected until those pages land (marked PLACEHOLDER in the code).
