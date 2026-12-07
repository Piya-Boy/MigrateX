# Vendored Fonts

Fonts named in `DESIGN.md` §4.2 and `design/mockups/README.md`, embedded into the binary by `src/ui/theme/fonts.rs`. All are licensed under the SIL Open Font License 1.1; each license file sits beside its font.

Downloaded 2026-12-08 over HTTPS from each project's official GitHub release. The releases publish no checksums, so the SHA-256 below records the vendored file, not an upstream value.

| File | Upstream file | Release | SHA-256 |
|---|---|---|---|
| `InterVariable.ttf` | `InterVariable.ttf` | [rsms/inter v4.1](https://github.com/rsms/inter/releases/tag/v4.1) (2024-11-16) | `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf` |
| `NotoSansThai-Variable.ttf` | `NotoSansThai/full/slim-variable-ttf/NotoSansThai[wght].ttf` | [notofonts/thai NotoSansThai-v2.002](https://github.com/notofonts/thai/releases/tag/NotoSansThai-v2.002) (2023-09-26) | `cef8281e571a67a9c9e3f8d62af58e76902d3bd59f7206bcf78712c7cd23c9fe` |
| `JetBrainsMono-Variable.ttf` | `fonts/variable/JetBrainsMono[wght].ttf` | [JetBrains/JetBrainsMono v2.304](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) (2023-01-14) | `662a196d58f1183bf2d77428b6d5283fe3f45161ab021bea4036bc98e5cac016` |

| License file | Font |
|---|---|
| `Inter-LICENSE.txt` | Inter |
| `NotoSansThai-OFL.txt` | Noto Sans Thai |
| `JetBrainsMono-OFL.txt` | JetBrains Mono |

Only the upright variable fonts are vendored: the mockups use weights 400, 500, and 600 and no italics. Each has a `wght` axis with default 400.

To update a font: download from the official release, replace the file, update this table, and run `cargo test` (`ui::theme::fonts` tests check the weight axis and Thai shaping).
