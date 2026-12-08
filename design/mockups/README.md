# UI Mockups

Approved screen designs for MigrateX, exported 2026-12-07 from the owner's design canvas "MigrateX Desktop UI" (claude.ai artifact, private to the owner).

## How to Use

- These files are design-canvas sources, not standalone pages. They load a runtime that is not included, so they do not render in a browser.
- `shared.css` is the shared stylesheet the files link as `/_blob/481e2c95a8e13334effbde3bb59824e5`. Recovered 2026-12-08 from the canvas artifact's assets; SHA-256 `1221b11c283d0292958fb8c1a134b4c5f47d7c8a7ec524a6da8c92b775ab55a3` with LF line endings. Its values apply wherever `DESIGN.md` §4.1–§4.4 is silent, and its dark secondary text (`slate-300`) wins (Q-002, `DESIGN.md` §4.5).
- Read them for layout, page structure, widget inventory, copy text, states, and interactions.
- Take colors, spacing, radii, and type scale from `DESIGN.md` §4 (Design Tokens), which includes the `shared.css` tokens (§4.5). Inline `style` values in a mockup are part of its design: port them as theme constants, never as literals in a screen file.
- Fonts: Inter (UI), Noto Sans Thai (Thai text), JetBrains Mono (code and paths).
- Icons: Lucide, referenced as `<dc-import name="Icon" n="<lucide-name>">`.
- Mockup data is simulated. Never ship it as real data (`DESIGN.md` §11).
- If a mockup conflicts with `DESIGN.md`, do not guess: raise it in `QUESTIONS.md` (`AUTONOMOUS_MODE.md` §4.4).

## Screens

| File | Screen |
|---|---|
| `Main.dc.html` | Interactive app shell: sidebar, navigation, theme switching |
| `Dashboard.dc.html` | Dashboard with customizable widgets |
| `Icon.dc.html` | App icon |
| `NewMigration.dc.html`, `Diagnostics.dc.html`, `Scanner.dc.html`, `Items.dc.html`, `Methods.dc.html`, `Deps.dc.html` | Migration flow: setup, diagnostics, scan, item selection, method selection, dependency review |
| `PackageCfg.dc.html`, `BackupCfg.dc.html`, `TransferCfg.dc.html`, `Validation.dc.html`, `Preview.dc.html`, `Conflicts.dc.html`, `Confirm.dc.html` | Migration flow: configuration, validation, preview, conflicts, confirmation |
| `Progress.dc.html`, `Verification.dc.html`, `Results.dc.html`, `Recovery.dc.html` | Migration flow: execution, verification, results, recovery |
| `Devices.dc.html`, `DeviceDetails.dc.html`, `Discovery.dc.html` | Devices |
| `Jobs.dc.html`, `Packages.dc.html`, `Reports.dc.html`, `Plugins.dc.html`, `Notifications.dc.html`, `Settings.dc.html` | Other pages |

`canvas.json` holds the board layout of the canvas.
