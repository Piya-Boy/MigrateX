"""Compare the colors the app paints with the ones Edge computes for the mockups, on
every screen, in Light and Dark (design/fidelity/README.md).

    MIGRATEX_COLOR_DUMP=<dump> cargo test dump_colors -- --ignored
    python -I -X utf8 scripts/fidelity/colors.py <dump> <probe-dir> [<page width>]

With a page width (the one the dump was made at, `MIGRATEX_PAGE_WIDTH`), it also lists
the texts the app puts elsewhere: words painted once on each side, over 2px apart.

`serve_mockups.py` must be serving `<probe-dir>` on port 8765. Texts are matched by their
words and boxes by their geometry, so what a screen shows with other data or in another
state is only counted, not compared; a screen mostly uncompared says LOW COVERAGE.
Icons, shadows and every border side but the top are not compared.
"""

import pathlib
import re
import subprocess
import sys

BOARDS = {
    "Dashboard/": "Dashboard", "Migration/start": "NewMigration",
    "Migration/diagnostics": "Diagnostics", "Migration/scan": "Scanner",
    "Migration/items": "Items", "Migration/methods": "Methods", "Migration/deps": "Deps",
    "Migration/package": "PackageCfg", "Migration/backup": "BackupCfg",
    "Migration/transfer": "TransferCfg", "Migration/preview": "Preview",
    "Migration/validate": "Validation", "Migration/conflicts": "Conflicts",
    "Migration/confirm": "Confirm", "Migration/progress": "Progress",
    "Migration/verify": "Verification", "Migration/results": "Results",
    "Migration/recovery": "Recovery", "Devices/manager": "Devices",
    "Devices/discovery": "Discovery", "Devices/details": "DeviceDetails",
    "Devices/diagnostics": "Diagnostics", "Packages/": "Packages", "Jobs/": "Jobs",
    "Notifications/": "Notifications", "Reports/": "Reports", "Plugins/": "Plugins",
    "Settings/": "Settings",
}
# The page's left edge in the app (the sidebar and the page margin), and a title's line.
PAGE_X = 264.0
TITLE_LINE = 32.0
# A screen comparing less than this share of what the mockup paints proves little.
ENOUGH = 0.5
LINE = re.compile(
    r"^(.*?)#(\d+) x=(\S+) y=(\S+) w=(\S+) h=(\S+) fs=\S+ fw=\S+ lh=\S+ "
    r"col=(.*?) bg=(.*?) op=(\S+) bw=(\S+) bc=(.*?) t=(.*)$"
)


def css(value):
    """`rgb()`, `rgba()` or `color(srgb …)` as (r, g, b, a)."""
    numbers = [float(n) for n in re.findall(r"[\d.]+(?:e-\d+)?", value.split("(", 1)[-1])]
    if value.startswith("color("):
        numbers = [n * 255 for n in numbers[:3]] + numbers[3:]
    rgb = tuple(round(n) for n in numbers[:3])
    alpha = numbers[3] if len(numbers) > 3 else 1.0
    return rgb + (round(alpha * 255),)


def near(a, b):
    return all(abs(x - y) <= 3 for x, y in zip(a, b))


def faded(color, opacity):
    return color[:3] + (round(color[3] * opacity),)


def show(c):
    return "#%02x%02x%02x" % c[:3] + ("" if c[3] == 255 else "/%d" % c[3])


def app_screens(path):
    screens, current = {}, None
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("== "):
            current = screens.setdefault(tuple(line[3:].rsplit(" ", 1)), ([], []))
            continue
        kind = line.split(" ", 1)[0]
        if kind not in ("T", "R"):
            continue
        parts = line.split(" ", 6 if kind == "T" else 8)
        box = tuple(float(v) for v in parts[1:5])
        color = tuple(int(v) for v in parts[5].split(","))
        if parts[0] == "T":
            current[0].append((box, color, parts[6] if len(parts) > 6 else ""))
        else:
            stroke = tuple(int(v) for v in parts[7].split(","))
            current[1].append((box, color, float(parts[6]), stroke))
    return screens


