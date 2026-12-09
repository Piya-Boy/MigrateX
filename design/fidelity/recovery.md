# Recovery (`Recovery.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on Recovery (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'recovery'"`). The seed follows MX-2041, which is running, so the page shows the first recoverable job: MX-2038, interrupted at 61% with checkpoint cp-12. Other states come from more replacements:
- validation running: `sims[k] = …` set to `{ st: 'running', n: 2 }` for `rec`, and `rec: 999` in `total` so it stays running;
- validation done: `{ st: 'done', n: 5 }`;
- MX-2036 shown: `focusJob: 'MX-2036'`;
- the empty state: both statuses replaced by `cancelled`.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` with these clicks:
1. the theme;
2. the active-job pill (MX-2041);
3. MX-2038 under Other jobs;
4. the note's Open Recovery.

**Measurement.**
- The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum.
- Screenshots are taken at 1440 and compare the page area (1152×760).
- `diff.ps1 -Threshold 16` marks 3.9% of the pixels in Light and 4.0% in Dark: text antialiasing (Edge ClearType, egui grayscale) and icon edges (`components.md`).
- Side-by-sides at 3× of the chips and at 3× of the action buttons in Dark show the same glyphs, sizes and colors.
- The page is 831 high and the crop 760: the last rows of State at interruption are covered by unit tests only.
- The rest is compared by the diff mask only.

Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes in these states:
- at 1152: not validated, validating, valid, MX-2036, and the empty state;
- at 672: not validated, and four recoverable jobs (the chips wrap);
- at 805: four chips still fit on the caption's line;
- MX-2036 with a checkpoint at 10%, which is listed but has no timeline row.

| Region | Edge | App | Result |
|---|---|---|---|
| Header | `.ph` 54 high, `.t-sub` 763.22 wide; 36 high (two lines) at 672 | Same | Match |
| Recoverable jobs | 26px row: caption, 8px, chips 6px apart; chip = mono id (12px 500), 4px, label. When the chips do not fit beside the caption, `.chips` wraps under it, 8px below, and the chips wrap 6px apart | `badge::chip_id`; `chips` measures the one-line width and wraps with `wrap_row` | Match (175.72 and 145.80 wide; four chips at 672 and 805) |
| Callout | Warn, 64 high: bold `id · title`, 2px, reason + " Source data was not modified." | Same | Match |
| Checkpoint validation | Rows 59 apart (28px tile, title over text); footer 53 (button), 39 (verdict), 21 (empty while validating); card 416, 402, 384 | Same | Match |
| Validate button | `cp-{{cpN}}` is its own flex item: 6px after "cp-" | Label split with `BINDING` | Match (212.84 wide) |
| State at interruption | `padding-top:8px`, rows 45 apart (26px tile), caption right | Same | Match |
| Checkpoints | `.tl` every 20% up to `cp`, items 50 apart, the latest flagged | Same | Match |
| Choose an action | Three full-width 32px buttons 8 apart, then the hint (two lines once valid) | Same | Match |
| Empty state | Card 176 high, 40px tile in `ok` tones, centered title and text | Same | Match |
| 672 | The aside under the main column | Same | Match |

### Findings

- **The page shows a recoverable job.**
  - Recoverable means interrupted or failed with a checkpoint above 0 (`workspace::is_recoverable`).
  - The page shows the followed job if it is recoverable, otherwise the first one (`recovery_job`).
  - A chip shows another job and forgets the validation (`focus`, `resetSim('rec')`).
  - Dashboard's Recover opens the page on its job (`focus`, then `go`).
- **Validate checkpoint** runs the five checks, one a second (`sims.rec`), read-only. **Resume** unlocks once they pass:
  - the job runs again from its checkpoint (`pct = cp`) and is followed;
  - Migration Progress opens with "Resumed {id} from its validated checkpoint.";
  - as in the mockup, no activity entry is added.
- **Restart the interrupted item** only shows its simulated toast, as in the mockup.
- **Discard partial data and cancel** asks in a danger dialog with the mockup's title, text and button, then cancels the job (`jobAct(id, 'cancel')`). Interrupted and failed jobs can now be cancelled; completed, cancelled and queued jobs still cannot.
- `start_blocker` blocks a new start only for an interrupted wizard job that Recovery lists (`NeedsRecovery`).
  - Interrupted before its first checkpoint, the job is started over: there is nothing to resume from, and Recovery would not list it. As `startJob` does, the new run replaces the old record (MX-2044), as it already did for a finished one.
  - A failed wizard job does not block, as before.
  - Dashboard's "interrupted" row and Progress's Open Recovery still appear for such a job, as in the mockup, which filters on the status only. Recover then shows the first recoverable job, or the empty state; the user starts over from New Migration.
- A checkpoint off the 20% grid (5, 10 or 15%) is listed, with no timeline row and a button reading cp-1, cp-2 or cp-3, as the mockup's loop (`p += 20`) does.

### Deviations

- **A validation holds for the job it ran on.** The mockup keeps one `sims.rec` for every job. Only a chip resets it; Dashboard's Recover does not. So after validating MX-2038, Recover on another job showed that job as Valid with Resume unlocked, for a checkpoint nobody checked. The app keeps the job id with the validation (`CheckpointValidation`). Another job shows Not validated. `resume_from` refuses unless that job's checkpoint was validated and the job is still recoverable.

### Not Compared

- The Discard dialog in a screenshot. Its title, text and buttons are tested (`partial_data_is_discarded_only_from_the_dialog`).
- The validating, valid, MX-2036 and empty states in a screenshot: their boxes are pinned by `recovery_validation_matches_edge` and `recovery_states_match_edge`.
- Hover and focus rings.

### Hand-offs

- Verification and Results follow the focused job and its items' outcomes (`jobResults`), with the retry (`retried`).
- The engine validates real checkpoints and resumes real jobs (ROADMAP item 12 rows "Persistent queue state, checkpoint storage, crash recovery" and "Recovery events and resume", blocked on Q-003).
