# Migration Results (`Results.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on Results (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'results'"`). Other states come from more replacements:
- MX-2039 (completed with warnings): `focusJob: 'MX-2039'`; also at 984 for the 672px page;
- a skipped, a failed and a guided item: MX-2040 with `ids: ['docs', 'node', 'git']` and `methods: { docs: 'skip', node: 'reinstall', git: 'guided' }`;
- after Retry: the same with `retried: { node: true }`;
- the callout for MX-2035 (cancelled), MX-2036 (failed) and MX-2042 (queued): `focusJob` only.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1`: the theme, the active-job pill, simulation speed 4×, 14 seconds, the note's Continue to Verification, Verify destination, 9 seconds, Continue to Results. It follows MX-2041, which ends with warnings.

**Measurement.** The probe at 1464 gives the 1152px page and 984 the 672px minimum. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes within 0.05:
- at 1152: MX-2039 (header, callout, five stats with their dots, items card, badges, both bottom cards, the three step buttons), the failed state (Retry button, row heights) and the retried state;
- at 672: the header buttons wrap, the bottom cards stay side by side at 328.

| Region | Edge | App | Result |
|---|---|---|---|
| Header | 55 high, `.t-sub` 564.38 wide; buttons 140.13, 145.81, 62.86 | Same | Match |
| Callout | 44 high; text per status | `overall` | Match (boxes); texts from the mockup's map |
| Stats | Five `minmax(150px,1fr)` cells 74 high, each led by an 8px dot 6 before the caption | `surface::stat_dot` | Match |
| Items table | Columns by auto layout, Detail `max-width:380px`; rows 57, 61 (two-line Detail) | `Table` | Match |
| Status badges | 94.64 Completed, 178.23 with warnings, 78.80 Failed, 66.14 Skipped | `td_badge` | Match |
| Retry | Small button with a 13px icon, 74.02 × 28, right-aligned in the last column | `Button::small` | Match |
| Not migrated | 24px error tile, bold name, note under it, gap 10 / 8 | `line` | Match |
| Next steps | Three full-width buttons with the content at the left (`justify-content:flex-start`), 8 apart, then a cap | `Button::align_start` | Match |

### Findings

- **Retry belongs to its job** (`WorkspaceState::retried`, keyed by job and item). The mockup keys it by item alone, so retrying Node.js on one job fixes it on every job. Resuming or cancelling the job drops its retries, since it runs its items again. (The mockup clears them on `startJob` and `newMigration`; a started job has a fresh id here, so there is nothing to clear.)
- **Retry feeds `job_results`**: a failed item that was retried reads Completed ("Succeeded on retry using the local package cache."), so Verification, the stats and the table follow it. The job's own status stays as it ended, as in the mockup (a Completed job with a failed item still shows the Completed callout).
- **Only a failed item retries** (`retry_item`). The seeded jobs have no failed item: Node.js with Reinstall is the one outcome that fails (`item_outcome`), and the wizard can select it. The simulator test and the app-shell test add it with `SimulatedWorkspace::with_failing_job`.
- **Copy summary** puts "{id} {title}: {ok} completed, {warn} with warnings, {fail} failed, {skip} skipped, {n} unsupported. (Simulated)" on the clipboard and toasts "Copied to clipboard.".
- **Roll back** asks first (danger dialog, the mockup's text) and only toasts "Rollback plan prepared (simulated). Review it in the Job Center."; nothing is rolled back, as in the mockup.
- **Unsupported** counts the whole catalog, not the job's items (`sup === 'none'` over every item), as in the mockup.
- **Finish** opens the Dashboard, Open in Reports opens Reports, Open Job Center opens Job Center, and Start another migration starts over (`NewMigration`).
- **The subtitle names the followed job's own title**, which carries its destination (Dev workstation to STUDIO-PC). Verification's subtitle names the wizard's destination (`verify.md`); this one does not.
- **Results has no footer or gate**: the last step, as in the mockup.

### Not compared

- The screenshot was looked at, not diffed against an Edge screenshot (no pixel-difference figure for this page). The geometry above is pinned by tests.
- Dark was not captured.
- The probe cannot press Retry, so the toast and the retried state come from `retried` set in the board's state.

### Hand-offs

- The subtitle of Verification still names the wizard's destination (`verify.md`).
- Rollback is a toast: a real rollback plan belongs to the engine.
