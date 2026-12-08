# Package Validation (`Validation.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Validate step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'validate'"`), with the fourteen items Select recommends picked and on their recommended methods. Two states: not run (`sims.val` idle), and done (`sims.val = { st: 'done', n: 8 }`, seeded after the `sims` loop).

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `transfer.md`, then Continue on Transfer (not run), and a click on Validate package with a 10 s wait (done).

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 4.8% of the pixels done in Light, 5.0% in Dark, and 3.2% not run in Light. What differs is text antialiasing (Edge draws ClearType fringes, egui grayscale), icon stroke edges (`components.md`), the package name's hyphens (below), and the seeded stepper. Stats, the bar, badges, tiles, the callout, the empty state and the rules match. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title and subtitle; Validate package (152.67, primary) before a run, Validate again (133.19) after, none while running | Match | Match |
| Stats (`.g4`, `minmax(170px,1fr)`) | Four 276 × 86 at 160 at 1152; three 213.33 × 74 and one 86 below at 672. Package: the name at 15/30, ellipsis. Result: the badge 6 below the label ("Not run", "Running" `b-info`, "Passed with warnings" `b-warn`, "Passed", "Failed"), the bar 8 below it, colored once done | Match | Match within 0.02 |
| Result callout | 1152 × 44 at 266 once done: `warn` "The package is intact…", `ok` or `err` by outcome | Match | Match |
| Checks card | Header with the Simulated badge; not run: the empty state (40px tile at 349) over the eight rows, each "Waiting" and Pending; done: 62px rows with the outcome tile and badge, the compatibility text wrapping at 672 | Match | Match |
| `footer.foot` | "Run package validation to continue." / "Validation is running…" (`stepGate`) | Match | Match |

### Findings

- **The workspace runs it.** `PackageValidation` (`sims.val`) runs one check a second, as diagnostics do. The checks are taken when the run starts from what it validates: the selected items, the needed dependencies skipped, and the chosen destination's free space against 1.35 times the items to migrate (Skip excluded). The package's own checks (manifest, hashes, encryption, plugins) pass in the simulation. New Migration forgets the run (it clears the selection).
- **Free space** reads "914.0 GB free on WORKSTATION-NEW. Needs about 246.1 GB including backups." in both, from the same selection.

### Deviations

- **A run goes stale when what it checked changes.** Any change to the selection, a method or a dependency decision resets it, and a run for another destination than the wizard's counts as not run, so the gate asks for it again. The mockup keeps "done" and recomputes the rows, which lets the step continue on checks of a different selection or destination.
- PLACEHOLDER: steps 11 to 16 stay marked empty states with Continue disabled ("This step is not built yet.").

### Open question

- **Q-011.** A failed check does not hold the step, as in the mockup's `stepGate`, although the result callout says "Fix the failed check before continuing." Holding it would change an approved screen, so the owner decides. Until then Final Confirmation must refuse to start a migration whose validation failed or is not current (hand-off).

### Approximations

- **The package name's hyphens are narrower.** Inter's `tnum` also gives `-` the figure width, so Edge draws "dev-workstation-2026-12" 195px wide, the app 186px. The app's tabular face (`assets/fonts/InterTabularFigures.ttf`) holds only digits and `, . :`. The fix is in that font and its build script, so it is a separate ROADMAP item (Tabular hyphen).

### Not Compared

- The running state in a screenshot (its rows and badges are tested: "Checking…", `b-info`, the passed count).
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`. The stepper is compared in `new-migration.md`.

### Hand-offs

- The engine replaces the simulated checks: it reads the manifest, verifies the chunk hashes and the encryption header, and measures the destination.
- Final Confirmation: refuse to start while `validate::current` is not done or has a failed check (`SPEC.md`: validate compatibility before restore).
