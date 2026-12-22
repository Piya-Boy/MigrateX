"""Measure a whole mockup board as the design canvas runtime renders it, with its own
snapshot data (design/fidelity/README.md).

Copies `design/mockups/<board>` into `<probe-dir>` with a script that, once the runtime
has rendered, prints the box of every element matching the selectors, relative to the
first `--root` element, and a few computed styles. The results travel through
`document.title`, the one place the runtime leaves alone.

Usage:
  python -I scripts/fidelity/board_probe.py <board.dc.html> <probe-dir> <width>
      [--dark] [--root .page] [--sel ".a,.b"] [--replace OLD NEW]... [--port 8765]
      [--shot out.png]

`serve_mockups.py` must be serving `<probe-dir>` on the port. `--replace` edits the
board's source first, for example to show the Dashboard's removed widgets. Headless Edge
measures a viewport 24px narrower than `<width>` with `--dump-dom` than with
`--screenshot`: the Dashboard's 1152px page needs 1176 to measure and 1152 to shoot.
"""

import argparse
import json
import pathlib
import subprocess
import sys

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
REPO = pathlib.Path(__file__).resolve().parents[2]

MEASURE = """<script>setTimeout(()=>{const root=document.querySelector(%(root)s);
const o=root.getBoundingClientRect();const out=[];
for(const s of %(sels)s){document.querySelectorAll(s).forEach((e,i)=>{
const r=e.getBoundingClientRect(),c=getComputedStyle(e);
let op=1;for(let a=e;a;a=a.parentElement)op*=+getComputedStyle(a).opacity;
out.push(s+'#'+i+' x='+(r.left-o.left).toFixed(2)+' y='+(r.top-o.top).toFixed(2)+
' w='+r.width.toFixed(2)+' h='+r.height.toFixed(2)+' fs='+c.fontSize+' fw='+c.fontWeight+
' lh='+c.lineHeight+' col='+c.color+' bg='+c.backgroundColor+
' op='+op.toFixed(3)+' bw='+parseFloat(c.borderTopWidth)+' bc='+c.borderTopColor+
' t='+[...e.childNodes].filter(n=>n.nodeType==3).map(n=>n.textContent).join('').trim().slice(0,40))})}
document.title=out.join(' ;; ')},5000)</script>"""


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("board")
    ap.add_argument("probe_dir", type=pathlib.Path)
    ap.add_argument("width", type=int)
    ap.add_argument("--dark", action="store_true")
    ap.add_argument("--root", default=".page")
    ap.add_argument("--sel", default="h1,section.widget,.card-h h2,.card-b,.btn,.badge,.ico")
    ap.add_argument("--replace", nargs=2, action="append", default=[], metavar=("OLD", "NEW"))
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--shot", type=pathlib.Path)
    a = ap.parse_args()

    s = (REPO / "design/mockups" / a.board).read_text(encoding="utf-8")
    for old, new in a.replace:
        if old not in s:
            raise SystemExit(f"--replace: {old!r} is not in {a.board}")
        s = s.replace(old, new)
    body = '<style>body{margin:0;background:var(--bg)}</style>'
    s = s.replace("<style>body{margin:0}</style>", body)
    if a.dark:
        s = s.replace("<body>", '<body class="mx dark">')
    sels = [x.strip() for x in a.sel.split(",") if x.strip()]
    script = MEASURE % {"root": json.dumps(a.root), "sels": json.dumps(sels)}
    s = s.replace("</head>", script + "</head>")
    name = "BoardProbe" + ("Dark" if a.dark else "Light") + ".dc.html"
    (a.probe_dir / name).write_text(s, encoding="utf-8")

    url = f"http://127.0.0.1:{a.port}/{name}"
    common = [EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars",
              f"--window-size={a.width},1400", "--virtual-time-budget=10000"]
    dom = subprocess.run(common + ["--dump-dom", url], capture_output=True, text=True,
                         encoding="utf-8").stdout
    start = dom.find("<title>") + len("<title>")
    title = dom[start:dom.find("</title>", start)]
    # A Windows console codec stops the dump at the first Thai text.
    sys.stdout.reconfigure(encoding="utf-8")
    for line in title.split(" ;; "):
        print(line.replace("&amp;", "&"))
    if a.shot:
        subprocess.run(common + [f"--screenshot={a.shot.resolve()}", url], capture_output=True)


if __name__ == "__main__":
    main()
