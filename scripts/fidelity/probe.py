"""Measure mockup markup as the design canvas runtime renders it (design/fidelity/README.md).

Wraps an x-dc fragment in a page that loads the runtime, the mockups' web fonts, and
`shared.css`, renders it in Edge headless, and prints, for every element with a `data-m`
attribute, its box relative to the fragment root and selected computed styles. The
results travel through `document.title`, the one place the runtime leaves alone.

Usage:
  python -I scripts/fidelity/probe.py <fragment.html> <probe-dir> [--dark] [--port 8765]
      [--width 1440] [--screenshot out.png]

`serve_mockups.py` must be serving `<probe-dir>` on the port. The fragment is the content
of `<div class="mx">`; mark elements to measure with `data-m="name"`.
"""

import argparse
import pathlib
import subprocess
import sys

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
FONTS = (
    "https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600"
    "&family=Noto+Sans+Thai:wght@400;500;600&family=JetBrains+Mono:wght@400;500&display=swap"
)
STYLES = ["color", "backgroundColor", "fontSize", "fontWeight", "lineHeight"]

MEASURE = """<script>setTimeout(()=>{const root=document.querySelector('.mx');
const o=root.getBoundingClientRect();
document.title=[...document.querySelectorAll('[data-m]')].map(e=>{const r=e.getBoundingClientRect(),
c=getComputedStyle(e);return e.dataset.m+' x='+(r.left-o.left).toFixed(2)+' y='+(r.top-o.top).toFixed(2)
+' w='+r.width.toFixed(2)+' h='+r.height.toFixed(2)+' '+%s.map(k=>k+'='+c[k]).join(' ')}).join(' ;; ')},4000)
</script>""" % str(STYLES)


def page(fragment: str, dark: bool) -> str:
    theme = "mx dark" if dark else "mx"
    return f"""<!doctype html><html><head><meta charset="utf-8"><title>-</title>
<script src="./support.js"></script>{MEASURE}
<link rel="stylesheet" href="/_blob/481e2c95a8e13334effbde3bb59824e5"></head><body><x-dc>
<helmet><link rel="stylesheet" href="{FONTS}"><style>body{{margin:0}}</style></helmet>
<div class="{theme}" style="min-height:100vh;background:var(--bg);color:var(--text);padding:16px">
{fragment}
</div></x-dc>
<script type="text/x-dc" data-dc-script>
class Component extends DCLogic {{}}
</script></body></html>"""


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("fragment")
    ap.add_argument("probe_dir")
    ap.add_argument("--dark", action="store_true")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--width", type=int, default=1440)
    ap.add_argument("--screenshot")
    args = ap.parse_args()

    fragment = pathlib.Path(args.fragment).read_text(encoding="utf-8")
    name = "Probe" + ("Dark" if args.dark else "Light") + ".dc.html"
    (pathlib.Path(args.probe_dir) / name).write_text(page(fragment, args.dark), encoding="utf-8")
    url = f"http://127.0.0.1:{args.port}/{name}"
    common = [EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars",
              f"--window-size={args.width},900", "--virtual-time-budget=10000"]
    dom = subprocess.run(common + ["--dump-dom", url], capture_output=True, text=True,
                         encoding="utf-8", check=False).stdout
    start = dom.find("<title>") + len("<title>")
    title = dom[start:dom.find("</title>", start)]
    for line in title.split(" ;; "):
        print(line.replace("&amp;", "&"))
    if args.screenshot:
        out = str(pathlib.Path(args.screenshot).resolve())
        subprocess.run(common + [f"--screenshot={out}", url], capture_output=True, check=False)
        print("screenshot", out, file=sys.stderr)


if __name__ == "__main__":
    main()
