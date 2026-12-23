# Fidelity Notes

One file per ported screen or component group (`design/UI_PORT_PROMPT.md`, Verification step 5). Each file lists, per region, whether it matches the mockup, plus approximations and open questions.

## Reference Rendering

The `.dc.html` mockups need the design canvas runtime (`support.js`). It is not in this repository: it is a file of the artifact type that the owner's "MigrateX Desktop UI" artifact uses (`artifact-type/dc-runtime.js`, read with the artifacts `read_file` tool; SHA-256 `87fe982f82a7987aba11edc396cf9d01c587f7a27af59f9af5418a4a8860b596` on 2026-12-08). Keep it outside the repository.

1. Serve the mockups: `python -I scripts/fidelity/serve_mockups.py <dc-runtime.js> 8765 <probe-dir>`. It binds to 127.0.0.1 and maps the stylesheet blob to `design/mockups/shared.css` and the brand image blob to `Icon.png`.
2. Screenshot a board at its `canvas.json` size with Edge headless:
   `msedge --headless=new --disable-gpu --hide-scrollbars --window-size=1440,900 --virtual-time-budget=8000 --screenshot=<out.png> http://127.0.0.1:8765/Main.dc.html`
3. Measure exact sizes and computed styles: `python -I scripts/fidelity/probe.py <fragment.html> <probe-dir> [--dark] [--screenshot out.png]` renders a fragment of mockup markup through the runtime, with the fonts and stylesheet, and prints the box and computed styles of every element marked `data-m="name"`. A hand-written probe page in `<probe-dir>` that links the stylesheet blob works too, with `--dump-dom`. Computed styles are the ground truth: the stylesheet's cascade sometimes overrides a class rule (see `components.md`). A probe page must also link the Google Fonts stylesheet the mockups' `<helmet>` links; without it the browser measures a fallback font.
   A whole board with its own snapshot data: `python -I scripts/fidelity/board_probe.py <Board.dc.html> <probe-dir> <width> [--dark] [--sel ...] [--replace OLD NEW] [--shot out.png]` prints the boxes of the elements matching `--sel`, relative to `.page`.
4. Screenshot the app: `powershell -File scripts/fidelity/capture.ps1 -Exe target/debug/migratex.exe -Out <app.png> [-Clicks "x,y;x,y"]`; `-Clicks` clicks client points first (for example the theme menu, then Dark); `p<ms>` waits and `x,y,w<n>` turns the wheel n notches (negative scrolls down) at a point. It prints the window DPI; match the browser with `--force-device-scale-factor` when it is not 96.
5. Compare: `scripts/fidelity/diff.ps1 -A <ref.png> -B <app.png>` lists the 40px tiles where pixels differ, worst first; zoom into each with `scripts/fidelity/crop.ps1` (nearest-neighbor). The browser draws text with ClearType subpixel antialiasing and egui with grayscale, so tiles with text always differ a little: a tile is a finding only when a shape, position, size, or color differs.

The browser loads Inter, Noto Sans Thai, and JetBrains Mono from Google Fonts; the app uses the vendored copies in `assets/fonts/`. Text widths agree to within 0.05px, so the fonts match. egui applies no optional OpenType features, so `font-variant-numeric:tabular-nums` uses `assets/fonts/InterTabularFigures.ttf`, Inter's tabular figures frozen into their own face (`scripts/fonts/tabular_figures.py`).

## Colors on every screen

`board_probe.py` compares boxes; `colors.py` compares text, fill and top-border colors, on all 28 screens in Light and Dark. With `serve_mockups.py` serving a probe directory on port 8765:

```sh
MIGRATEX_COLOR_DUMP=<dump file> cargo test dump_colors -- --ignored
python -I -X utf8 scripts/fidelity/colors.py <dump file> <probe dir>
```

The app is dumped as it starts, at the 1152px page. A screen whose mockup shows other data or another state (a finished scan, a selection) is mostly not found and says `LOW COVERAGE`: its `0 differ` proves little. Icons and shadows are not compared.

Result on 2026-12-22 (Edge 159.0.4402.72): two bugs fixed (Settings section nav and Devices Role cells were `text2`). The first run that day sized the app's page 24px too wide, so it found less; at the right width 32 differences are left, the same kinds in both themes: controls the fresh app disables and the mockup's data enables, status tiles, callout tones and the picked transfer method, which follow each screen's state (the Results and Reports callouts checked: the mockup shows MX-2039, finished with warnings; the app MX-2041, running).

Screens under half compared, so their colors are **not** verified: `Migration/diagnostics`, `Migration/scan`, `Migration/methods`, `Migration/deps`, `Migration/validate`, `Migration/preview`, `Migration/conflicts`, `Migration/verify`, `Migration/results`, `Devices/discovery`, `Devices/diagnostics`.

With `MIGRATEX_COLOR_STATE=1` for the dump, the wizard's picks are made and the runs finished first, as the mockup boards are drawn. Result on 2026-12-22: 0 differences in both themes, the earlier 32 included, and only `Migration/diagnostics`, `Migration/progress`, `Migration/verify`, `Migration/results`, `Devices/diagnostics` and `Jobs` are under half compared, so their colors are still **not** verified.

### Dark layout

The box-match tests draw Light. `every_screen_is_laid_out_in_dark_as_in_light` (`src/ui/app_shell.rs`) checks that the app lays out every screen's boxes and texts in Dark as in Light, at a 1440 and a 960 window, card shadows aside. The mockup boards do the same: on 2026-12-23 `board_probe.py` at 1176 with and without `--dark` gave the same boxes on all 29 boards, `PackageCfg` within 0.02px. Both draw the state a screen starts in. Tabs, drawers and dialogs need no drawing of their own: the app's code asks the theme only for colors and shadows (`theme::palette`, the checkbox and segmented control fills), never for a size or a position.

