# Icons

The icon path data lives in `src/ui/theme/icons/paths.rs`. It is copied from the `ICONS` map in the approved mockup `design/mockups/Icon.dc.html`, and a unit test checks that the two still match.

The paths are Lucide icons (`DESIGN.md` §2: Lucide Outline), with shapes such as rectangles written out as path data. For example, `dashboard` is Lucide `layout-dashboard`. Lucide is licensed under ISC, and some of its icons are derived from Feather (MIT). `Lucide-LICENSE.txt` is the license file from https://github.com/lucide-icons/lucide (`main`, fetched 2026-12-08).

To change an icon, change the mockup first, then regenerate `paths.rs` from it.
