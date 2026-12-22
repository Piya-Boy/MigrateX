#!/usr/bin/env python3
"""Write THIRD-PARTY-NOTICES.txt: what is compiled into the Windows exe, and its
license texts.

Run from the repository root after any dependency or asset change:

    python -I scripts/gen_notices.py

tests/notices.rs fails while the file lists other crates than the build uses. Crate
license files are read from Cargo's registry cache and copied as text; nothing from a
crate is run.
"""

import hashlib
import html.parser
import json
import pathlib
import subprocess
import sys
import textwrap

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "THIRD-PARTY-NOTICES.txt"
TARGET = "x86_64-pc-windows-msvc"
# The About dialog shows the file without wrapping it.
WIDTH = 76
# A file is license text when its name starts with one of these.
NAMES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")
# Files in the repository that travel with what they cover.
ASSETS = [
    ("Inter (font)", "SIL OFL 1.1", ["assets/fonts/Inter-LICENSE.txt"]),
    ("Noto Sans Thai (font)", "SIL OFL 1.1", ["assets/fonts/NotoSansThai-OFL.txt"]),
    ("JetBrains Mono (font)", "SIL OFL 1.1", ["assets/fonts/JetBrainsMono-OFL.txt"]),
    ("Lucide (icon paths)", "ISC and MIT", ["assets/icons/Lucide-LICENSE.txt"]),
    (
        "Chromium accessibility code, as used by AccessKit",
        "BSD-3-Clause",
        ["assets/licenses/Chromium-LICENSE.txt"],
    ),
]


def wrapped(line, indent=""):
    """`line` cut into lines the dialog can show, each continuation indented."""
    if len(line) <= WIDTH:
        return [line]
    lead = line[: len(line) - len(line.lstrip())]
    return textwrap.wrap(line, WIDTH, subsequent_indent=lead + indent,
                         break_on_hyphens=False)


def compiled_packages():
    """The packages linked into the exe: normal dependencies, without proc macros."""
    raw = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked",
         "--filter-platform", TARGET],
        cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True,
    ).stdout
    metadata = json.loads(raw)
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    seen = set()
    stack = [metadata["resolve"]["root"]]
    while stack:
        for dep in nodes[stack.pop()]["deps"]:
            found = dep["pkg"]
            if found in seen or all(k["kind"] is not None for k in dep["dep_kinds"]):
                continue
            if any("proc-macro" in t["kind"] for t in packages[found]["targets"]):
                continue
            seen.add(found)
            stack.append(found)
    return sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))


def license_files(folder):
    """License texts anywhere in a crate, and the notes beside its bundled fonts."""
    found = []
    for path in sorted(folder.rglob("*")):
        if not path.is_file() or path.suffix in (".rs", ".ttf"):
            continue
        font_note = path.parent.name == "fonts" and path.suffix == ".txt"
        if font_note or path.name.upper().startswith(NAMES):
            found.append(path)
    return found


class PlainText(html.parser.HTMLParser):
    """The text of a page, a line for each block; preformatted text as it is."""

    BLOCKS = {"p", "div", "h1", "h2", "h3", "h4", "li", "br", "summary", "pre", "ul"}

    def __init__(self):
        super().__init__()
        self.parts = []
        self.preformatted = 0
        self.hidden = 0

    def handle_starttag(self, tag, attrs):
        self.preformatted += tag == "pre"
        self.hidden += tag in ("head", "style")
        if tag in self.BLOCKS:
            self.parts.append("\n")

    def handle_endtag(self, tag):
        self.preformatted -= tag == "pre"
        self.hidden -= tag in ("head", "style")
        if tag in self.BLOCKS:
            self.parts.append("\n")

    def handle_data(self, data):
        if not self.hidden:
            self.parts.append(data if self.preformatted else " ".join(data.split()) + " ")


def library_copyright():
    """The toolchain's own notice for the standard library and what it links."""
    sysroot = subprocess.run(
        ["rustc", "--print", "sysroot"], cwd=ROOT, capture_output=True, text=True,
        encoding="utf-8", check=True,
    ).stdout.strip()
    page = PlainText()
    source = pathlib.Path(sysroot) / "share/doc/rust/COPYRIGHT-library.html"
    page.feed(source.read_text(encoding="utf-8"))
    lines = []
    for line in "".join(page.parts).splitlines():
        line = line.rstrip()
        if line or (lines and lines[-1]):
            lines.append(line)
    return "\n".join(lines)


class Texts:
    """License texts, each written once and referred to by number."""

    def __init__(self):
        self.numbers = {}
        self.texts = []

    def add(self, path):
        return self.add_text(path.read_text(encoding="utf-8", errors="replace"))

    def add_text(self, text):
        text = "\n".join(
            part for line in text.splitlines() for part in wrapped(line.rstrip())
        ).strip("\n")
        key = hashlib.sha256(" ".join(text.split()).encode("utf-8")).hexdigest()
        if key not in self.numbers:
            self.texts.append(text)
            self.numbers[key] = len(self.texts)
        return self.numbers[key]


def standard_text(packages, texts, file_name, marker):
    """A license's standard text, from a crate that ships it."""
    for package in packages:
        folder = pathlib.Path(package["manifest_path"]).parent
        path = folder / file_name
        if path.is_file() and marker in path.read_text(encoding="utf-8", errors="replace"):
            return texts.add(path)
    sys.exit(f"no crate ships {file_name} with {marker!r}")


def main():
    packages = compiled_packages()
    texts = Texts()
    lines = []
    for name, spdx, paths in ASSETS:
        refs = [texts.add(ROOT / p) for p in paths]
        lines.append(f"- {name}: {spdx} [{', '.join(map(str, refs))}]")

    apache = standard_text(packages, texts, "LICENSE-APACHE", "Version 2.0, January 2004")
    std = texts.add_text(library_copyright())
    lines.append(
        f"- Rust standard library and what it links: MIT OR Apache-2.0 [{apache}, {std}]"
    )

    for package in packages:
        spdx = package["license"] or sys.exit(f"{package['name']} declares no license")
        folder = pathlib.Path(package["manifest_path"]).parent
        files = license_files(folder)
        refs = {texts.add(p) for p in files}
        # Notes on bundled fonts do not license the crate's own code.
        if files and all(p.parent.name == "fonts" for p in files) and "Apache-2.0" in spdx:
            refs.add(apache)
        refs = sorted(refs)
        note = ""
        if not refs:
            if "Apache-2.0" in spdx:
                refs, note = [apache], ", used under Apache-2.0"
            elif spdx == "BSL-1.0":
                refs = [standard_text(packages, texts, "LICENSE",
                                      "Boost Software License - Version 1.0")]
            else:
                sys.exit(f"{package['name']} {package['version']} ({spdx}) has no text")
            note += "; the published crate has no license file"
        lines.append(
            f"* {package['name']} {package['version']}: {spdx}{note} "
            f"[{', '.join(map(str, refs))}]"
        )

    out = [
        "THIRD-PARTY NOTICES",
        "",
        "MigrateX contains the components below. The numbers in brackets refer to the",
        "license texts that follow. Written by scripts/gen_notices.py; do not edit.",
        "",
        "COMPONENTS",
        "",
        *(part for line in lines for part in wrapped(line, "  ")),
        "",
        "LICENSE TEXTS",
    ]
    for number, text in enumerate(texts.texts, 1):
        out += ["", f"-------- [{number}] --------", "", text]
    OUTPUT.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"{OUTPUT.name}: {len(packages)} crates, {len(texts.texts)} license texts, "
          f"{OUTPUT.stat().st_size} bytes")


if __name__ == "__main__":
    main()
