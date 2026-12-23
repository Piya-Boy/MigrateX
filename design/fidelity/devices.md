# Device Manager (`Devices.dc.html`)

Measured 2026-12-22 with `board_probe.py Devices.dc.html 1176` (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/devices.rs`, `devices_*_edge`.

| Region | Result |
|---|---|
| Header buttons, search, role chips, view switch | Matches |
| Table card, row tiles, Connection badge, row actions | Matches |
| Cards grid: four across, row heights, wrapped header and connection line, footers | Matches |
| Add device modal: 480x410 card, controls, callout | Matches |
| Narrow page (672): header, toolbar, table tiles and badges, cards two across | Matches |
| Dark theme: the app paints the same boxes as in Light (table, cards, modal; `devices_paint_the_same_boxes_in_dark`), and the mockup's table and cards boxes do not change with the theme; colors in `README.md` | Matches |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The row's three action buttons had 3.65px between them; the mockup has none, which also shifted every table column.
- `.seg` icons were 14px; the mockup's are 13px (only this page puts icons in a `.seg`).
- Card names, captions and the connection line did not wrap, so a card could run past the page; cards in a row were not equally tall.
- The Add device modal's labels used a 20px line instead of `.modal-b`'s 19px, and the empty address help did not take its field gap.

- 2026-12-23, narrow page: with a name wrapped to two lines the device tile stayed at the top of the cell; the mockup centers it. Fixed. The row actions lie outside the card until it is scrolled, so their positions there are not compared.

Deviation: the callout text differs on purpose (`SECURITY.md` §5.2).

- 2026-12-22, color comparison (`README.md`): the Role cells were `text2`, not `text`. Fixed; Light and Dark match.
