# Package Manager (`Packages.dc.html`)

Measured 2026-12-22 with `board_probe.py Packages.dc.html 1176` (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/packages.rs`, `*_match_edge` and `package_drawer_matches_edge`.

| Region | Result |
|---|---|
| Library: toolbar, table, row actions, empty state | Matches |
| Import, Export, Storage tabs | Matches |
| Details drawer | Matches |
| Narrow page (672), Library: header, toolbar and the table card, the table scrolling inside it (`narrow_library_matches_edge`) | Matches; the badges sit 0.33px right of Edge's |
| Narrow page (672): Import, Export and Storage tabs, by script (`README.md`) | Match |
| Narrow page (672): the drawer and dialogs | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The search (without its icon) and the chips sat on two lines; the chips were 2px wide.
- The actions cell took the whole spare width, squeezing the other columns until their text wrapped.
- The empty library dropped the table header.
- Import drew a card instead of the dashed drop zone, and its rows and the backup rows had no padding.
- Export's selects filled the card instead of the 560px column.
- Storage's legend spacing was off.
- The drawer's contents ran 15px past its edge, and its mono facts were 13px instead of 12px.

Behaviour fixed on the way:

- A row's Export picked the row's number in the filtered, sorted list instead of its package (`a_rows_export_picks_that_package`).
- The row's Delete button and the drawer's close button had no accessible name; the row's two icon buttons had no tip.

- A package with one item reads “1 item”; the mockup writes “1 items”. Deliberate (`item_count`, `packages.rs`).
