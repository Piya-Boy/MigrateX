# Read-only Diagnostics (`Diagnostics.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-08: the `Main.dc.html` board on the Diagnostics step (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'diagnostics'"`), with `sims.diag` set to idle, blocked at 4, and done at 8 (`--replace "sims[k] = { st: 'idle', n: 0 }; });" ...`), Light and Dark, rendered by Edge, against the app at 1440×900 and 96 DPI. The app was driven there by `capture.ps1`: New Migration from the Dashboard, a scroll, Review and approve, Approve and start, Continue; then Run diagnostics and a 6.5 s wait (blocked), then Grant elevation and a 5 s wait (done). The probe at a 1464px viewport gives the app's 1152px page, at 984 the 672px minimum. Screenshots compare the page area, 1152×760 from the top of the stepper. `diff.ps1 -Threshold 16` marks text antialiasing and icon strokes only (about 3 to 5% of the area, all on glyphs; the Progress bar's pixels are equal). Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Match: title at 86, subtitle with the device in `<b>`. Idle: Read-only badge at 907.80 (91.03×20, y 92), Run diagnostics at 1006.83 (145.17×32). Blocked: the badge alone at 1060.97, y 86 (`align-items:flex-start`). Done: badge at 797.39, Run again at 896.42 (107.45), Copy summary at 1011.88 (140.13). At 672 the actions drop to y 156 under the subtitle | Match | Match |
| `.callout.warn` (blocked) | Match: 160, 1152×120; lock 16; Permission required at 41,173, the text at 197 (36 high), Grant elevation (UAC) at 41,239 (156.92×28). At 672: 138 high, button at 293 | Match | Match |
| `.g4` stats | Match: four 276×88 at 0, 292, 584, 876 (156 wide at 672); Progress bar at 889,229 (250×6), fill warn when blocked or done with a warning, ok when done without, neutral otherwise | Match | Match |
| Checks card | Match: idle at 268 (718 high), done 544 high; header 34 with Not run / Running… / Paused: permission required / Finished. No blocking issues. at the right | Match | Match |
| Empty state (idle) | Match: icon 40 at 556,351, title at 399, text at 427; the rows still listed under it | Match | Match |
| Rows | Match: 62 apart, `padding:11px 0`, tile 28 at 17, title and text 1 apart, badge at the end (Passed 57.86, Pending 63, Permission required 130.77, Warning 63.91, Note 43.34). At 672 the Warning and Note texts wrap and those rows are 80 high | Match | Match |
| `footer.foot` | Match: the gate's reason per state (`diagGate`), Continue to Scan enabled once done | Match | Match |

### Findings

- `.ph` aligns its two sides at the top: with only the 20px badge, the badge sits at the title's top (86), not centered on it. `page_header` now sizes the actions row by its tallest item and centers the items on it (`.ph-a{align-items:center}`); the Dashboard and New Migration headers did not change.
- The Progress bar's `margin-top:6px` comes after the stat's 2px gap; the stat is 88 high, not 86.
- The run belongs to the application layer: `Workspace::start_diagnostics`, `grant_elevation`, `reset_diagnostics`, and the one-check-a-second step in `SimulatedWorkspace::advance` (`sims.diag`). Without elevation the run pauses on the HKLM check (the fifth); the page only maps states to tiles and badges.
- A new source starts the diagnostics over (`setSrc`), and so does New Migration (`newMigration`). Picking the source already chosen keeps the run.
- Copy summary puts "Diagnostics for {device}: {passed} passed, {warnings} warning. Read-only run, simulated." on the clipboard and shows the "Copied to clipboard." toast.

### Deviations

- PLACEHOLDER: steps 15 and 16 (3 since `scanner.md`, 4 since `items.md`, 5 since `methods.md`, 6 since `deps.md`, 7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- Elevation lasts for the session, as in the mockup (`state.elevated`; neither `newMigration` nor `setSrc` clears it): after a grant, later runs and other sources no longer pause on HKLM. `SECURITY.md` §11 asks for just-in-time elevation that is not kept longer than needed, so the real adapter must not copy this; see the ROADMAP hand-off.
- The callout's text offers to "skip this check and review a partial inventory", but neither the mockup nor the app has a skip control; the text is kept verbatim. A later slice must not assume a skip action exists.
- Elevation is simulated, as in the mockup: Grant elevation sets a session flag and shows the "Elevation granted for this session (simulated UAC prompt)." toast; no UAC prompt runs and nothing on the device is read. The real adapter must ask for elevation just in time, for the HKLM read only (`SECURITY.md` §11).

### Approximations

- `<b>` and check titles render in Inter Bold from egui; glyph edges differ from Edge's, as elsewhere.

### Not Compared

- The standalone Device Diagnostics page (`devices/diagnostics`): its title and the `Device` select over the online devices; on a finished run the select and both buttons match at 1152 and 672 (`device_diagnostics_header_matches_edge`, 2026-12-23). Deviation: a shown device that is offline stays in the select, so it names what the page reads.
- The running state by screenshot: its row (loader tile, `b-info` Running, "Checking…") and the gate text are covered by tests; it lasts one second per check.
- Hover and focus of the header and callout buttons were checked in code against `shared.css`, not by screenshot.
