# Dependencies (`Deps.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Dependencies step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'deps'"`). The fourteen items Select recommended picks are seeded, with Windows Subsystem for Linux 2 skipped and the Build Tools approved (`--replace "sel: {}, methods: {}, depDec: {}" "sel: { … }, methods: { … }, depDec: { wsl2: 'skip', vsbuild: 'approve' }"`), in two states:
- every item on its recommended method: screenshots, Light and Dark;
- no method chosen (`methods: {}`): probe boxes at 1464 and 984. Nothing is set to Skip, so the same six dependencies are needed.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `methods.md`, then Apply recommended, Continue, Skip on Windows Subsystem for Linux 2, and Install on destination on the Build Tools.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots are taken at 1440 (a full-page shot has no scrollbar, so the page is 1152) and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks text antialiasing only (Edge draws ClearType fringes, egui grayscale), 5.1% of the pixels in each theme: borders, tiles, badges, the segmented decisions, and backgrounds do not differ. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | "Runtimes and Windows features your selected items need on **WORKSTATION-NEW**. …"; Approve all required (171.41) at the right at 1152, under the subtitle at 174 at 672; disabled when nothing waits for a decision | Match | Match |
| `.g4` | Four `.stat` 74 high at 160 (226 at 672), 16 apart: Detected, Already present, Need a decision, Approved to install | Match | Match |
| `.card` per dependency | 12 apart from 254 (320 at 672); 92 high, 110 with the skip warning, 108 at 672 for winget's two-line "Needed by" | Match | Match |
| Card row | `.ico` 32 (err, ok, or warn tone with x-circle, check-circle, or alert); 14 gap; name 14/20 bold with the state badge 8 after it; info 13/18; "Needed by: …" 12/16; "If skipped, these items may fail or run with limits: …" in `warn` when skipped | Match | Match |
| Decision | `.seg` 191.38 × 32 at the right: Install on destination, Skip; the chosen one raised | Match | Match |
| Present | "No action needed" with a 13px check, 4 apart, top right | Match | Match |
| Empty state | No dependencies detected: "The selected items do not need extra runtimes. You can continue." | Match | Match (by test) |
| `footer.foot` | "N dependencies need your decision." ("1 dependency needs …") while any needed one is undecided (`stepGate`) | Match | Match |

### Findings

- **Dependencies and decisions live in the application layer** (ADR 0001): `WorkspaceState.dependencies` (the mockup's `D.deps` as fixtures), `needed_dependencies`, `pending_dependencies`, `Workspace::set_dependency`, `approve_dependencies` and `reset_dependencies`.
  - Only the items being migrated count: selected and not set to Skip (`active` in the mockup). Skipping PostgreSQL drops PostGIS; OpenSSH appears only for SSH keys, which the recommendation skips.
  - "Needed by" lists the items in the dependency's own order, not the catalog's: winget reads "… Rust toolchain (rustup), Docker Desktop, Python 3.12 + virtualenvs". The first app capture used catalog order; the screenshot diff caught it.
  - A dependency the destination has takes no decision; one it lacks is never installed without one. New Migration clears the decisions. As in the mockup, a decision outlives a deselected item: it applies again if the item comes back.
- **`form::seg_width`** sizes a segmented control before it is drawn, so the decision sits at the right of a left-to-right row (an egui `horizontal` inside a right-to-left layout reverses its buttons).

### Deviations

- PLACEHOLDER: steps 15 and 16 (7 since `package.md`, 8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- The mockup names each decision group (`role="group" aria-label="Decision for {{d.name}}"`); `form::seg` sets no group name, so a screen reader hears the same "Install on destination" and "Skip" on every card without the dependency's name.

### Approximations

- `<b>` and labels render in egui's Inter with grayscale antialiasing; Edge uses ClearType. Glyph edges differ, positions do not.
- `flex-wrap:wrap` is not reproduced: the text column keeps at least 386px on the 672px page, above its 240px minimum, so the row never wraps in a window the app allows.

### Not Compared

- The PostGIS card below the 760px crop by screenshot: its boxes are pinned by `deps_match_edge_at_1152` and `deps_match_edge_at_672`.
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`, so Diagnostics to Methods render dimmed there, while the app reached the step through them. The stepper is compared in `new-migration.md`.

### Hand-offs

- The fixtures supply each dependency's destination state. Real states need the destination's inventory (item 8 Destination status, blocked on Q-003), and real requirements need application-specific strategies (item 8 Detection, Deferred). When the engine backs this step, the empty state must not claim "No dependencies detected" for items whose requirements were not detected.
