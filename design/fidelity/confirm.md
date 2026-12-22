# Final Confirmation (`Confirm.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Confirm step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'confirm'"`). The seed matches the app capture's state:
- the fourteen items Select recommends, on their recommended methods;
- the four dependencies approved;
- LAN with SHA-256 verification;
- every conflict resolved as Choose the safest resolves them.

The screenshots use Visual Studio Code on Merge (`c2: 'merge'`), as the capture clicks only Choose the safest. The boxes the unit tests pin come from a seed with it on Overwrite, so "1 overwrite" shows. A second seed with the three statements ticked and the name typed (`ack: { a: true, b: true, c: true }, typed: 'WORKSTATION-NEW'`) gave the ready state. Its boxes match the first.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `conflicts.md`. It then clicks Choose the safest option for unresolved, then Continue on Conflict Resolution.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page. At 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 5.7% of the pixels in Light and 6.0% in Dark. What differs:
- text antialiasing: Edge draws ClearType fringes, egui grayscale;
- icon and checkbox edges (`components.md`);
- the stepper: the Edge seed starts at `maxStep: 0`, so its completed steps are faded.

A side-by-side of the route row and of Start at 2× shows no other difference. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes at 1152 and 672.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title; subtitle with the destination in bold; no actions | Match | Match |
| `.split` | Main 816 and aside 320, 16 apart, at 1152; one column at 672 with the aside last | Match | Match |
| What will happen | 816 × 363 at 160. Route row: the 32px `.ico` tiles with 16px Devices (neutral, then `warn`), the names in `<b>` 14px, ArrowR 16, all 12 apart. "Source is read-only" (`b-ok`) at the right. 14 below it, the `.kv` list (160px labels): Items, Data, Methods, Package, Transfer, Backups, Conflicts, Dependencies. Methods wraps to 40px | Match | Match within 0.04 |
| Your approval | 816 × 238 at 539 (274 at 672, where two statements wrap). Three `.chk` 12 apart (16px boxes at 591, 621, 651). The `.field` up to 380 wide: the label with the destination in bold, the input with its name as placeholder, the help ("Type the destination name exactly." / "Name matches.", `err` once something else is typed) | Match | Match |
| Aside | `.callout.warn` 320 × 116. Start migration 320 × 40 (14px label, 16px Play), disabled until ready. The reason in `.t-cap` 16 below | Match | Match |

### Findings

- **The `<b>` names render at 600.** The mockups load Inter only up to 600 (`components.md`). At 700 the names were 1.1px wider than Edge's.
- **A disabled primary button has no darker edge.** Its border is the fill's color, and Edge fades the whole button. The app drew the faded border over the faded fill, which left a darker 1px edge. A border the fill's color is no longer drawn (`Inline`). Compared on Final Confirmation's Start. Conflict Resolution's screenshots, re-taken after the change, still differ by 3.8% Light and 3.9% Dark, but their crop shows no primary or danger button.
- **The list follows the mockup's formulas.** Methods counts the items to migrate per method, in the order each method first appears. Conflicts counts the resolutions made for this destination. Dependencies counts the approved and skipped ones of those needed. "Package …, encrypted" holds: the package is always encrypted (`package.md`).
- **Start asks once more, then the workspace checks again.** Start opens "Start the migration?" (`Confirmation::StartMigration`) with the mockup's question. Its Start migration runs `Workspace::start_job`. That re-checks `start_blocker`, so nothing starts that the wizard would not allow:
  - nothing to migrate;
  - an item without a method;
  - a dependency without a decision;
  - no finished validation of this selection for this destination;
  - a failed check;
  - an unresolved conflict;
  - the migration already running, or interrupted (`progress.md`).

  A refusal changes nothing and shows an error toast with the reason. The shell also refuses when the statements are not ticked or the name does not match.
- **Starting.** `start_job` matches `startJob`:
  - MX-2044 goes first in the jobs list, replacing an earlier one with that id;
  - it runs from 0% and is the job the simulation follows (`focusJob`), at 2.2% a second;
  - "MX-2044 started: WORKSTATION-OLD to WORKSTATION-NEW." is logged;
  - one notification is added;
  - the toast reads "MX-2044 started (simulated). Source is read-only.".

  The wizard goes to Migration Progress.
- **Earlier steps lock.** Once started, the steps before Migration Progress are disabled with the title "Locked: the migration already started" (`lockedAfter`), and Back on Migration Progress is disabled (`noBack`). New Migration unlocks them. The stepper's `locked` flag is now separate from its done state, because a completed step can be locked.
- **Resolutions belong to a destination.** The workspace records the destination the conflict resolutions were made for (`conflicts_destination`). Resolutions do not count for another destination (`conflicts_for`), and choosing for another destination forgets them. This closes the Conflicts hand-off. With the fixtures every destination has the same conflicts.
- The ticks and the typed name stay while the user moves between steps (`w.ack`, `w.typed`). New Migration clears them.

### Deviations

- **A running migration cannot be started over.** `startJob` replaces MX-2044 whatever its state, so a second Start would throw away a running job's progress and checkpoints. The workspace refuses while the job the wizard started is running or paused (`StartBlocker::AlreadyRunning`), and Final Confirmation shows why with Start disabled. Once the job has ended, a new start replaces it, as in the mockup.
- **A reason the user cannot fix here comes first.** When `start_blocker` refuses, its reason replaces "Tick all three statements…", and Start stays disabled. The mockup reaches Confirm only through the footer gates and has no such state. On the capture path nothing refuses, so nothing visible changes.
- The callout keeps the mockup's "In this prototype every step is simulated…": it is true of this build. The dialog leaves out "(Simulated: no real changes happen.)", as Quit does.
- The aside is not sticky (`position:sticky;top:0`), as on Package Configuration. At 1152 the page scrolls 17px at most.
- PLACEHOLDER: steps 15 and 16 stay marked empty states with Continue disabled ("This step is not built yet.").

### Not Compared

- The ready state, the dialog and the help in `err` in a screenshot. Their boxes, texts and colors are tested (`confirm_start_waits_for_the_approval`, `the_migration_starts_only_from_the_dialog`).
- Backups off ("… with no backup.", "Off") in a screenshot. Tested.
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`. The stepper is compared in `new-migration.md`.

### Hand-offs

- Migration Progress follows MX-2044, and its final status comes from the items' outcomes (`jobFinalStatus`): done (`progress.md`).
- A route other than the stepper can still show an earlier step after the start. The job does not read the wizard's selection after it starts, so editing it does not change the running job. The engine must keep it that way: it works from what `start_job` received.
- The engine's `start_job` must take the plan it validated, not the wizard's state as it is when the job runs.

Deviation (2026-12-22, Q-022): the data figure leaves out items installed by hand, which write nothing, so the sample data shows 173.0 GB where the mockup shows 182.3 GB.
