# Device Discovery (`Discovery.dc.html`)

Measured 2026-12-22 with `board_probe.py Discovery.dc.html 1176`, one `sims.disc` state per probe (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/discovery.rs`, `discovery_states_match_edge` and `the_pair_dialog_matches_edge`.

| Region | Result |
|---|---|
| Idle, scanning, finished, all handled | Matches |
| Pair dialog, measured from its own corner | Matches |
| Narrow page (672): after a scan, by script (`README.md`) | Match |
| Narrow page (672): before a scan and while it runs | Not measured |
| Narrow page (672): the pair dialog | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |
| "Allow this PC to be found" switch | Not in the mockup (Q-021, approved 2026-12-22): at the right of the status card's title row, so no measured box moves |
| Incoming pairing request dialog | Not in the mockup: the pair dialog's form, shown by the shell on any page (Q-021) |
| Known-address caption | Not in the mockup: shown only when a found host's address is a stored device's |
| Pair dialog | Drawn by the shell from the workspace's request, so it stays when the page is left |

Fixed by this measurement:

- The pairing code was drawn at the left of its box, not centered.
- The pair code box was 7px short.
- The status card's and found cards' title rows were 32px, not 36.
- The action rows were 32px high, not 28.
- Cards in one row did not stretch to the tallest.
- The "all handled" callout sat 20px high: the mockup's empty grid keeps its gap.
- The address was 13px, not `.t-mono`'s 12px.
