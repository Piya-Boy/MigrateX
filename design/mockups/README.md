# UI Mockups

Approved screen designs for MigrateX, exported 2026-12-07 from the owner's design canvas "MigrateX Desktop UI" (claude.ai artifact, private to the owner).

## How to Use

- These files are design-canvas sources, not standalone pages. They load a runtime and a shared stylesheet that are not included, so they do not render in a browser.
- Read them for layout, page structure, widget inventory, copy text, states, and interactions.
- Take colors, spacing, radii, and type scale from `DESIGN.md` §4 (Design Tokens). Do not copy ad-hoc values from the mockups.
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
