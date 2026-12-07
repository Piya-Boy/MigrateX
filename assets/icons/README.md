# Icons

The icon path data lives in `src/ui/theme/icons/paths.rs`. It is copied from the `ICONS` map in the approved mockup `design/mockups/Icon.dc.html`, and a unit test checks that the two still match.

The paths are Lucide icons (`DESIGN.md` §2: Lucide Outline), with shapes such as rectangles and circles written out as path data. Checked on 2026-12-08 against https://github.com/lucide-icons/lucide:

| Mockup name | Lucide icon | Result |
|---|---|---|
| `migrate` | `icons/arrow-left-right.svg` (`main`) | Identical path data |
| `dashboard` | `icons/layout-dashboard.svg` (`main`) | Same four rounded rectangles |
| `clock` | `icons/clock.svg` (`main`) | Same circle and hands |
| `settings` | `icons/settings.svg` (tags `0.400.0`, `0.460.0`) | Identical path data; `main` has since redrawn it |

So the set comes from a Lucide release around 0.4xx. Not every icon was checked. Lucide is licensed under ISC, and some of its icons are derived from Feather (MIT). `Lucide-LICENSE.txt` is the license file from the Lucide repository (`main`, fetched 2026-12-08).

To change an icon, change the mockup first, then run `python scripts/gen_icon_paths.py` and `cargo fmt`.
