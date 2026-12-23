# Migration Progress (`Progress.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Progress step, following MX-2038 (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'progress'" --replace "focusJob: 'MX-2041'" "focusJob: 'MX-2038'"`). MX-2038 is interrupted at 61%: its figures, bar, items and log stand still, so a screenshot taken seconds apart still matches. Only the other job's "Running · 43%" moves.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1`: the theme, then the active-job pill (MX-2041), then MX-2038 under Other jobs.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page. At 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks 4.2% of the pixels in Light and 4.3% in Dark. What differs:
- text antialiasing: Edge draws ClearType fringes, egui grayscale;
- icon edges (`components.md`);
- the stepper: the Edge seed starts at `maxStep: 0`, so its completed steps are faded;
- the log's `✓` and `→`: see Deviations.

Side-by-sides at 2× of the left half of the header, the note and the job card's first row, and of the aside, in Light, show no other difference. The rest is compared by the diff mask only. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes at 1152 and 672.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | 55 high. Subtitle 19 high: the ID in `.t-mono` 12px deepens the 13/18 line by a pixel. Actions: the dashed Simulated badge, then Pause, Resume (primary), Simulate interruption and Cancel job (danger) as the status allows | Match | Match |
| Note | `.callout` in the status's tone with its 16px icon; the text, then 6 below a small primary button. 1152 × 78 at 161 (96 at 672, where the text wraps) | Match | Match |
| Job card | 1152 × 174 at 259 (226 at 672). Body `.col` 14 apart: the status badge (12px icon), the stage in `<b>` 13px 12 after it, the percentage 24px 600 tabular at the right; the 10px bar; four figures in `repeat(auto-fit,minmax(150px,1fr))` 16 apart (267.5 wide; three to a row at 672); Simulation speed's `.seg` stretched across its column; the no-estimate caption | Match | Match within 0.05 |
| `.split` | Items 816 and aside 320, 16 apart, at 1152; one column at 672 with the aside last | Match | Match |
| Items | 816 × 213 at 453. Header caption "2 of 3 done" at the right. Body padding-top 8; rows 51 apart: 10 padding, a 28px tile (15px icon) 12 from a column of the 20px name line (`<b>` 13px, the method and size 8 after it, "pct% · state" at the right) and 4 below it the 6px bar, then 10 and the 1px rule | Match | Match within 0.05 |
| Activity log | 320 × 248 at 453; the `.log` at its 180px limit, scrolling; lines wrap at 262 | Match | Match |
| Activity log, narrow page | As tall as its lines (`a_log_low_on_the_screen_keeps_its_height`) | Match | Fixed 2026-12-23: low on the screen it was squeezed to 64px and showed 4 of its 6 lines |
| Other jobs | 320 × 100 at 717. One 32px `.btn` per running, paused or interrupted job: the 8px dot (`info` running, `warn` otherwise), the ID in `.t-mono` 12/500 6 after it, and "Status · pct%" in `.t-cap` at 500 at the right. "No other active jobs." when there are none | Match | Match |

### Findings

- **The job model follows the mockup.** Each job keeps its items with their methods, its transfer, the seconds it has run and why it stopped (`ids`, `methods`, `transfer`, `elapsed`, `reason`). The fixtures copy the mockup's nine jobs.
- **Items share the job by weight.** Each item takes `20 + sqrt(size)` of the job (`weight`, `jobItems`). Its state follows the job's: Done at 100%, otherwise Running, Paused, Interrupted, Failed or Stopped while part done, Waiting before. MX-2041 at 43% has three items done and PostgreSQL at 53%.
- **A job ends as its items do.** The simulation computes the final status from each item's outcome (`outcome`, `jobFinalStatus`):
  - Skip changes nothing;
  - a guided install and the items the catalog marks (Python, Docker, PostgreSQL, Chrome) end with a warning;
  - Node.js fails on Reinstall;
  - the job fails when every item restored failed, and ends with warnings when any warned or failed.

  This closes the Final Confirmation hand-off. MX-2041 still ends "completed with warnings". The retry Results offers (`retried`) is built (`results.md`).
- **The page follows the focused job.** It shows `focusJob`: MX-2041 at first, MX-2044 once the wizard starts it, the one picked under Other jobs. The focused job runs at 2.2% a second, the others at 0.8%. At 4× (`speed`) both run four times faster; diagnostics, the scan and validation keep their pace, as in the mockup. Every second a job runs adds to its Elapsed.
- **Actions.** Pause and Resume, as on the Dashboard. Simulate interruption stops a running job with "Destination connection lost at N% (simulated)." and a warning toast. Cancel job asks first ("Cancel MX-2041?", the mockup's text, danger) and cancels a running or paused job at its checkpoint: its progress stays. Each is logged; interrupt and cancel as warnings.
- **The gate.** Continue to Verification waits with the mockup's five reasons:
  - nothing started from Final Confirmation;
  - the followed job running or paused;
  - interrupted;
  - cancelled.

  As in the mockup, it reads the followed job, and the note's Continue to Verification opens Verification whenever that job has finished.
- The throughput is simulated from the clock (`55 + (tick × 7) mod 48` MB/s) while the job runs, "—" otherwise. No completion estimate is shown.

### Deviations

- **Skipped items are not reported as restored.** The mockup weighs an item set to Skip like the others, shows "Restoring …" on it, and logs "✓ … restored and hashed.". That reports work that was never done (`CLAUDE.md`: never report partial success as full success). The app keeps it in the job, for Results to list as Skipped, but leaves it out of the items, their progress and the log. The capture has no skipped item. Q-014.
- **An interrupted migration blocks a new start.** `startJob` would replace an interrupted MX-2044 and drop the checkpoint Recovery resumes from. Final Confirmation refuses with "This migration was interrupted. Recover it from its checkpoint first." (`StartBlocker::NeedsRecovery`) while Recovery lists the job, that is once it wrote a checkpoint (`recovery.md`).
- **The active-job pill follows its job.** The mockup's pill only opens Migration Progress, which shows `focusJob`; when the user follows another job, the pill names one job and opens another. The app's pill follows the job it names, as the Dashboard's Active Job widget does in the mockup (Open progress: `focus`, then `go`). Both use `Intent::OpenJob`.
- **The log's `✓` and `→` are JetBrains Mono's.** The mockups load JetBrains Mono from Google Fonts, whose subsets lack U+2713 and U+2192, so Edge draws them from a fallback font, 2px wider. The app's bundled JetBrains Mono has both. Those lines start 2px further left.
- PLACEHOLDER: steps 15 and 16 stay marked empty states with Continue disabled ("This step is not built yet.").

### Not Compared

- The running, paused, finished and cancelled states in a screenshot: their figures move with time. Their texts, actions and gate are tested at fixed ticks (`progress_texts_follow_the_job`, `progress_actions_follow_the_job`, `progress_gate_follows_the_job`).
- The Cancel dialog in a screenshot. Its title, text and buttons are tested (`a_job_is_cancelled_only_from_the_dialog`).
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`. The stepper is compared in `new-migration.md`.

### Hand-offs

- Results follows the focused job and its items' outcomes (`job_results`), with the retry (`retried`). Verification and Results are built (`verify.md`, `results.md`).
- The engine reports real item states and outcomes instead of `job_items` and `final_status`, which simulate them.
