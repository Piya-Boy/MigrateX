# Brand Image

`logo-56.png` is the sidebar logo, embedded into the binary by `src/ui/navigation/mod.rs` and drawn at 28px (`.sb-brand img` in `Main.dc.html`).

| File | Built from | Script | SHA-256 |
|---|---|---|---|
| `logo-56.png` | `Icon.png` (repository root, 1254×1254 RGBA; byte-identical to the mockup's `/_blob/142d91e71307dd2acfe0c1a7a80faa8f`, SHA-256 `2eca2466a347…`) | `scripts/brand/logo.ps1` (Windows GDI+, high-quality bicubic) | `e42fd954d454ccc5f409c5df880339ed038485708d2a1b9327c448834af0ea38` |

56px covers the 28px logo at 2x; the app samples it down with mipmaps at 1x. The script writes the same bytes on each run; after changing `Icon.png`, run it again and update the hash.
