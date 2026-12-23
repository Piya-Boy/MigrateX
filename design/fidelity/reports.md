# Reports (`Reports.dc.html`)

Measured 2026-12-22 with `board_probe.py Reports.dc.html 1176`, one `tab:` per probe, the mockup's focused job MX-2039 (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/reports.rs`, `reports_tabs_match_edge`.

| Region | Result |
|---|---|
| Seven tabs, "No entries match", verification not run | Matches |
| Header | Job select 362.56 wide against 362.0, so Export sits 0.54px right |
| Narrow page (672): the Summary tab's filled and bordered boxes, by script (`README.md`) | Match. The Job select stays 0.56px wider and the tiles' dots are drawn as circles, not compared. |
| Narrow page (672): Inventory, Packages and Export tabs, by script (`README.md`) | Match but for the Job select, 0.56px wider, and Export beside it, as at 1152 |
| Narrow page (672): Items, Verification and Audit log tabs, their cards, badges, row tiles and search (`narrow_reports_tabs_match_edge`, `board_probe.py` at 696, 2026-12-23) | Match. Text positions were not compared. |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The Job select sat 6px low and Export 3px low.
- The job card's key column was 110px, not 160px.
- Size cells were not tabular figures and read muted, which also shifted the other columns.
- Verification rows were 2px taller than the mockup's, and their rule was drawn on a pixel edge.
- The audit card padded 16px at the top, not 12px; "No entries match" was in the wrong grey and 2px short.
- The Export column ran the full page width instead of 560px, its include rows were 2px apart too far, and their words did not tick the box.

Accessibility, found on the way: the Job and Format selects, the audit search and the `.chk` checkboxes had no accessible name.

`board_probe.py` stopped its output at the first Thai text on a Windows console, which had cut the Inventory probe short; it now writes UTF-8.
