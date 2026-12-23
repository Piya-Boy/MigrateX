# Device Details (`DeviceDetails.dc.html`)

Measured 2026-12-22 with `board_probe.py DeviceDetails.dc.html 1176`, `--replace "tab: 'overview'"` per tab (the 1152px page, Light), Edge 159.0.4402.72. Test: `src/ui/pages/device_details.rs`, `device_details_matches_edge` (boxes) and `device_details_text_matches_edge` (text).

| Region | Result |
|---|---|
| Header tile and controls, badge row, tab strip | Matches |
| Overview, Hardware, Operating system, Network cards | Matches |
| Storage table and bars, Software table and badges, Snapshot card | Matches |
| Narrow page (672): the Overview tab's filled and bordered boxes, by script (`README.md`) | Match. The status dot and the usage bars are not compared exactly (circles; within 0.6px). |
| Narrow page (672): the other tabs, by script (`README.md`); Software also `narrow_software_matches_edge` | Match; Storage's two usage bars differ by up to 0.35px, as at 1152 |
| Narrow page (672): dialogs | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The header beside a tile had a 4px gap between title and subtitle; the mockup has none, which pushed the whole page down 4px.
- "Storage at a glance" did not stretch to the Identity card, and its rows sat 12px apart instead of 8.
- The snapshot card lacked the 8px `.col` gap above its button.
- The connection badge joined its text nodes with spaces; in the mockup they are flex items 4px apart (`badge::badge_parts`).
- The Device select is sized in whole pixels, as Edge does.
- The Storage table's Size, Used and Free columns were left-aligned; they are `.num`.
- Mono facts (`.t-mono`) were 13px instead of 12px.
- The empty software inventory dropped the table header and added a package icon.
- 2026-12-23, narrow page: an application's name did not wrap, so the Software table gave its column more than the browser does, and another cell wrapped instead. Fixed.
