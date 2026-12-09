# Verification (`Verification.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on Verification (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'verify'"`). The seed follows MX-2041, which is running, so Verify destination is disabled under a warning. Other states come from more replacements:
- MX-2039 verified: `focusJob: 'MX-2039'` and `sims[k] = …` set to `{ st: 'done', n: 4 }` for `verify`;
- running, all four results in: `{ st: 'running', n: 0 }` and `verify: 999` in `total`; the probe is taken after the sim has passed the last item, so a half-way state has no probe;
- failures: MX-2040 with `ids: ['docs', 'node', 'git']` and `methods: { docs: 'skip', node: 'reinstall', git: 'guided' }` (Skipped, Failed, Unverified);
- the screenshots: MX-2041 as `status: 'warning', pct: 100`, idle and done (`n: 5`).

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1`:
1. the theme;
2. the active-job pill (MX-2041);
3. simulation speed 4×, then 14 seconds, until the job finishes with warnings;
4. the note's Continue to Verification;
5. Verify destination, then 7 seconds.

**Measurement.**
- The probe at 1464 gives the 1152px page, 1062 the 750px page and 984 the 672px minimum.
- Screenshots are taken at 1440 and compare the page area under the stepper (1152×640; the board's stepper shows steps not reached, the app's shows them done).
- `diff.ps1 -Threshold 16` marks 1.8% of the pixels idle, 4.8% done in Light and 5.0% in Dark: text antialiasing (Edge ClearType, egui grayscale) and icon edges (`components.md`). The masks show only glyph outlines.

Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes:
- at 1152: idle, done, running, and the failures state;
- at 750 (the caption wraps under the chips) and 672 (the bar and caption wrap), with the table's column widths.

| Region | Edge | App | Result |
|---|---|---|---|
| Header | `.ph` 54 high, `.t-sub` 669.34 wide; button 155.39 (Verify destination) or 120.36 wide (Verify again) | Same | Match |
| Warning | 44 high, "Job {id} is {status}. Verification needs a finished job." | Same | Match |
| Stats | Four `minmax(150px,1fr)` cells 74 high, 16 apart | `surface::auto_fit` | Match (276 at 1152, 175.5 at 750, 156 at 672) |
| Toolbar | Flex wrap, gap 8: chips (6 apart, count in `.faint`), spacer, 180px bar, caption. Wraps at 750 (caption alone) and 672 (bar and caption) | `toolbar` flows the four items as flex does | Match |
| Table | `.tbl` in a card: columns by auto layout, Detail `max-width:380px`; rows 57, 57, 61, 56.5 high | `Table` with the Detail column capped | Match |
| Result badges | 73.86, 157.45, 78.80, 66.14, 91.48 wide | `td_badge` | Match |
| Empty | 176 high card, 40px tile | `surface::empty` | Match |
| Outcome callout | Error, warning or success, 44 high | Same | Match |

### Findings

- **Verification belongs to the job it ran on** (`JobRun`, shared with Recovery's checkpoint validation). The mockup keeps one run: follow another job after verifying MX-2039 and the page still shows Done with the new job's results. The app shows that job as not verified. Starting a job over, resuming it, or cancelling it (Discard partial data on a failed job) drops its run; another job's run stays.
- **Only a finished job is verified**: completed, with warnings, or failed (`is_finished`). `verify_job` refuses the others, as the button's `cannot` does.
- **Results come from `job_results`**, the same outcomes that end a job (`item_outcome`): Skip, Guided (a warning), Node.js reinstall (fails), and the four catalog items that warn. They moved from the simulator to `workspace.rs` so Results can reuse them. A skipped item is listed as Skipped (the mockup lists it here too; Progress leaves it out, Q-014).
- **Guided items are Unverified** whatever they reported, and count as warnings: "Verified with warnings. Unverified items need a manual check on the destination." Skipped items count with Unverified in the fourth stat.
- **"2 item failed verification."** keeps the mockup's wording, which does not pluralize.
- **The destination in the subtitle** is the wizard's destination (`dstDev`), as in the mockup, not the followed job's: following MX-2041 (sent to STUDIO-PC) it reads WORKSTATION-NEW. `JobSummary` has no destination; naming the job's own needs a model change (ROADMAP follow-up).
- **The filter starts over** each time the step is shown, as the mockup's component remounts.
- **Continue** waits for the run on the followed job (`stepGate('verify')`: "Run verification to see results.") and opens Results.

### Not compared

- A half-way run (some results in): the Edge sim passes the last item before the probe is taken. The app's reveal, caption and bar are pinned by tests against the mockup's formulas (`shown`, `pct`, `progress`).
- "No rows for this filter": the probe cannot set the filter (`this.state` is in the component file). It uses the same `empty_bare` as Preview's empty state, which is compared there.
- Light and Dark were compared by screenshot in the done state; the idle state in Light only.

### Hand-offs

- Results retries an item (`retried`): a retried item turns Succeeded, and `job_results` and Verification must follow it.
