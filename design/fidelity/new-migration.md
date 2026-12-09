# New Migration (`NewMigration.dc.html`) and the wizard chrome (`Main.dc.html`)

Compared 2026-12-08: the `Main.dc.html` board on the migration page (`board_probe.py --replace "page: 'dashboard', step" "page: 'migration', step"`), Light and Dark (`--replace "theme: 'light'" "theme: 'dark'"`), rendered by Edge, against the app at 1440×900 and 96 DPI (`capture.ps1`, New Migration opened from the Dashboard, Light picked through the theme menu). The probe at a 1464px viewport gives the app's 1152px page; the `NewMigration.dc.html` board at 1176 and 696 gives the page alone at 1152 and at the 672px minimum. Screenshots compare the page area, 1152×760 from the top of the stepper. `diff.ps1 -Threshold 16` marks text antialiasing and icon strokes only. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.stepper` | Match: 66 high; groups 64 high, 6 apart, 289.89 wide first; `.st` 26 high at y 31; runs past the page and scrolls. On Diagnostics (`step: 'diagnostics'`): Devices done, `✓` in its `.n` at 17,36; Diagnostics current at 98.67 (110.98×26) | Match | Match |
| `.ph` | Match: title at 86 (stepper + 20); Discover devices at 999.56 (152.44×32). At 672 the subtitle wraps to 36 and the button drops to 174 | Match | Match |
| `.g2` device cards | Match: 568×262 at 0 and 584, y 160; badges at 459.97 (91.03) and 922.47 (212.53). At 672 one column, cards at 226 and 504 (16 apart, the grid's gap) | Match | Match |
| `.opt` | Match: 534 wide at 17, 84 high (102 offline), 8 apart; tile 32 at +15,+13; text at 76 on lines 224/246/266; status label at 499.83 | Match | Match |
| Route check | Match: card at 442 (1152×356); rows 59 apart from 493, tiles 28 at 17; badges end 17 from the right (Passed 57.86, Review 57.16); agent row at 729, button at 987.55 (147.45×28). At 672 the long rows wrap to 77 | Match | Match |
| `.callout.info` | Match: 818, 44 high; text at 41,831. At 672: 62 high | Match | Match |
| `footer.foot` | Match: 57 high along the content's bottom, full content width; Back at 0 (76.70×32), reason icon at 293.47 and text at 313.47 (326.31 wide), Save draft at 856.56 (89.19), Continue at 957.75 (194.25). At the 960 window (probe at 984, content 720) the reason wraps to two lines in a 255.86 box from 108.70, its icon at 88.70, and the footer is 65 high; the buttons keep their widths at 376.56 and 477.75 | Match | Match |

### Findings

- `:is(.mx,.page) button{color:inherit}` outranks `.st{color:var(--text3)}`: steps that are not current render their labels in `text`, as the nav does (`main-shell.md`). The stepper used `text3`.
- `.sg` groups are `flex:none`: past the page their labels keep their line. egui wrapped the last group's label into one letter per line and the stepper came out 126 high.
- Edge, run with hidden scrollbars, gives `overflow-x:auto` no scrollbar height. The theme's egui scrollbar floats over the groups and takes no room either.
- `nav()` raises `maxStep` to any step it shows, so reaching a step through the search or the sidebar unlocks it and those before it. The page does the same each frame (`MigrationPage::sync`).
- A step is locked past `maxStep`; its tip and accessible state say "Complete earlier steps first" and disabled. Done steps show `✓`.
- The footer's reason is centered in what the buttons leave; when Continue is blocked it starts with the 14px info icon.
- Text buttons now carry their label as an accessible name and report disabled (`Button`). `.opt` buttons are named for their device and report pressed (`aria-pressed`).
- The New Migration gate texts, the route checks, and the agent approval come from `choose_devices` in the application layer; the page and the footer only show them.

### Deviations

- The agent approval holds for the destination it was given for. The mockup keeps `w.agent` when the destination changes, so a new destination would start with the approval given for another PC. Picking another destination asks again (Q-009, non-blocking).
- PLACEHOLDER: steps 15 and 16 (2 since `diagnostics.md`, 3 since `scanner.md`, 4 since `items.md`, 5 since `methods.md`, 6 since `deps.md`, 7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) are marked empty states, and their Continue stays disabled with "This step is not built yet.", so no step is passed before the ones it depends on exist. Back, Save draft, and the stepper work.
- Discover devices opens the Devices page, still a placeholder, on its Discovery tab.

### Approximations

- `<b>` names render in Inter Bold from egui; glyph edges differ from Edge's, as elsewhere.
- Save draft only shows the mockup's toast: the wizard's choices live in memory for the session and are kept when the page is left.

### Not Compared

- The Approve dialog by screenshot: it is the modal compared in `components.md`; its texts and buttons are checked by a shell test.
- Hover and focus states of `.opt`, `.st`, and the footer buttons were checked in code against `shared.css`, not by screenshot.
- Done and locked steps by screenshot: their boxes and the check's position are pinned against the probe; the text color and the locked steps' .45 fade are checked by `done_and_current_steps_match_edge`.
- The footer at the 960 window by screenshot: its boxes are pinned against the probe.
