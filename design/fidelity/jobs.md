# Job Center (`Jobs.dc.html`, also in `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on Job Center (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'jobs', step: 'start'"`), with `jobsTab` set to `active`, `queue` or `history`. The empty states come from replacing job statuses (no queued job; no running or interrupted job). The details drawer is probed on the standalone `Jobs.dc.html` with `--replace "open: ''" "open: 'MX-2038'"` (and `'MX-2042'`), because the Main board cannot set the component's `open`; that probe's drawer starts at x 956 in a 1416 board, 48 left of the app's at 1004.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1`: the theme, Job Center in the sidebar, then the tab. Edge shots are cropped at the same 1152×560 from the page's top (`crop.ps1 -X 264 -Y 80`).

**Measurement.**
- The probe at 1464 gives the 1152px page and 984 the 672px minimum.
- `diff.ps1 -Threshold 16` marks 2.5% of the pixels on Active (16166 of 645120), 2.9% on Queue, 4.5% on History and 2.6% on Active in Dark. The masks show glyph outlines only, no displaced box (`components.md`).
- Unit tests in `src/ui/pages/jobs.rs` pin the probe's boxes within 0.1: at 1152 the three tabs, the empty states and the drawer for an interrupted and a queued job; at 672 the three tabs (header wrapped, table scrolling inside the card).

| Region | Edge | App | Result |
|---|---|---|---|
| Header | 54 high; subtitle 704.69 wide; Parallel jobs label 69.34, select 140 × 32, New Migration 136.42 | `page_header`, `form::select` | Match |
| Tabs | 87.97, 89.69, 93.47 wide, counts in `.cnt` | `form::tabs` | Match |
| History bar | Status select 199 wide, Newest first 141.67 × 28 at the right | `history_bar` | Match |
| Queue note | 44 high info callout, text 340.98 wide | `surface::callout` | Match |
| Table | Seven columns, Progress min 150, rows 57 / 77 / 2 lines; scrolls inside the card at 672 | `Table`, `ScrollArea::horizontal` | Match |
| Status | Badge with a 12px icon per status | `td_badge` | Match |
| Progress | 6px bar growing, percentage right-aligned in 34px | `progress` | Match |
| Actions | 32px icon buttons, 28px small buttons 5px lower, groups 3.65 apart, Start now with the move buttons joined; Start now's `title` | `actions`, `on_hover_text` | Match |
| Empty | 40/16 padding, 40px tile, bold title, `.t-sub` | `surface::empty` | Match |
| Drawer | 460 wide, 65 header, 10px bar, callout, kv, items 37 high, footer buttons | `overlay::drawer` | Match |

### Findings

- **The model grew.** `JobSummary` has `source`, `destination` and `started` (the mockup's `src`, `dst`, `started`), and `WorkspaceState` has `parallel_jobs` (default 2). Settings will reuse it. This also lets Verification name the followed job's own destination in its subtitle instead of the wizard's (`verify.md`): not done here, a follow-up.
- **Parallel limit.** Start now needs a free slot: `running_jobs()` counts running jobs only (a paused job frees its slot, as in the mockup). The select takes 1 to 3; the simulator refuses anything else.
- **Queue moves** swap a job with its neighbour among the queued jobs (the first job's Earlier and the last job's Later do nothing; the mockup shows both buttons on every row too).
- **Cancel asks first** (danger dialog; the body says whether the job ever ran). A queued job can now be cancelled (`cancel_job` accepted only running, paused, interrupted or failed jobs before).
- **Retry** restarts a failed job at its checkpoint and drops its earlier retries and verification, as Resume does. Like the mockup's `retry` it keeps the job's `reason`, so the drawer still shows the failure callout on the running job. A started or retried job runs to its end with the clock (`a_started_or_retried_job_runs_to_its_end`).
- **Start now's hover text** is the mockup's `title`: "Start this job now", or the parallel-limit reason while it is disabled.
- **Recover and Open Recovery** open Recovery on the job; Open progress opens Migration Progress on it (`OpenJob`).
- **Page state.** The tab outlives the page (`ui.jobsTab`); the filter, the order and the open drawer start over when the page is left (the component remounts).
- **`Table` widens past its container** when its columns cannot shrink, so a horizontal scroll area scrolls it (`.tw{overflow-x:auto}`).
- **Drawer items** come from `job_items`, which leaves out skipped items (Q-014).

### Gaps

- Mutants: 39 killed; a `Table` width option's mutant survived, so the option was removed.
- Dark is captured for Active only; Queue, History and the drawer are checked in Light.
- Screenshots do not cover the drawer or the empty states; their boxes are pinned in tests.
- Pause on a running restore and a retry on a new destination wait for the engine (ROADMAP items 12 and 16); everything here acts on the simulated workspace.
