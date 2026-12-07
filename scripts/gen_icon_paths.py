"""Generate src/ui/theme/icons/paths.rs from the ICONS map in design/mockups/Icon.dc.html.

Usage (from the repository root):
    python scripts/gen_icon_paths.py
    cargo fmt

The unit test `ui::theme::icons::tests::paths_match_mockup` fails until the two match.
"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MOCKUP = ROOT / "design" / "mockups" / "Icon.dc.html"
OUTPUT = ROOT / "src" / "ui" / "theme" / "icons" / "paths.rs"


def variant(name: str) -> str:
    return name[0].upper() + name[1:]


def main() -> None:
    html = MOCKUP.read_text(encoding="utf-8")
    match = re.search(r"const ICONS = (\{.*?\});", html, re.S)
    if match is None:
        raise SystemExit(f"ICONS map not found in {MOCKUP}")
    icons: dict[str, list[str]] = json.loads(match.group(1))

    out = [
        "//! Icon path data, generated from the `ICONS` map in `design/mockups/Icon.dc.html`",
        "//! by `scripts/gen_icon_paths.py`. Each path is SVG path data in a 24×24 view box.",
        "//! `super::tests` checks that this file still matches the mockup.",
        "",
        "/// Every icon used by the mockups. Variant names are the mockup names, capitalized.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]",
        "pub enum Icon {",
    ]
    out += [f"    {variant(k)}," for k in icons]
    out += ["}", "", "impl Icon {", f"    pub const ALL: [Icon; {len(icons)}] = ["]
    out += [f"        Icon::{variant(k)}," for k in icons]
    out += [
        "    ];",
        "",
        '    /// The name used in the mockups (`<dc-import name="Icon" n="...">`).',
        "    pub const fn name(self) -> &'static str {",
        "        match self {",
    ]
    out += [f'            Icon::{variant(k)} => "{k}",' for k in icons]
    out += [
        "        }",
        "    }",
        "",
        '    /// SVG path data, one entry per `<path d="...">`.',
        "    pub const fn paths(self) -> &'static [&'static str] {",
        "        match self {",
    ]
    for k, paths in icons.items():
        joined = ", ".join(json.dumps(d) for d in paths)
        out.append(f"            Icon::{variant(k)} => &[{joined}],")
    out += ["        }", "    }", "}", ""]
    OUTPUT.write_text("\n".join(out), encoding="utf-8", newline="\n")
    print(f"wrote {len(icons)} icons to {OUTPUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
