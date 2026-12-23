"""Compare the app's filled and bordered boxes with a mockup's, screen by screen.

    MIGRATEX_PAGE_WIDTH=<page> MIGRATEX_COLOR_DUMP=<dump> cargo test dump_colors -- --ignored
    python -I -X utf8 scripts/fidelity/boxes.py <dump> <probe-dir> <page> [route ...]

`serve_mockups.py` must be serving `<probe-dir>`. Without routes, every screen is read.
Each mockup box must have an app rect within 0.15px; those without one are listed with
the nearest. Run it at 1152 as a control: screens in another state than the mockup's
(add `MIGRATEX_COLOR_STATE=1` for the dump) list boxes that are not mismatches.

Skipped, because the app draws them otherwise or they cannot be seen: table header
cells (no fill of their own), round 8px dots (circles), and boxes past the page's right
edge (scrolled out of their card).
"""

import importlib.util
import pathlib
import sys

spec = importlib.util.spec_from_file_location(
    "colors", pathlib.Path(__file__).with_name("colors.py"))
colors = importlib.util.module_from_spec(spec)
spec.loader.exec_module(colors)


def main():
    dump, directory = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    page, routes = int(sys.argv[3]), sys.argv[4:]
    for (route, theme), (texts, rects) in colors.app_screens(dump).items():
        if theme != "light" or (routes and route not in routes):
            continue
        # Table header cells have no fill of their own in the app.
        elements = colors.probe(
            colors.BOARDS[route], theme, directory, page, "h1,.page *:not(th)")
        head = next((e for e in elements if e[0] == "h1"), None)
        titles = [t for t in texts if t[0][0] >= colors.PAGE_X - 1
                  and abs(t[0][3] - colors.TITLE_LINE) <= 1]
        if not head or not titles:
            print(f"== {route} @{page}: no page title to align by")
            continue
        dx, dy = colors.PAGE_X, min(t[0][1] for t in titles) - head[1][1]
        total, missing = 0, []
        for selector, (x, y, w, h), _, fill, border, words in elements:
            dot = w == h == 8
            if (selector == "h1" or dot or not w or not h
                    or not (fill[3] or border[3]) or x + w > page + 0.5):
                continue
            total += 1
            want = (x + dx, y + dy, w, h)
            best = min(rects, key=lambda r: sum(abs(a - b) for a, b in zip(r[0], want)))
            off = [round(b - a, 2) for a, b in zip(want, best[0])]
            if max(map(abs, off)) > 0.15:
                missing.append(f"  {words!r} x={x} y={y} {w}x{h} nearest off {off}")
        low = ", LOW COVERAGE" if len(missing) > (1 - colors.ENOUGH) * total else ""
        print(f"== {route} @{page}: {total} boxes, {len(missing)} without a match{low}")
        for line in missing[:20]:
            print(line)


if __name__ == "__main__":
    main()
