# Application Scanner (`Scanner.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-08: the `Main.dc.html` board on the Scan step (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'scan'"`), with `sims.scan` idle and done at 10, and `scanStale` true or false (`--replace "scanStale: false, pairing" "scanStale: true, pairing"`), Light and Dark, rendered by Edge, against the app at 1440×900 and 96 DPI. The app was driven there by `capture.ps1`: New Migration, the agent approval, Continue, Run diagnostics, Grant elevation, Continue; then Start scan and an 11.5 s wait (done), then Simulate source change (stale). The probe at a 1464px viewport gives the app's 1152px page, at 984 the 672px minimum. Screenshots compare the page area, 1152×760 from the top of the stepper. `diff.ps1 -Threshold 16` marks text antialiasing and icon strokes only (about 4 to 5% of the area). Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Match: idle Read-only badge at 943.72 (91.03×20, y 92), Start scan at 1042.75 (109.25×32). Done: the actions wrap under the subtitle, badge at 0,162, Simulate source change at 99.03 (195.38), Scan again at 302.41 (114.63); Simulate is disabled while stale. At 672 idle the actions are at y 174 | Match | Match |
| `.callout.warn` (stale) | Match: 208, 1152×120; title at 41,221, text at 245 (36 high), Re-validate snapshot at 41,287 | Match | Match |
| `.split` | Match: categories 816 wide at 0 and the aside 320 wide at 832, 16 apart, top-aligned. At a window of 1100 or less (`@media (max-width:1100px)`) one column, cards 16 apart: categories at 226 (860 high), Snapshot at 1102, the second aside card at 1345 | Match | Match |
| Scan categories card | Match: 860 high idle, 660 done; status badge at the header's end (Not scanned 88.84, Snapshot ready 106.22, Stale 44.78, Scanning info); thick bar at 17,211 (782×10), caption at 229; empty state at 253 (192 high, tile 40 at 388,293) | Match: bar neutral, ok when done, warn when stale | Match |
| Category rows | Match: 55 apart from 453 (`padding:9px 0`, 1px rule), tile 28 centered at +13, title and caption, count right-aligned in 64 at the end ("12,480"); tiles ok when found, warn for the two categories the change touched | Match | Match |
| Snapshot card | Match: 227 high; `.kv` with a 90px label column, rows at 224, 252, 280 (21 high: the inline badge sits 1 down on its line), 309, 337; ID in JetBrains Mono 12 | Match | Match |
| What the scan does not do | Match: 164 high at 403; lines at 454, 482 (wraps to 40), 530; check icons 14 at the top of their first line | Match | Match |
| `footer.foot` | Match: the gate's reason per state (`scanGate`), Continue to Items enabled once a current snapshot exists | Match | Match |

### Findings

- `.split` collapses on the window width (`@media`), not on the page's: the page reads `viewport_rect()`. Tests give the window the shell's 312px around the page, as the probes have.
- The scan is a run in the application layer like the diagnostics: `Workspace::start_scan`, `reset_scan`, `mark_source_changed`, `revalidate_scan`, and one category a second in `SimulatedWorkspace::advance`. Re-validating reads again from the seventh category (`revalidate` sets `n: 6`) and shows the "Re-validating snapshot SNAP-0412…" toast.
- Scan again keeps the staleness (`rescan` only resets the sim); a new source and New Migration clear both the scan and the staleness (`setSrc`, `newMigration`).
- A `<dd>` holding only a badge is 21px high in Edge, the badge 1px down on the text baseline.

### Deviations

- PLACEHOLDER: steps 15 and 16 (4 since `items.md`, 5 since `methods.md`, 6 since `deps.md`, 7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- Simulate source change is the mockup's simulation control and is kept as it is; the real scanner must detect source changes itself.

### Approximations

- `<b>` titles render in Inter Bold from egui; glyph edges differ from Edge's, as elsewhere.
- The callout's change list ("2 applications", Docker Desktop and Node.js versions) is fixed text, as in the mockup; only the device name comes from the workspace.

### Not Compared

- The running state by screenshot: the loader tile, "Scanning…", the info badge, the neutral bar, and the caption are covered by tests; it lasts a second per category.
- In the Edge screenshots the stepper's Diagnostics step is faded: the board opened straight onto Scan with `maxStep` 0. The app, driven through the steps, shows it done; the stepper is compared in `new-migration.md`.
