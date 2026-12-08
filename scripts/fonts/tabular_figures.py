"""Build `assets/fonts/InterTabularFigures.ttf` from `assets/fonts/InterVariable.ttf`.

The mockups set `font-variant-numeric:tabular-nums` on numbers (`.stat b`, `.t-num`,
`.tbl .num`). Inter's `tnum` feature swaps every character it covers for its `.tf` glyph:
the digits (a fixed advance, and the tabular `1` has a foot), and also the hyphen, space,
punctuation, brackets and math signs, which get fixed advances of their own. egui's
shaper applies no optional OpenType features, so this script freezes the feature: it maps
each of those characters straight to its `.tf` glyph and drops every other glyph. Private
use code points (Inter's `.case` forms) are left out: text never holds them. The app puts
the result in front of Inter for tabular text; characters it lacks fall back to Inter.

The variable `wght` axis is kept. The output is reproducible: run it again after updating
Inter, then update the SHA-256 in `assets/fonts/README.md`.

Usage: python scripts/fonts/tabular_figures.py  (needs fontTools, `pip install fonttools`)
"""

import hashlib
import pathlib

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "fonts" / "InterVariable.ttf"
OUTPUT = ROOT / "assets" / "fonts" / "InterTabularFigures.ttf"
FAMILY = "Inter Tabular Figures"


def tnum_mapping(font: TTFont) -> dict[str, str]:
    gsub = font["GSUB"].table
    mapping: dict[str, str] = {}
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag != "tnum":
            continue
        for index in record.Feature.LookupListIndex:
            for table in gsub.LookupList.Lookup[index].SubTable:
                mapping.update(getattr(table, "mapping", {}) or {})
    return mapping


def is_private_use(code: int) -> bool:
    return 0xE000 <= code <= 0xF8FF


def main() -> None:
    font = TTFont(SOURCE, recalcTimestamp=False)
    mapping = tnum_mapping(font)
    cmap = dict(font.getBestCmap())
    codes = sorted(
        code for code, glyph in cmap.items() if glyph in mapping and not is_private_use(code)
    )
    print("tabular:", " ".join(f"U+{code:04X}" for code in codes))
    for table in font["cmap"].tables:
        if not table.isUnicode():
            continue
        for code in codes:
            table.cmap[code] = mapping[cmap[code]]

    options = subset.Options()
    options.layout_features = []
    options.name_IDs = ["*"]
    options.notdef_outline = True
    options.glyph_names = True
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=codes)
    subsetter.subset(font)

    name = font["name"]
    for record in name.names:
        if record.nameID in (1, 16):
            record.string = FAMILY
        elif record.nameID == 4:
            record.string = FAMILY
        elif record.nameID == 6:
            record.string = FAMILY.replace(" ", "")
    font.save(OUTPUT)
    digest = hashlib.sha256(OUTPUT.read_bytes()).hexdigest()
    print(f"{OUTPUT.name} {OUTPUT.stat().st_size} bytes sha256 {digest}")


if __name__ == "__main__":
    main()
