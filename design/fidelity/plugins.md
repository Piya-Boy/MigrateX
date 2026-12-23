# Plugin Manager (`Plugins.dc.html`)

Measured 2026-12-22 with `board_probe.py Plugins.dc.html 1176` (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/plugins.rs`, `*_match_edge` / `*_matches_edge`.

| Region | Result |
|---|---|
| Header, tabs, toolbar, card grid (both tabs), empty state | Matches |
| Details drawer, verified and unverified plugin | Matches |
| Narrow page (672): the Installed cards' filled and bordered boxes, by script (`README.md`) | Match. |
| Narrow page (672): the Available tab, by script (`README.md`) | Matches |
| Narrow page (672): drawers and dialogs | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The updates badge sat under the search instead of beside it.
- A row's cards had unequal heights, and the card head was centered instead of top-aligned.
- The drawer was 460 wide, not 480; Uninstall sat beside the other footer buttons; its description, headings, permission boxes, limit labels and history rows differed.
- The empty state sat 19px high.

Behaviour, found on the way:

- The version history showed oldest first; it now shows newest first.
- An update left the new version out of the history and listed the old one twice. The history now holds every installed version, and a rollback leaves it as it is, as the mockup does.
- A permission box toggles from anywhere in it, as the mockup's `<label>`.
- The enable switch, permission checkbox and drawer close button have accessible names; the card's title shows keyboard focus.

- 2026-12-22, 672px page: a card's caption longer than its column (`Community · harbor-labs · v0.3.0-beta`) ran on one line, past the switch's column; Edge wraps it in 206px and the card's rows move down. Fixed; test `a_long_publisher_line_wraps_at_672`.
