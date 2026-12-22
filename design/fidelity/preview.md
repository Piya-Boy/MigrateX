# Migration Preview (`Preview.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Preview step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'preview'"`). The seed picks the fourteen items Select recommends, on their recommended methods. Two dependency seeds were used:

- **Skip seed** (`depDec: { wsl2: 'skip', vsbuild: 'approve', vcredist: 'approve', pgext: 'approve' }`): 17 changes and "No restart is planned.". All boxes the unit tests pin come from this seed, closed and with rows open.
- **Approve seed** (`wsl2: 'approve'` as well): 18 changes and the restart line. The app capture's Approve all required gives this state. The screenshots use it, and `preview_restart_matches_edge` pins its bottom cards and tiles. At 672 the restart line wraps once more, so the cards are 272 tall.

The open rows were probed with `open: { vscode: true, pg: true }` seeded in a copy of `Preview.dc.html`. A `width:max-content` and a `width:min-content` copy gave the cells' intrinsic widths.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `validate.md`, then Validate package (done) and Continue.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page. At 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 5.2% of the pixels in Light and 5.3% in Dark. In the Light mask, every 20px band of plain background between the text rows has 0 differing pixels. The stepper band differs mostly because of the seed (completed steps). The rest is text antialiasing (Edge draws ClearType fringes, egui grayscale) and icon stroke edges (`components.md`). Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture at 1152 and 672, closed and with two rows open.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title; subtitle with the destination in bold; the `b-ok` "Source unchanged" badge (Shieldcheck 12) at the right at 1152 (1011.67, 140.33 wide), under the subtitle at 174 at 672 | Match | Match within 0.05 |
| Stats (`.g4`, `minmax(170px,1fr)`) | Four 276 × 74 at 160 at 1152; three 213.33 and one below at 304 at 672. Items to restore, Data to write, Installs / reinstalls, Destination changes | Match | Match within 0.02 |
| Toolbar | The 260 × 32 filter at 254 (398 at 672); the All, High, Medium and Low chips 8 after it, 6 apart, the count in `faint` with no margin | Match | Match within 0.05 |
| Table card | 1152 wide at 306 (450 at 672). Chevron (14 in a 24 box), Item (name 13/600 over the size), Method, Change on destination (`text2`), Risk badge, Conflicts ("N to resolve" or "None"). 57px rows; the names and methods wrap in the narrower columns at 672 | Match | Match within 0.05 |
| Open row (`.hl`) | `surface2`; ChevD; under the size "Steps on the destination", the numbered steps 24 apart (number in an 18px column that shrinks beside a step that wraps, 16.64 beside the first Dump step), the note 4 below. Visual Studio Code's row 219 tall, PostgreSQL's 239. The Item column widens to 461.09 at 1152 | Match | Match within 0.05 |
| Empty state | "No planned actions match the filter" and Clear filters, inside the card under the header | Match | Tested (`preview_controls`) |
| Bottom cards (`.g2`, `minmax(320px,1fr)`) | Two 568 × 204 at 1162 at 1152; 328 × 264 at 1542 at 672, 272 with the restart line. Effects: the 24px tone tiles with restart, backups, credentials, and guided items. Not migrated: unsupported items and unselected items | Match | Match |
| `footer.foot` | Continue to Conflicts; no gate | Match | Match |

### Findings

- **The application layer computes the summary.** `preview_summary` counts these values. Items and data cover the selected items except Skip. Installs count Reinstall. Changes add the needed dependencies decided Install. Restart follows WSL 2 decided Install. Guided follows any selected Guided item. Unselected counts the scanned items that are neither selected nor unsupported. `conflict_count` gives the conflicts an item still has to resolve. `Method::change` and `Method::steps` give the mockup's change text and steps. `CatalogItem.risk` gives the risk (`risk_of`: Secrets are High; the data folders, the projects, PostgreSQL and Docker are Medium).
- **The filter matches names only**, after trimming, case ignored, as the mockup's `r.name.toLowerCase().includes(q)`. The risk chips count the selected items, whatever the filter.
- **The step cell wraps at the column's width** (`flex-shrink:1`). A step's number keeps its 18px column unless the step's one-line width overflows. The number then shrinks in proportion, but never below its figures. Each line wraps at the cell's width, taken once, so a wide line does not widen the lines after it.
- **"1 scanned items you did not select stay out of the package."** is verbatim: the mockup does not inflect the plural.
- The capture's Approve all required approves WSL 2 as well, so the app shows 18 changes and the restart line. The screenshots' Edge seed (the approve seed) does the same.

### Deviations

- **Backups off.** Backup Configuration can turn backups of overwritten files off (`page.backup.overwrite`). The Effects card then reads "Overwritten destination files are not backed up: backups are off (see Backup Configuration)." with an Alert `warn` tile. The mockup always promises a backup. Keeping its line would promise a backup that will not be made. Raised as Q-012.
- PLACEHOLDER: steps 15 and 16 (12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").

### Open question

- **Q-012.** Is the backups-off line wording acceptable, or should Preview link back to Backup Configuration? Non-blocking: the step shows the true state either way.

### Not Compared

- The open rows and the empty state in a screenshot (their boxes and texts are tested against the probe).
- The bottom cards and table rows 8 to 14 in a screenshot: they are below the 760px crop. Their boxes are tested against the probe for both seeds.
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`. The stepper is compared in `new-migration.md`.

### Hand-offs

- The engine replaces the simulated plan: the steps on the destination come from the method's real plan, and the risk from its analysis.
- Final Confirmation: refuse to start while `validate::current` is not done or has a failed check (from `validate.md`).

Deviation (2026-12-22, Q-022): the data figure leaves out items installed by hand, which write nothing, so the sample data shows 173.0 GB where the mockup shows 182.3 GB.
