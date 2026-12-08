# Transfer Configuration (`TransferCfg.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Transfer step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'transfer'"`), with the fourteen items Select recommended picks seeded on their recommended methods. Two states: no method (`freshW().transfer`), and LAN chosen (`--replace "transfer: { method: ''" "transfer: { method: 'lan'"`).

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `backup.md`, then Continue on Backup and a click on LAN.

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper), LAN chosen. `diff.ps1 -Threshold 16` marks 6.0% of the pixels in Light and 6.4% in Dark: text antialiasing (Edge draws ClearType fringes, egui grayscale; this page is mostly text), icon stroke edges (`components.md`), badge glyphs 1px lower (below), and the seeded stepper. Option borders, tiles, checkboxes, the range, and the callout match. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title and subtitle with the destination in bold; no actions (`page_title`) | Match | Match |
| Methods (`.g2`, `minmax(340px,1fr)`) | Three 373.33 columns 16 apart at 1152, rows 120 high (each as tall as its tallest) at 160 and 296; one column of 86 at 672 | Match | Match within 0.02 |
| `.opt` | 32px tile (`ok` when chosen), the bold name with its status badge 15 from the right edge, the `.t-sub` text and `.t-cap` detail 3 apart; unavailable ones at opacity .55 and not clickable | Match | Match |
| Options card | 1152 × 294 at 436 (LAN): two `.chk` 14 apart, the bandwidth field 420 wide (label "Bandwidth limit: Unlimited", the range 416 inside its 2px margin, the help), the TLS callout 1118 × 44 | Match; the range keeps its light track in Dark, as Edge does (zoomed crop) | Match |
| `footer.foot` | "Choose a transfer method." until one is chosen (`stepGate`) | Match | Match |

### Findings

- **Availability comes from the devices.** External SSD and NAS: the first storage drive or share, online. LAN: the destination online on LAN or Wi-Fi. Wi-Fi: the destination online. Direct: the destination's connection is Direct. Cloud: off, since Settings → Connections is not built (`CLOUD_ENABLED`); the mockup's default is off and cloud is never required. An unavailable method cannot be picked, as the mockup's `disabled`.
- **`destination_device` and `storage_device`** now serve Backup and Transfer alike (`migration/mod.rs`).
- **Badge glyphs sit 1px lower than Edge's** in 12px `.badge` (here and in Package Configuration's "Always on"): the text box is placed 2.5px into the 20px badge and lands on the lower pixel. Buttons are not affected (their glyphs end on Edge's baseline). The fix is in the shared `Inline` component and must be re-checked on every page, so it is a separate roadmap item.

### Deviations

- PLACEHOLDER: steps 10 to 16 stay marked empty states with Continue disabled ("This step is not built yet.").
- PLACEHOLDER: the Cloud method stays unavailable until Settings → Connections can enable a provider.
- The mockup's method grid is `role="group" aria-label="Transfer method"`; the app announces each option but not the group label (as the seg in `deps.md`).

### Approximations

- Badge text 1px low (above).
- The NAS detail names the mockup's share `\\NAS-DS920\migratex`; the device registry does not report share paths yet.

### Not Compared

- Hover and focus rings; dragging the range (its geometry and the snap to 50 MB/s steps are tested).
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`, so Diagnostics to Backup render dimmed there, while the app reached the step through them. The stepper is compared in `new-migration.md`.

### Hand-offs

- The engine takes `MigrationPage.transfer` when the job is confirmed: the method, SHA-256 verification, resumable checkpoints, and the bandwidth limit (0 unlimited).
- The TLS 1.3 short-code confirmation the callout promises belongs to the transfer adapter and the pairing flow (`SECURITY.md`).