### Narrow page

`MIGRATEX_PAGE_WIDTH=672` for the dump and `672` as the script's third argument also list the texts the app puts elsewhere. On 2026-12-22 the eight pages without a 672px test were read this way: one bug, a Plugin Manager caption that did not wrap (`plugins.md`). Device Manager, Packages, Notifications and Settings show no moved text; Device Details' one is a label at the top of a two-line row, as in Edge; Reports and Discovery differ by state. Text that other states would show is not covered.

On 2026-12-23 the filled and bordered boxes of those pages' starting states were compared at 672 as well (`dump_colors` against `board_probe.py` at 696). Found: only Device Manager's and Job Center's tables scrolled inside their cards, so a table wider than the page pushed its card past it (Packages' by 124px). `Table` scrolls itself now. Not compared at 672 then: Discovery's found hosts (the app starts before a scan), tabs, drawers and dialogs.

`boxes.py` does that comparison: `python -I -X utf8 scripts/fidelity/boxes.py <dump> <probe dir> <page> [route ...]`, with `MIGRATEX_PAGE_WIDTH` and, for finished runs, `MIGRATEX_COLOR_STATE=1` set for the dump. The same day, with finished runs, Discovery's found hosts and the wizard's screens showed nothing at 672 that 1152 did not, but for the header of the Diagnostics screens: the standalone page lacked the device picker then (`diagnostics.md`), and the wizard's step shows none, as the mockup does, while `boxes.py` compares it with the standalone board. Screens where the script finds under half of the mockup's boxes say `LOW COVERAGE` and are **not compared**: Items, whose table cells the app draws as lines, the wizard's Diagnostics step at 1152, whose header the standalone board lays out 48px taller, and Packages at 672, whose badges sit 0.33px off. They rely on their own box tests. Since 2026-12-23 the finished state is set per screen as its board has it: no time passes on Progress, Jobs and Dashboard (MX-2041 at 43%), and Verify, Results and Reports follow the finished MX-2039. Before that, Progress, Verify, Results and Jobs were not compared either. Compared then, at both widths, the boxes of Verify, Results and Jobs match (`colors.py` still does not find some of their texts). What is left, read one by one:

- Items at 1152: the app paints a selected row as one box, Edge each of its cells (the nine selected rows, 63 of the 64).
- Methods at 1152: the nine Method selects are 0.24 narrower and the card's footer 1 lower (table column rounding). Transfer: Edge's range input is one 16-high box, the app draws its track. Progress: a bar's width differs by under 1, from the rounded percentage.
- Recovery: a card footer and timeline circles the app does not draw as boxes.
- Fixed 2026-12-23: the check rows' titles (Start, Scan, Diagnostics, Validate, Recovery) used weight 700 where `<b>` renders 600, about 2px wider. An earlier note here blamed egui's glyph advances; that was wrong.
- Conflicts' dates sit 2 to 5px left of Edge's: the third table's file name column holds Thai in the mono face, which Edge draws with a system fallback (129.42 wide) and the app with its own Noto Sans Thai (126.02), so Edge's first column is wider. Every tab of Device Details, Package Manager, Plugins and Settings was compared by a scratch copy of the dump: one mismatch, Device Details' Software table (`device-details.md`). Reports' Items, Verification and Audit log tabs differ from the mockup at both widths, so they are not compared; drawers and dialogs at 672 are not measured.

On 2026-12-23 the controls were compared by name: every `button`, `select` and `input` of each mockup board against the app's AccessKit nodes on that screen's opening tab, before and after the runs. No control was missing there. What differed was a name spelled another way ("Total migrations: 9" for a stat tile, the title alone for a card), a state the app was not in (the script's verification did not finish on that screen then, so its chips read 0 and there was no Verify again), and Diagnostics' `Device` select, which the wizard's step does not have. Taking the select off the standalone page made the comparison report it. Names were matched as a set, so a control the mockup shows twice and the app once would not be seen. It was a one-off script, not kept; other tabs, drawers and dialogs were not compared.

Drawers and dialogs have no narrow variant to compare: the mockups size them `min(460px,100%)`, `min(480px,100%)` and `min(640px,100%)`, and `overlay.rs` does the same, so in any window the app allows (672px page and up) they are as wide as at 1440.

Also 2026-12-23: the mockups' texts the app never draws, with finished runs at 1152, were read one by one. Each is a fragment of a sentence the app paints as one run, or comes from a state the dump is not in: conflicts unresolved; Confirm's “Tick all three…” shows only until the three boxes are ticked; Progress's read-only line is below the log's visible height, as in Edge.

### Screenshots, 2026-12-23

Devices, Device Details, Discovery, the Devices group's Diagnostics, Packages, Notifications, Plugins, Settings and Reports, Light and Dark, the app at 1440×900 against the boards shot at 1152 wide (`board_probe.py <board> <probe dir> 1152 --shot`; 1176 is for measuring and shoots a page 24px wider). Scan and diagnostics were run to the end in the app, and Reports was switched to MX-2039, as the boards are drawn. Seen side by side and as `diff.ps1` masks: text antialiasing and icon edges only, plus what is already recorded (the “Allow this PC to be found” switch, “1 item”) and the tab underline, fixed. Only the screen as it opens was photographed: no other tab, drawer or dialog, and not the rows of Notifications below 900px.

A `PrintWindow` capture has a black last pixel row. A screen capture shows other windows blended through that row, so it is likely a capture artifact of the undecorated window, not the app's drawing; not verified in Light.
