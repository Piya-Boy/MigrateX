# Backup Configuration (`BackupCfg.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Backup step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'backup'"`), with the fourteen items Select recommended picks seeded on their recommended methods (`--replace "sel: {}, methods: {}, depDec: {}" "sel: { … }, methods: { … }, depDec: {}"`). The backup settings are the defaults (`freshW().backup`).

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `package.md`, then Generate, a wait for its toast to close, and Continue.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 4.2% of the pixels in Light and 4.4% in Dark: text antialiasing (Edge draws ClearType fringes, egui grayscale), icon stroke edges (`components.md`), and the seeded stepper below. Switches, option borders, tiles, the callout, and the select match. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title and subtitle, no actions; at 672 the subtitle wraps to two lines and nothing follows it | Match | Match |
| Source callout | `.callout.ok` 1152 × 44 at 160 with the shield-check icon; "The source is never modified." bold | Match | Match |
| `.split` | 816 + 320 at 224; one column at a window of 1100 or less, the estimate last (947 at 672) | Match | Match |
| Backup policy | 816 × 181: two rows, the bold title (13/20) and its `.t-sub` note 2 below, the 36 × 20 switch at the top right, 12 between; `.hr` 16 above and below; the notes wrap at 672 (card 217) | Match | Match |
| Backups-off callout | `.callout.warn` after the rows, 16 below, while backups are off | Match | Match (state test) |
| Backup location | 816 × 276 at 421: three `.opt`, 782 × 64, 8 apart; 32px neutral tile, name and path, free space (`.t-cap`) at the right, top-aligned | Match | Match within 0.05 |
| Retention | 816 × 164 at 713: field 280 wide, the select at 790, the help on two lines at 828 | Match | Match |
| Backup estimate | 320 × 226: `.kv` with 110px labels, rows 28 apart from 288; "est." on the value's baseline at 1016.06 | Match | Match within 0.5 |
| `footer.foot` | No gate (`stepGate` has no Backup case): Continue to Transfer is enabled | Match | Match (`backup_can_be_continued`) |

### Findings

- **A header without actions is `page_title`.** `BackupCfg`'s `.ph` has no `.ph-a`, so nothing wraps under a wrapped subtitle; `page_header` with an empty closure added a 16px line for its (empty) actions. `page_title` draws the title block alone (Backup and Package Configuration). `page_header` keeps the wrap, which Edge also gives a `.ph-a` that is present but empty (Validation and Verification can render one empty). Backup at 672 is the first page to show it (`backup_matches_edge_at_672`).
- **Turning backups off asks first** (`toggleOverwrite`): "Turn off backups?" with a danger "Turn off backups"; only that turns them off. Turning them on, the restore point, the place, and the retention apply at once.
- **Conflicts come from the workspace.** `WorkspaceState.conflicts` holds `D.conflicts` (id and item) with the mockup's backup estimate per conflict (`docs` 4200 MB, `projects` 1800 MB, the rest 40 MB); `active_conflicts` keeps those of the items to migrate, as the mockup's `selIds` does. The seeded selection has all seven: "7 items may overwrite", 6.1 GB.
- **The places come from the devices.** The destination is the wizard's; the SSD and the network drive are the first storage devices of those kinds (the mockup looks up `d6` and `d5`). Free space is the first disk's.
- **`form::switch` takes its `aria-label`** and is announced as a switch, checked when on (`backup_switches_are_announced`).

### Deviations

- PLACEHOLDER: steps 15 and 16 (9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").

### Approximations

- The estimate card is not sticky (`position:sticky;top:0`), as on Package Configuration.
- With backups off, the size reads "None est.", as the mockup's markup puts the caption after any value.
- The settings stay in the page's state until the engine takes them; nothing is written to the destination from this step.

### Not Compared

- The Turn off backups dialog against Edge's: it uses the shell's modal, compared in `main-shell.md`.
- The select's open list: compared in `components.md`.
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`, so Diagnostics to Package render dimmed there, while the app reached the step through them. The stepper is compared in `new-migration.md`.

### Hand-offs

- The engine takes `MigrationPage.backup` when the job is confirmed; with backups off, Conflict Resolution's "Overwrite with source" must say it cannot be undone.
- Real free space and the NAS share path come from the device registry when it reports disks; the share path is the mockup's `\\<name>\migratex`.
- Expired backups must be listed for review before deletion (the Retention help), never removed silently.
