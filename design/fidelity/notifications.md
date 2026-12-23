# Notifications (`Notifications.dc.html`)

Measured 2026-12-22 with `board_probe.py Notifications.dc.html 1176` (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/notifications.rs`, `*_matches_edge` and `the_list_matches_edge`.

| Region | Result |
|---|---|
| Header, filter chips, list rows, empty state | Matches (the last two chips are 0.1px off from accumulated text rounding) |
| Do not disturb callout | Matches |
| Details drawer | Matches |
| Narrow page (672): the list's filled and bordered boxes, by script (`README.md`) | Match. |
| Narrow page (672): other tabs, drawers and dialogs | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The filter chips stacked one per line, and so did each row's title and badges.
- Row icon buttons were 4px apart.
- The empty state sat 8px low.
- The drawer's head was 4px taller and ran 8px past its edge; its tile, key column, body text and footer button spacing differed.

Other changes:

- The priority badge reads "High priority", as the mockup's does, not "High".
- The words "Do not disturb" flip the switch.
- The row title, row icon buttons and drawer close button have accessible names; the title shows keyboard focus.
