# Main Shell (`Main.dc.html`)

Compared 2026-12-08: a fragment of the shell markup (expanded `.sb` with the Devices page on, two `.count` badges, the `.top` bar with three crumbs, the search box, the `Simulated` badge, a job pill, the notification, theme, and application buttons, and an empty `.content`) rendered by Edge at 1440×900, Light and Dark, against the app on the Devices route at 96 DPI. `diff.ps1 -Threshold 16 -Mask` on the sidebar and the top bar marks only text antialiasing and the parts listed under Not Compared; darkness centroids of nav labels, the brand, the caption, and the current crumb agree within 0.5px. Unit tests in `src/ui/app_shell.rs` and `src/ui/navigation/mod.rs` pin the probe's boxes (1416×808 viewport) and the behavior.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.sb` | Match: 240 (64 collapsed), border inside, padding 12/8 | Match | Match |
| `.sb-brand` | Match: logo 28px at 16,14; name at 54, centered on 32px; 12px below | Match | Match (logo resampled, below) |
| `.nav`, `.nav.on`, `::before` | Match: 36 high, 2 apart from y 58, label at 46, bar 3×20 at the edge | Match | Match |
| Version caption | Match: `padding:8px` at the bottom | Match | Text shows the real version |
| `.top` | Match: 56 with its border, items centered on 55 (y 11.5) | Match | Match |
| `.crumbs` | Match: 300, 380.23, 453.91 (within 0.1px) | Match | Match |
| Search box | Match: 400 at 584.17; 120–400 `flex:1` | Match | Match |
| Menu buttons, avatar | Match: 32px buttons ending 16 from the right; avatar 26 at 1384,27.5 | Match | Match |

### Findings

- `:is(.mx,.page) button{color:inherit}` outranks `.nav{color:var(--text2)}`: nav labels and icons render in `text`, on or off (the same rule as Q-007).
- On the Dashboard the breadcrumb `<nav>` is empty but stays a flex item, so the 12px gaps around it remain: the search starts at 328, not 316.
- Corrected 2026-12-08 (Dashboard slice): the connection pill shows. The shell fragment compared earlier left it out; the whole `Main.dc.html` board (`board_probe.py`) has it after the Simulated badge, 205.77 wide, `LAN · WORKSTATION-NEW` (the wizard's destination). `.ct-hide` is `@container (max-width:980px){display:none}`, but no ancestor is a size container, so the browser never hides it, and at the 960px window the bar runs past the edge. The app follows the evident intent and hides the pill while the top bar is 980 or narrower.
- `.crumbs{min-width:0;overflow:hidden}` is the only top bar item that shrinks: at the 960px minimum window a long breadcrumb (`Transfer Configuration`) is cut to its box with `…` and the search keeps its 120px minimum.
- `nav()` returns the sidebar's Migration to the step last shown, takes the Devices crumb back to Device Manager, and scrolls the content to the top.

### Deviations

- **No OS frame, own window controls (owner request).** The mockup is a page in a browser and has no window chrome. The app runs without the OS title frame (`with_decorations(false)`). The top bar's free space drags the window and a double click there maximizes or restores it. Minimize, Maximize (Restore when maximized), and Close end the bar: three 32px icon buttons 4 apart, 16 from the right edge, with a 12px gap before the mockup's right-hand group. Close asks first, as the application menu's Quit does. Everything left of the controls keeps Edge's positions; the top bar is 116px less wide for the search, the crumbs, and the right-hand group, so at a 1440px window the search is about 116px narrower than the mockup's. The tests pin the probe's boxes in a viewport 116px wider than the probe's for that reason (`BAR`).
- A press that begins on a bar control never drags the window.

### Approximations

- The logo is `Icon.png` (1254px, the mockup's blob byte for byte) cut to 56px by `scripts/brand/logo.ps1` (GDI+ high-quality bicubic) and drawn at 28px with mipmaps; Edge scales the full image itself. Against Edge at 96 DPI the 28px square differs by 6/255 on average, 38 at most: resampling only.
- The sidebar's `transition:width .18s` is not animated: it switches at once.
- egui places popups on whole pixels: top bar menus sit up to 0.5px lower than CSS (61 for 60.5).
- The search finds screens only; device, package, and job results come with those pages' data. The empty message reads "Try a screen name." until then.
- The notification menu lists no notifications until they are recorded (roadmap item 15); "Mark all as read" has nothing to mark.
- Every page shows a marked placeholder until its slice lands.
- The breadcrumb ends in `…` on the current screen only, where `.crumbs b` sets `text-overflow:ellipsis`; earlier links are clipped as the browser clips them.

### Not Compared

The device tabs land with the Devices pages. The stepper and the wizard footer are compared in `new-migration.md`. The job pill and the sidebar and bell counts come from the workspace since the Dashboard slice (`dashboard.md`).
