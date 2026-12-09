# Conflict Resolution (`Conflicts.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Conflicts step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'conflicts'"`). The seed picks the fourteen items Select recommends, on their recommended methods, with the four dependencies approved (the app capture's state, as in `preview.md`). All seven conflicts show. The boxes the unit tests pin come from a seed with Visual Studio Code's conflict set to Overwrite (`conf: { c2: 'overwrite' }`), so a resolved card and the overwrite counts appear. The screenshots use no resolution. A copy of `Conflicts.dc.html` with each cell's text in a span gave the text widths.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `preview.md`, then Continue on Migration Preview.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page. At 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 3.8% of the pixels in Light and 3.9% in Dark. What differs is text antialiasing (Edge draws ClearType fringes, egui grayscale), icon stroke edges (`components.md`), and the seeded stepper. A side-by-side of the stats and the first table at 2× shows no other difference. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes at 1152 and 672.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title; subtitle with the destination in bold; Choose the safest option for unresolved (294.84, Shieldcheck 14) under the wrapped subtitle at 156 (174 at 672); disabled when none is unresolved | Match | Match within 0.01 |
| Stats (`.g4`, `minmax(150px,1fr)`) | Four 276 × 88 at 208 at 1152, four 156 at 226 at 672. Conflicts, Resolved ("N of M" with the bar 6 under it, `ok` once all are resolved), Overwrite choices, Backed up first ("0 (backup off)" when backups are off) | Match | Match |
| Conflict card | 1152 wide, 20 apart. Header: the 24px `.ico` (Alert `warn`, Checkc `ok` once resolved), the item's name, the state badge at the right. Body 14 apart: what exists (`.t-sub`), the table, the resolutions. Git's card 359 tall, Windows Terminal's 261 | Match | Match |
| Table (`border:1px`, collapsed) | 1118 × 161 for three rows: 37px header, 41px rows; the setting in JetBrains Mono 12 (`.t-mono`). Square corners (`components.md`) | Match | Match within 0.06 |
| Resolutions (`.g3{gap:10px}`, `minmax(260px,1fr)`) | `.opt` 366 × 80 three to a row at 1152; 554 × 64 for two; at 672 two to a row (314) and the third below. Label in bold, the risk badge at the right ("Safe" `ok`, "Replaces data" `warn`), the explanation in `.t-cap`. Picked: `.opt.on` | Match | Match within 0.02 |
| Empty state | "No conflicts for your selection" with the Checkc `ok` tile, in a card | Match | Tested (`conflicts_controls`) |
| `footer.foot` | "N conflicts still need a resolution." / "1 conflict still need a resolution." (`stepGate`, word for word); Continue to Confirm | Match | Match |

### Findings

- **The workspace holds the resolutions.** `Conflict` carries the mockup's `what`, rows and offered resolutions (`D.conflicts`), and the user's choice, which starts empty (`SPEC.md` §12: no silent overwrite). `Workspace::set_conflict` refuses a resolution the conflict does not offer. `resolve_safest` gives each unresolved conflict of the items to migrate the first of Merge, Keep both, and Keep destination it offers (`safeOrder`). A conflict that offers none of them stays unresolved (see Deviations). `reset_conflicts` runs on New Migration. Resolutions use the domain's `ConflictResolution`, re-exported by the workspace.
- **Only the items to migrate count.** As in the mockup (`selIds` is the active items), a conflict of an unselected or skipped item is not shown and not counted. Its resolution is kept, as `w.conf` keeps it.
- **Collapsed-border column widths.** Chrome shares the inside width plus half the frame on each side among the columns, and the first and last columns count that half border in their intrinsic widths. `Table::bordered` now does the same (`collapsed_widths`). Before, the columns differed from Edge by up to 0.44px.
- "1 conflict still need a resolution." is verbatim: the mockup does not inflect the verb.

### Deviations

- **Resolutions belong to a destination.** The mockup keeps `w.conf` when the destination changes. The app forgets the resolutions made for another destination, so after a change the conflicts show as unresolved again (`conflicts_destination`, from Final Confirmation). They describe what exists on one destination. Added to Q-013.
- **Choose the safest never overwrites.** The mockup falls back to a conflict's first option when none is safe (`|| c.opts[0]`), which could pick Overwrite on a conflict the user never looked at. The app leaves such a conflict unresolved, and the gate still counts it (`SPEC.md` §12: no silent overwrite). Every fixture conflict offers Keep destination, so nothing visible changes. Raised as Q-013.
- PLACEHOLDER: steps 15 and 16 stay marked empty states with Continue disabled ("This step is not built yet.").

### Not Compared

- A resolved card, the empty state, and backups off in a screenshot (their boxes and texts are tested).
- Cards below the 760px crop in a screenshot (their boxes are tested at 1152).
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`. The stepper is compared in `new-migration.md`.

### Hand-offs

- Closed by `confirm.md`: resolutions now hold only for the destination they were made for (`conflicts_destination`), and Final Confirmation refuses unresolved conflicts. When the engine supplies conflicts per destination, it must key them the same way.
- The engine detects conflicts on the destination and fills `what` and the rows. Restore applies each resolution (`src/migration/engine/restore.rs` already takes `ConflictResolution`).
- Final Confirmation refuses to start while a conflict of the items to migrate is unresolved, or while the validation is not done for this selection and destination or has a failed check (`start_blocker`, `confirm.md`).
