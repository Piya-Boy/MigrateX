# Package Configuration (`PackageCfg.dc.html` in the wizard, `Main.dc.html`)

Compared 2026-12-09.

**Edge reference.** The `Main.dc.html` board on the Package step, rendered by Edge (`board_probe.py --replace "page: 'dashboard', step: 'start'" "page: 'migration', step: 'package'"`). The fourteen items Select recommended picks are seeded on their recommended methods (`--replace "sel: {}, methods: {}, depDec: {}" "sel: { … }, methods: { … }, depDec: {}"`), with a passphrase seeded into `pkg`, in two states:
- `pass: 'abcdefghijklmn'` (14 characters, Acceptable): probe boxes at 1464 and 984;
- `pass: 'abcde-fghjk-mnpqr-stuvw-xyz23'` (29 characters, Strong, the length Generate produces): screenshots, Light and Dark.

**App capture.** The app at 1440×900 and 96 DPI, driven by `capture.ps1` through the earlier steps as for `deps.md`, then Approve all required, Continue, and Generate (`capture.ps1` cannot type).

**Measurement.** The probe at a 1464px viewport gives the app's 1152px page; at 984 it gives the 672px minimum. Screenshots are taken at 1440 and compare the page area (1152×760 from the top of the stepper). `diff.ps1 -Threshold 16` marks text antialiasing only (Edge draws ClearType fringes, egui grayscale), 4.8% of the pixels in Light and 4.9% in Dark, with the seeded stepper below: inputs, selects and their arrows, the meter, the checkbox, and tiles do not differ. Badges match; their 12px glyphs sat 1px low until the `Inline` fix in `components.md` (rows 440 to 451, as Edge). The 29 bullets span x 29 to 238 in the app and 30 to 238 in Edge. Unit tests in `src/ui/pages/migration/mod.rs` pin the probe's boxes on the fixture.

| Region | Size and position (Edge) | Color | Result |
|---|---|---|---|
| `.ph` | Title and subtitle, no actions | Match | Match |
| `.split` | 816 + 320 with 16 between at 160; one column at a window of 1100 or less, the summary last (894 at 672) | Match | Match |
| Package card | 816 × 242: Package name (input 782 × 32 at 237, help "Saved as ….mxpkg in the package store."); `.g2` Structure and Compression 384 each, 14 apart, stacked at 672 (two 320px columns need 654) | Match | Match |
| Encryption card | 816 × 212 at 418; header 38 with the 24px lock tile, "Always on" at the right; the AES-256-GCM and Argon2id text on two lines; passphrase input 602.25 wide, Show 60.64, Generate 103.11, 8 apart; `.meter` four 192.5 bars at 587; help at 597 | Match | Match within 0.05 |
| Secrets card | 816 × 122 at 646; `.chk` with the bold title and the `.t-sub` note in `text2`, 54 high | Match | Match |
| Summary | 320 × 275: `.kv` with 110px labels, rows 28 apart from 224; "AES-256-GCM + Argon2id" on two lines; Secrets badge 1px down in a 21px row; "est." on the value's baseline at 1033.11 | Match | Match within 0.5 |
| `footer.foot` | "Enter a package name and a passphrase of at least 12 characters." until both hold (`stepGate`) | Match | Match |

### Findings

- **Nothing writes the passphrase to disk.** eframe persists egui's memory, but `TextEditState` serializes only the cursor (its undo history is `serde(skip)`); `App::save` stores the theme and Dashboard layout; Save draft only shows its toast. `a_masked_passphrase_is_not_copied` shows Select all and Copy in the masked field emit no command holding the text, and that Show lets it copy.

- **The passphrase stays in the page's state** (`MigrationPage.package`), never in the workspace's DTOs, an intent, a notice, or a log. Its buffer is `Zeroizing`, reserved at 1024 bytes (256 characters in any script) so typing does not reallocate, cleared before a generated one replaces it, and dropped (cleared) on New Migration. `Debug` prints `Draft(..)`.
- **The field is masked by the app's layouter.** A custom layouter replaces egui's, which is where egui draws a password's bullets, so `form::Input::password` masks in its own layouter as well as setting egui's password mode (no copying, announced as a password). Show reveals it; leaving the step hides it again, as the mockup's component state resets.
- **Generate uses the operating system's secure generator.** The mockup draws four words from twelve and two digits with `Math.random` (about 21 bits). `package_crypto::generate_passphrase` draws 25 symbols from a 31-character alphabet without look-alikes, by rejection sampling, in five hyphenated groups (about 124 bits), e.g. `k7mq2-x9frt-…`. The toast is the mockup's warning; if the system cannot produce random data, an error toast says so and the field is unchanged.
- **One length rule.** The gate and the meter count characters, as `Passphrase::new` does with `MIN_PASSPHRASE_CHARS`; the mockup counts UTF-16 units. Twelve Thai characters pass; eleven emoji do not.
- **The Encryption text is built from the Argon2 parameters the package is sealed with** (`ARGON2_MEMORY_KIB`, `ARGON2_PASSES`, `ARGON2_LANES`), so it cannot drift from them.
- **Including secrets asks first.** Checking the box opens "Include private keys and credentials?" with a danger "Include secrets"; only that turns it on. Unchecking applies at once.
- **`migration::split`** now lays out both Scanner and Package Configuration (refactor commit first).

### Deviations

- PLACEHOLDER: steps 15 and 16 (8 since `backup.md`, 9 since `transfer.md`, 10 since `validate.md`, 11 since `preview.md`, 12 since `conflicts.md`) stay marked empty states with Continue disabled ("This step is not built yet.").
- The generated passphrase's form (above): stronger than the mockup's word list; nothing on screen changes, since the field is masked.
- The gate also refuses a name the help marks invalid (Windows' reserved characters, and control characters); the mockup's `stepGate` checks only that it is not blank.

### Approximations

- `<b>` and labels render in egui's Inter with grayscale antialiasing; Edge uses ClearType. Glyph edges differ, positions do not.
- The summary card is not sticky (`position:sticky;top:0`): at 1152 the page scrolls a few pixels at most, at 672 the summary is last.
- egui keeps its own undo copies of a text field, outside the cleared buffer; a passphrase over 1024 bytes (at least 256 characters) reallocates and leaves its old buffer uncleared. Both are in memory only and never logged (`SECURITY.md` §17: "Protect sensitive in-memory data where practical").
- "5 (by category)" for One part per category is the mockup's fixed count, not counted from the selection.

### Not Compared

- The Secrets card below the 760px crop by screenshot: its boxes are pinned by `package_matches_edge_at_1152`.
- The Include secrets dialog against Edge's: it uses the shell's modal, compared in `main-shell.md`.
- Hover and focus rings.
- The stepper's completed steps: the Edge seed starts at `maxStep: 0`, so Diagnostics to Dependencies render dimmed there (and fill most of the difference mask in both themes), while the app reached the step through them. The stepper is compared in `new-migration.md`.

### Hand-offs

- The engine reads the settings from `MigrationPage.package` when the job is confirmed, through `Passphrase::new`; the passphrase must not be copied into a DTO on the way.
- Name validation here mirrors the mockup; the package store must still refuse reserved names (`CON`, `NUL`, …) and trailing dots or spaces when it creates the file.
- Save draft, once it stores anything, must leave the passphrase out: it lives only in memory until the package is sealed.