def probe(board, theme, directory, width, selectors="h1,.page *"):
    command = [sys.executable, "-I", "scripts/fidelity/board_probe.py", board + ".dc.html",
               str(directory), str(width + 24), "--sel", selectors]
    if theme == "dark":
        command.append("--dark")
    result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8")
    if result.returncode:
        raise SystemExit(result.stderr)
    out = []
    for line in result.stdout.splitlines():
        m = LINE.match(line)
        if m:
            box = tuple(float(m[i]) for i in range(3, 7))
            op = float(m[9])
            border = faded(css(m[11]), op) if float(m[10]) else (0, 0, 0, 0)
            out.append(
                (m[1], box, faded(css(m[7]), op), faded(css(m[8]), op), border, m[12]))
    return out


def moved(texts, elements, dx, dy):
    """Words painted once on each side whose left edge or middle line differ."""
    out = []
    mockup = [(e[1], e[5]) for e in elements if e[5] and e[1][2] and e[1][3]]
    for (x, y, w, h), words in mockup:
        said = [t for t in texts if t[2] == words and t[0][0] >= PAGE_X - 24]
        if len(words) < 3 or len(said) != 1 or [m[1] for m in mockup].count(words) != 1:
            continue
        box = said[0][0]
        # A centered or padded element holds its text away from its left edge.
        across = box[0] - (x + dx)
        down = box[1] + box[3] / 2 - (y + dy + h / 2)
        if across < -2 or across + box[2] > w + 2 or abs(down) > 2:
            out.append(f"moved {words!r}: by x={across:+.0f} y={down:+.0f} in {w:.0f}x{h:.0f}")
    return out


def compare(texts, rects, elements):
    """The differences, and how many colors were compared and not found."""
    head = next((e for e in elements if e[0] == "h1"), None)
    titles = [t for t in texts
              if t[0][0] >= PAGE_X - 1 and abs(t[0][3] - TITLE_LINE) <= 1]
    if not head or not titles:
        return None
    dx, dy = PAGE_X, min(t[0][1] for t in titles) - head[1][1]
    wrong, compared, missed = [], 0, 0

    def check(what, expected, painted):
        nonlocal compared, missed
        if not painted:
            missed += 1
            return
        compared += 1
        if not any(near(expected, p) for p in painted):
            wrong.append(f"{what}: mockup {show(expected)} app {show(painted[-1])}")

    for selector, (x, y, w, h), color, fill, border, words in elements:
        if selector == "h1" or w == 0 or h == 0:
            continue
        x, y = x + dx, y + dy
        if words:
            said = [t for t in texts if t[0][0] >= PAGE_X - 24
                    and (t[2] == words or (len(words) == 40 and t[2].startswith(words)))]
            found = [t for t in said
                     if abs(t[0][1] + t[0][3] / 2 - (y + h / 2)) <= 12
                     and x - 12 <= t[0][0] <= x + w]
            # Moved by another state: still comparable when both paint the words
            # only one way.
            if (not found and len(words) > 2 and len({t[1] for t in said}) == 1
                    and len({e[2] for e in elements if e[5] == words}) == 1):
                found = said
            check(f"text {words!r}", color, [t[1] for t in found])
        name = f"{words!r} {w:.0f}x{h:.0f}"
        here = [r for r in rects
                if all(abs(a - b) <= 1.5 for a, b in zip(r[0], (x, y, w, h)))]
        if fill[3]:
            check(f"fill {name}", fill, [r[1] for r in here if r[1][3]])
        if border[3]:
            check(f"border {name}", border, [r[3] for r in here if r[2] and r[3][3]])
    return list(dict.fromkeys(wrong)), compared, missed, moved(texts, elements, dx, dy)


def main():
    dump, directory = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    width = int(sys.argv[3]) if len(sys.argv) > 3 else 1152
    wrong_total = 0
    for (route, theme), (texts, rects) in app_screens(dump).items():
        result = compare(texts, rects, probe(BOARDS[route], theme, directory, width))
        if result is None:
            print(f"== {route} {theme}: no page title to align by, LOW COVERAGE")
            continue
        wrong, compared, missed, elsewhere = result
        if len(sys.argv) > 3:
            wrong = wrong + elsewhere
        wrong_total += len(wrong)
        low = ", LOW COVERAGE" if compared < ENOUGH * (compared + missed) else ""
        print(f"== {route} {theme}: {compared} compared, {missed} not found, "
              f"{len(wrong)} differ{low}")
        for line in wrong[:30]:
            print("  " + line)
    print(f"total differences: {wrong_total}")


if __name__ == "__main__":
    main()
