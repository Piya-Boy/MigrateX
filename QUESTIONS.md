# Open Questions

Questions the autonomous loop could not decide alone (`AUTONOMOUS_MODE.md` §4).

To answer: write your decision under `Answer:` and leave the entry where it is. The next iteration applies the answer and moves the entry to `Resolved`.

## Open

### Q-034 — Where is the passphrase asked when a stored package is validated?

- Raised: 2026-12-23
- Trigger: §4.5 (no approved screen has this prompt)
- Blocks: marking a package with encrypted files Valid. Its unencrypted files are still checked.
- Context: the Packages page's Validate has no passphrase field, so encrypted files can only be checked for their length. Such a package stays Unverified.
- Question: (a) a small dialog with one passphrase field when the package has encrypted files; (b) leave it: they are checked at restore, which needs the passphrase anyway; or (c) something else you name?
- Recommendation: (a). The user can then find a damaged package before the source PC is gone.

### Q-033 — May a migration start while dependencies were not checked?

- Raised: 2026-12-23
- Trigger: §4.5 (no document says; it changes what the user approves)
- Blocks: enabling Start in the local workspace.
- Context: `SPEC.md` §8 requires detecting dependencies and §11 step 8 reviewing them before a migration, so (a) departs from the specification until detection exists. Dependency detection is Deferred (item 8), because only application-specific strategies would declare requirements. The local workspace therefore shows "Not checked", and Start refuses with "dependencies not checked", so as planned Start can never be enabled in Phase 1.
- Question: (a) allow Start, with Final Confirmation keeping "Dependencies: Not checked" and its acknowledgement box naming that; (b) keep Start refused until detection is built, which means taking item 8's detection out of Deferred; or (c) something else you name?
- Recommendation: (a). The user is told plainly before approving, and the methods offered today (settings export/import and manual) install nothing.

### Q-032 — Where does the user approve a finding that could not be read again?

- Raised: 2026-12-23
- Trigger: §4.5 (no approved screen has this control)
- Blocks: packaging an item carried over from an earlier scan. It is refused today; scanning again, once the area can be read, also clears it.
- Context: the model lets the user approve such a finding (`ScanSnapshot::approve`), and no screen offers it.
- Question: (a) no approval in Phase 1: the item is refused and the note says to scan again; or (b) an "Use the earlier reading" button in the item's detail drawer on Choose Items?
- Recommendation: (a). It never packages something that could not be read now.

### Q-031 — Where does the user reset a damaged backup list?

- Raised: 2026-12-23
- Trigger: §4.5 (no approved screen has this control)
- Blocks: offering `BackupStore::reset` in the app. The reset itself is built.
- Context: when the list of backups is damaged it cannot be read, and restores that need a new backup are refused. Reset starts an empty list and needs a confirmation. It deletes no backup file, and a rollback still reads a job's originals from the job's own folder, but the older backups are no longer listed and no retention period applies to them.
- Question: (a) a "Reset backup list" button shown on Packages > Storage, under Backups, only while the list is damaged; or (b) somewhere else that you name?
- Recommendation: (a). It sits with the backups it is about and is hidden otherwise.

### Q-030 — Where does a plugin come from, and how is it checked before install?

- Raised: 2026-12-23
- Trigger: §4.3 (no document says)
- Blocks: the plugin install step, and so launching any plugin.
- Context: `PRD.md` §8.12 asks for "approved plugin sources", `ARCHITECTURE.md` §13 gives the lifecycle from Discovery to Removal, and `SECURITY.md` §9.4 requires verifying source, identity and integrity and not trusting community repositories automatically. The mockup's "Available" tab lists plugins from publishers such as "Community · datakit", and the code trusts one only when its source is the official marketplace and its signature is valid. None of them defines a package format, where the marketplace is, or how a signature is made and checked.
- Question: (a) Phase 1 installs only plugins shipped inside MigrateX's own installer; (b) the user picks a local plugin file, shown as unverified, with its permissions approved first; or (c) an online catalogue with signed packages, which you would need to host and hold a signing key for?
- Recommendation: (a). It needs no download, catalogue or signing key, and everything installed has the same origin as the application. With (a), "Available" lists only what shipped with MigrateX: no community plugins and no updates apart from the application's own.

### Q-029 — Should pairing show a QR code?

- Raised: 2026-12-23
- Trigger: §4.1 (a crate that is not on the allowlist)
- Blocks: the QR render named in the pairing row. Pairing by the short code shown on both PCs is built and works without it.
- Context: drawing a QR code needs a crate. None is on `dependency-allowlist.txt`. If approved, the loop researches and vets one first and names it here before adding it.
- Question: (a) no QR code in Phase 1; or (b) approve researching one QR encoding crate?
- Recommendation: (a). It adds a dependency for a second way to do what the code already does.

### Q-028 — Where does the user change which role a paired device has?

- Raised: 2026-12-23
- Trigger: §4.5 (a control on an approved screen)
- Blocks: switching the app to the local workspace. An incoming pairing is stored as a source, which is wrong when the user starts from the new PC.
- Context: the role is set by who started the pairing, and nothing lets the user change it.
- Question: (a) ask "This PC is the old one / the new one" in the pairing dialog; or (b) a role selector on the device's details page?
- Recommendation: (b). It also corrects a wrong choice later, without pairing again.

### Q-027 — What should the two package figures say?

- Raised: 2026-12-23
- Trigger: §4.5 (changes approved wording and figures)
- Blocks: enabling Start in the local workspace (the user would approve a statement that is not true). Everything else continues.
- Context, encryption: Final Confirmation reads "<name>, encrypted", as `Confirm.dc.html` does. Only entries that may hold a secret are encrypted, which is what `SECURITY.md` §6.1 and `SPEC.md` ("Encrypted sensitive payloads") require; the rest of the package is readable. `PackageCfg.dc.html` says in its subtitle "It is encrypted automatically", and in its Encryption card "Sensitive package data is encrypted".
- Context, size: the Package step's "Data size" and estimate still count items installed by hand, which put nothing in the package. Q-022's answer named only Preview and Final Confirmation, and a test holds this figure to the mockup's 182.3 GB.
- Question 1: (a) make both texts say what this run really encrypts, for example "<name>, secrets encrypted" or "<name>, not encrypted" when it has none; or (b) encrypt every file, which means always asking for a passphrase?
- Question 2: should the Package step's size, estimate and number of parts leave out items installed by hand, as Q-022 (a) does: (a) yes, or (b) no?
- Recommendation: 1 (a) and 2 (a).

### Q-026 — Where does the receiving computer approve and run a restore?

- Raised: 2026-12-23
- Trigger: §4.5 (no approved screen has this path)
- Blocks: restoring a received or imported package from the app, so also offering to copy Git's settings (`FileBased`). The restore engine, the backups and their rules continue without it.
- Context: Q-019 says a received package "never restores without the usual approval". The usual approval is the wizard's Preview and Final Confirmation, and the wizard starts from a scan of this computer's source. The Packages page offers Import, Validate and Export; no mockup has a way from a package to a restore.
- Also decided by the answer: with (a), the receiving computer has neither the job nor its Backup step, so whose backup settings apply there.
- Question: (a) a "Restore" action on a package in the Packages page, opening Migration Preview, Conflict Resolution and Final Confirmation filled from the verified package, with this computer as the destination; (b) no restore on the destination: the controlling computer's wizard does everything through an agent on the destination (not designed or built yet); or (c) a screen or flow that you name?
- Recommendation: (a). It reuses three approved screens and adds one button, works with a USB drive as well as the LAN, and keeps the approval on the computer that is changed.

### Q-025 — Where does the user choose to receive a package?

- Raised: 2026-12-23
- Trigger: §4.5 (a control on an approved screen)
- Blocks: opening the transfer listener (port 47823) from the app. The listener itself can be built without a control.
- Context: Q-019 opens the port "only while the user has chosen to receive". No mockup has that choice. Settings → Connections → Destination agent has "On demand", "Installed service" and "Manual only", which say how the agent is started for a migration; none says that this PC takes a package now.
- Question: (a) a second switch, "Receive a package", beside "Allow this PC to be found", off at every start; (b) let "Allow this PC to be found" also open the port; or (c) something on another screen that you name?
- Recommendation: (a). Being found, and pairing, then stay separate from taking files. It is one switch the mockup does not have.

### Q-024 — When may this computer ask paired devices whether they are there?

- Raised: 2026-12-23
- Trigger: §4.3 (Q-021 covers announcing and accepting; no document says when this computer connects out on its own)
- Blocks: showing paired devices as Online in the local workspace. Answering their probes is built and follows the switch.
- Context: `ConnectionMonitor` connects to port 47822 of each paired device's stored address. It sends nothing but the pinned TLS handshake, which shows that device this computer's certificate.
- Question: should the probes run (a) only while "Allow this PC to be found" is on; (b) while the Device Manager page is open; or (c) whenever the app runs?
- Downside of (a): with the switch off, every paired device shows Offline, even right after pairing one. Choosing devices blocks an offline source or destination, so the source PC must also turn the switch on before it can pick a destination.
- Recommendation: (a), accepting that downside. One switch then means all of MigrateX's own network traffic apart from actions the user takes.

## Resolved

### Q-023 — When is the package file written, and what happens to packages nobody uses?

- Raised: 2026-12-22
- Trigger: §4.4 and §4.6 (no document says; MigrateX would write user data to disk, and replacing or removing a package deletes files)
- Blocks: item 16, writing and checking the package in the local workspace, and so Start.
- Context: the mockups say a package is "Saved as <name>.mxpkg in the package store" (Settings > Storage, default `E:\MigrateX`), and Validate checks its hashes and encryption. So the file must exist when Validate runs, before Final Confirmation, possibly holding encrypted secrets. Every wizard run starts with the same default name. The writer never overwrites.
- Question: (a) write at Validate into a new folder in the package store, adding a number when the name is taken; when that run is replaced or abandoned, remove only the folder MigrateX itself wrote for it; keep the packages of started migrations. (b) the same, but remove nothing: every validation leaves a package the user deletes from the Packages page. (c) write only after Final Confirmation, so Validate keeps checking contents alone and the written file is checked before the restore.
- Recommendation: (a). The approved Validate screen then tells the truth, and unused packages, secrets included, do not pile up. It removes only what the same run created.
- Answer (owner, 2026-12-22): "ทำตามที่แนะนำทุกข้อ" — per the recommendation: (a).

### Q-022 — Should "Data to write" count items that carry no data?

- Raised: 2026-12-22
- Trigger: §4.5 (changes figures on approved screens)
- Blocks: one point of the local jobs row (size totals). The rest of that row continues.
- Context: Migration Preview and Final Confirmation count every selected item not set to Skip, as the mockups do, so an item installed by hand counts too, although its method says "No automatic change". With the sample data that is 9.3 GB of 182.3 GB. With this computer's real data, installed applications offer only that method, so the figure would be mostly their install size, none of which is written.
- Question: should those two screens (a) leave out items installed by hand; (b) also leave out "Reinstall + restore settings", which writes settings but not the application's size; or (c) stay as the mockups are?
- Recommendation: (a). It is certainly right for manual installs. A reinstall's settings size is not known separately, so (b) would understate it. The selection total on the Items step stays as it is.
- Answer (owner, 2026-12-22): "ทำตามที่แนะนำทุกข้อ" — per the recommendation: (a).

### Q-021 — When may this computer announce itself and accept connections?

- Raised: 2026-12-22
- Trigger: §4.3 (`SECURITY.md` §5 requires pairing but no document says when this computer listens)
- Blocks: item 16, local workspace announcing, pairing and connection status.
- Context: discovery (mDNS), pairing on port 47821 and presence probes on port 47822 are built, and nothing starts them yet. Announcing puts this computer's name on the local network; accepting opens a port and may raise a Windows Firewall prompt.
- Question: should MigrateX announce and accept (a) only while the user has turned on "Allow this PC to be found", off at every start; (b) whenever the Device Discovery page is open; or (c) whenever the app runs?
- Recommendation: (a). Nothing is exposed without the user asking, and presence answers only paired devices while it is on. It needs one switch on the Discovery page, which the mockup does not have, so approving (a) also approves adding it.
- Answer (owner, 2026-12-22): "ทำตามที่แนะนำทุกข้อ" — per the recommendation: (a), with the switch on the Discovery page.

### Q-020 — Which application gets the first file-based strategy?

- Raised: 2026-12-22
- Trigger: §4.5 (product scope: no document names an application) 
- Blocks: roadmap item 13, "Other methods". Q-015 decided how file-based items work: a strategy declares an application's file locations. Its first step is such a strategy, and item 7's application-specific strategies are Deferred because no Phase 1 document names an application.
- Question: which application should be first?
- Recommendation: Git for Windows, user configuration only: `%USERPROFILE%\.gitconfig` and `%USERPROFILE%\.config\git\` (locations to be verified against Git's documentation before use). Small text files, the same paths on every Windows PC. Credential files (`.git-credentials`) are never collected, and a `.gitconfig` value that looks like a secret is treated as sensitive.
- Answer (owner, 2026-12-22): "ทำตามที่แนะนำทุกข้อ" — per the recommendation: Git for Windows, user configuration only.

### Q-019 — What wire protocol does LAN transfer use?

- Raised: 2026-12-22
- Trigger: §4.1 (a network protocol no document specifies)
- Blocks: roadmap item 11, "LAN, Wi-Fi, Direct PC-to-PC, bandwidth limit", and the rows that need the destination over the network (item 8, destination status).
- Context: the pinned mutual TLS 1.3 channel, pairing, discovery and presence probes exist. `SPEC.md`, `PRD.md`, `ARCHITECTURE.md`, `SECURITY.md` and `docs/adr/` name the transfer methods, pause/resume and "validate protocol messages" (`SECURITY.md`), but no framing, message set, acknowledgement or resume rule.
- Question: (a) Which framing and messages? (b) Who listens, and on which port? (c) How does an interrupted transfer resume, and when is it complete?
- Recommendation: (a) over the pinned TLS stream, one frame = 4-byte big-endian length (at most 1 MiB, checked before reading) + 1-byte type; control frames are JSON through `serde_json` (offer: package name, size, SHA-256; accept with offset, or refuse with a reason; done; result), data frames are raw bytes of the already encrypted package. No new crate. (b) The destination listens on its own port 47823, only while the user has chosen to receive, accepts only paired fingerprints and one transfer at a time; a received package never restores without the usual approval. (c) The receiver answers an offer with the length it already holds for that SHA-256, after writing to a temporary file; the sender continues from there; the receiver acknowledges only after the whole file's SHA-256 matches, then renames it into place.
- Answer (owner, 2026-12-22): "ทำตามที่แนะนำทุกข้อ" — per the recommendation, (a), (b) and (c).

### Q-004 — Plugin runtime and protocol

- Raised: 2026-12-08
- Trigger: §4.1 (a plugin runtime or protocol, and a crate not on the allowlist; `CLAUDE.md`: "No new language, UI framework, plugin runtime/protocol, or major dependency without approval")
- Blocks: roadmap item 15's runtime host and protocol (slice `Blocked`). The permission model does not depend on it and continues.
- Context: `ARCHITECTURE.md` §13 and `SECURITY.md` §9.3 list three runtime types: native Rust, WebAssembly, and external processes using JSON-RPC over stdio. They require isolated storage, declared permissions checked before activation, and resource limits "where the runtime allows". Candidates (crates.io, checked 2026-12-08; none vetted or added):
  - WebAssembly: `wasmtime` 51.0.1 (github.com/bytecodealliance/wasmtime), a JIT compiler with fuel and memory limits; large, with many dependencies. Or `wasmi` 2.0.5 (github.com/wasmi-labs/wasmi), an interpreter with fuel metering; smaller and slower.
  - External processes: `std::process` with JSON-RPC over stdio needs no new crate beyond `serde_json`, which is pre-approved but waits for its age gate (1.0.157 on or after 2026-12-10). This is the same date item 9 waits for.
  - Native Rust plugins: loading a dynamic library needs `unsafe` and a crate such as `libloading`, and cannot be sandboxed. Compiled-in plugins need no runtime, but third parties cannot ship them.
- Question: Which runtime types does Phase 1 support? (a) External processes only (JSON-RPC over stdio, OS-level limits), (b) also WebAssembly, and with which crate, or (c) also native dynamic libraries?
- Recommendation: (a) for Phase 1. It needs no new crate beyond the pre-approved `serde_json`, and the process boundary isolates a plugin from MigrateX's memory. Native Rust plugins would be compiled-in only. Add WebAssembly later with `wasmi`, if sandboxed in-process plugins are needed. Leave native dynamic libraries out, since they cannot be isolated.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — proceed per the recommendation: (a) external processes only for Phase 1, JSON-RPC over stdio. No WebAssembly and no native dynamic libraries.

### Q-005 — PDF report export

- Raised: 2026-12-08
- Trigger: §4.1 (a crate not listed in `AUTONOMOUS_MODE.md` §2)
- Blocks: the PDF format of report export (item 14). CSV is done; HTML needs no crate; JSON waits for `serde_json` 1.0.157 (2026-12-10).
- Context: the Reports mockup offers PDF, HTML, JSON and "CSV (items only)", with PDF selected by default. `std` cannot write PDF. Candidates (crates.io, checked 2026-12-08; none vetted or added):
  - `pdf-writer` 0.15.0 (github.com/typst/pdf-writer), described as "A step-by-step PDF writer."
  - `krilla` 0.8.2 (github.com/LaurenzV/krilla), described as "A high-level crate for creating PDF files."
  - `printpdf` 0.13.1 (github.com/fschutt/printpdf), described as "Rust library for reading and writing PDF files".
  - `genpdf` 0.2.0 (git.sr.ht/~ireas/genpdf-rs), described as "User-friendly PDF generator written in pure Rust"; last updated 2021-06-17.
  - Descriptions are the crates.io ones. Font embedding, Thai text shaping and dependency counts were not checked for any of them; that is part of vetting the chosen crate.
  - Without a crate: print the HTML export to PDF with the system's browser or print dialog.
- Question: Should MigrateX write PDF itself, and with which crate? Or does PDF leave Phase 1, with users printing the HTML report to PDF?
- Recommendation: Leave PDF out of Phase 1 and make HTML the default format. The HTML report prints to PDF through any browser, and no new dependency is added. If native PDF is required, the owner picks a crate; vetting then checks that it embeds fonts and shapes Thai text, which the report needs.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: PDF leaves Phase 1. HTML is the default export format and prints to PDF from any browser.

### Q-006 — Where to show third-party license notices

- Raised: 2026-12-08
- Trigger: §4.5 (a change to an approved UI screen)
- Blocks: item 1 "License notices in the shipped app".
- Context: the exe embeds Inter, Noto Sans Thai and JetBrains Mono (SIL OFL 1.1, `assets/fonts/`) and Lucide icon paths (ISC, with Feather-derived icons under MIT, `assets/icons/Lucide-LICENSE.txt`). These licenses require their notices to go with the program. The Rust crates compiled in (egui, eframe, windows, sha2, aes-gcm and others; MIT or Apache-2.0, per `deny.toml`) carry the same duty. No approved screen shows licenses. The nearest is Settings, "About MigrateX" (version, stack, mode, data, "Copy version info"). No installer exists yet to ship a notices file.
- Question: Where should the license notices appear?
  - (a) A "Third-party licenses" button in Settings > About MigrateX that opens a scrollable dialog listing each component, its license and the full license text.
  - (b) A `THIRD-PARTY-NOTICES.txt` shipped beside the exe (and in the installer, later), with no UI.
  - (c) Both.
- Recommendation: (c). The dialog keeps the notices with the single exe even when it is copied alone. The file serves the installer and anyone reading without running the app. Crate notices would be gathered from each crate's license files at build time, without a new dependency, or with a tool you approve.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: (c) both. A "Third-party licenses" dialog in Settings > About MigrateX, and a `THIRD-PARTY-NOTICES.txt` beside the exe (and in the installer, later).

### Q-007 — Button label color on primary and danger fills: follow the render or the declared white?

- Raised: 2026-12-08
- Trigger: §4.4 (documents conflict, approved decision unclear)
- Blocks: nothing. Provisional default applied: the rendered mockup (labels in `text`). Changing it is one line in `ui::components::button::Kind::colors`.
- Context: `shared.css` declares white labels on `.btn-p` (`--on-primary`) and `.btn-d` (`#fff`). The rule `:is(.mx,.page) button{color:inherit}` is more specific, so the rendered mockups show the inherited `text` color instead: slate-900 in Light, slate-100 in Dark (`design/fidelity/components.md`). The owner asked for a 100% match with the mockups. `DESIGN.md` §4.1 and §9 ask for readable contrast; no document gives a numeric floor.
- WCAG contrast of the label (13px, weight 500), rendered vs declared:

  | Fill | Light, rendered | Dark, rendered | Declared white |
  |---|---|---|---|
  | Primary `#64748B` | 3.75 | 4.34 | 4.76 |
  | Primary hover (Light `#475569`, Dark `#7C8CA5`) | 2.36 | 3.12 | 7.58 (Light), 3.41 (Dark) |
  | Danger `#DC2626` | 3.70 | 4.41 | 4.83 |
  | Danger hover `#B91C1C` | 2.76 | 5.91 | 6.47 |

  WCAG 2.2 AA asks 4.5:1 for text this size.
- Question: Keep the rendered labels (exact match), or use the declared white on primary and danger fills (readable contrast, differs from the mockup render)?
- Recommendation: the declared white. It is what the stylesheet intends, it passes 4.5:1 everywhere except the Dark primary hover (3.41:1, a stylesheet value), and the rendered Light hover (2.36:1) is hard to read.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: the declared white on primary and danger fills.

### Q-008 — The mockup's prototype-only shell content

- Raised: 2026-12-08
- Trigger: §4.5 (approved UI screen content)
- Blocks: nothing. Provisional defaults applied; each is one line in `src/ui/navigation/mod.rs` or `src/ui/app_shell.rs`.
- Correction (2026-12-08): the brand image `/_blob/142d91e7…` (SHA-256 `2eca2466…`) is in the repository as `Icon.png`, byte-identical, since the documentation baseline. The first version of this question missed it. The sidebar now draws it (`assets/brand/logo-56.png`, built by `scripts/brand/logo.ps1`), so part (a) needs no answer.
- Context: the mockup shows content written for the design prototype: the `Simulated` badge ("Prototype: no real PC operations run"), the caption `MigrateX 0.9.2 · UI prototype`, `AC` initials on the application menu, and About and Quit texts that say the prototype simulates everything and does not close.
- Provisional: the badge, the caption (with the real version, `0.1.0`), and the `AC` initials stay as drawn, since the UI is not wired to the migration engine yet. About keeps the "simulated" sentence; Quit asks, then closes the app.
- Question: when the UI drives real operations, should the `Simulated` badge, the `UI prototype` caption, and the About sentence go, and what should the application menu show instead of `AC`?
- Recommendation: drop the three prototype texts when the first real operation ships, and show a user icon (there are no accounts) on the application menu.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: drop the three prototype texts when the first real operation ships, and show a user icon.

### Q-009 — Agent approval when the destination changes

- Raised: 2026-12-08
- Trigger: §4.5 (approved UI screen content)
- Blocks: nothing. Provisional behavior applied in `src/application/use_cases/choose_devices.rs` (`DeviceChoice::agent_approved`).
- Context: on New Migration the user approves starting the MigrateX Agent on the destination ("Start the MigrateX Agent on WORKSTATION-NEW?"). In the mockup the approval (`w.agent`) stays when the user then picks another destination (`setDst`), so Continue opens for a PC the user never approved. `SECURITY.md` and CLAUDE.md require explicit approval before the destination is modified.
- Provisional: the approval is stored with the destination it was given for; picking another destination shows "Not approved" and asks again. Picking the first one back restores it.
- Question: keep the approval tied to its destination, or follow the mockup?
- Recommendation: keep it tied to its destination; the dialog names one PC.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: the approval stays tied to its destination.

### Q-014 — Should Migration Progress report skipped items as restored?

- Raised: 2026-12-09
- Trigger: §4.5 (a change to an approved UI screen): `Progress.dc.html` (`jobItems`) gives an item set to Skip its share of the job, shows "Restoring …" on it, and logs "✓ … restored and hashed.". CLAUDE.md: "Never report partial success as full success."
- Blocks: nothing. The app keeps a skipped item in the job, for Results to list as Skipped, but leaves it out of Migration Progress's items, progress and log. The capture path skips nothing, so the screens match the mockup.
- Question: Keep skipped items out of the progress, or follow the mockup?
- Recommendation: Keep them out. Nothing is restored for them, and Results still lists them as Skipped.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: skipped items stay out of Migration Progress; Results lists them as Skipped.

### Q-013 — May "Choose the safest option" ever pick Overwrite?

- Raised: 2026-12-09
- Trigger: §4.5 (a change to an approved UI screen) and §4 ("Never weaken a security rule"): `Conflicts.dc.html`'s `safest` takes a conflict's first option when it offers none of Merge, Keep both and Keep destination (`|| c.opts[0]`). For a conflict that offers only Overwrite, a bulk button would then replace destination data the user never looked at. `SPEC.md` §12 and `ConflictResolution` say data is never overwritten silently.
- Blocks: nothing. The app leaves such a conflict unresolved, and the gate keeps counting it until the user picks. Every fixture conflict offers Keep destination, so the screens match the mockup.
- Question: Keep the safe behavior, or follow the mockup's fallback?
- Recommendation: Keep it. The button promises the safest option, and Overwrite is marked "Replaces data".
- Also (2026-12-09, Final Confirmation): the mockup keeps conflict resolutions when the destination changes (`w.conf`). The app forgets them, because they describe another destination's files, and the conflicts show as unresolved again. Recommendation: keep this too.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per both recommendations: "Choose the safest option" never picks Overwrite, and conflict resolutions are forgotten when the destination changes.

### Q-012 — What should Migration Preview say when backups are off?

- Raised: 2026-12-09
- Trigger: §4.5 (a change to an approved UI screen): `Preview.dc.html`'s Effects card always reads "Overwritten destination files are backed up first (see Backup Configuration).", but Backup Configuration lets the user turn backups of overwritten files off.
- Blocks: nothing. With backups off, the app shows "Overwritten destination files are not backed up: backups are off (see Backup Configuration)." with an Alert `warn` tile. With backups on (the default), it shows the mockup's line.
- Question: Keep this wording, or say it another way (for example, a link back to Backup Configuration)?
- Recommendation: Keep it. The preview is the user's last check before Conflicts and Confirm, and the mockup's line would promise a backup that will not be made.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: keep the backups-off wording and its Alert tile.

### Q-011 — Should a failed package validation hold the Validate step?

- Raised: 2026-12-09
- Trigger: §4.5 (a change to an approved UI screen) and §4.4 (documents conflict): `Main.dc.html` `stepGate('validate')` lets the step continue once validation is done, failed or not, while `Validation.dc.html`'s result callout says "Validation failed. Fix the failed check before continuing." and `SPEC.md` asks to validate compatibility before restore.
- Blocks: nothing. The app follows the mockup's gate; a run is reset when the selection, a method or a dependency decision changes, and counts only for the destination it validated, so Continue never rests on checks of something else.
- Question: Hold the Validate step on a failed check (footer: "Validation failed. Fix the failed check before continuing."), or keep the mockup's gate and refuse only at Final Confirmation?
- Recommendation: Hold it on the Validate step. The callout already tells the user to fix it first, and Preview, Conflicts and Confirm built on a package that cannot fit or failed its hashes are wasted steps. Final Confirmation should refuse it as well.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: hold the Validate step on a failed check, and refuse it at Final Confirmation.

### Q-010 — String literals in the architecture guard

- Raised: 2026-12-09
- Trigger: §4 ("Never weaken a security rule"): `tests/architecture.rs` enforces "no `unsafe` outside `src/platform/windows`" and the layer and crate boundaries; commit 3e89019 changed how it reads lines.
- Blocks: nothing. The change is merged; this asks the owner to confirm or revert it.
- Context: the Item Selection fixture holds the mockup's note "Copying the data directory is unsafe. Uses pg_dump / pg_restore…", and the guard flagged the word inside the string. The guard now blanks the contents of string literals on each line before matching (`without_strings`); char literals `'"'` and `'\"'` do not open a string. A unit test (`string_contents_are_not_code`) pins that `unsafe` in code after a string, or after those char literals, is still found. Known gaps of a line-based scan: a multi-line string's closing line is read as code (stricter, not weaker), and a raw string ending in a backslash, such as `r"C:\"`, hides the rest of its line. No such string exists in `src` today.
- Question: Keep the string-aware guard, or revert it and reword the fixture note (it would then differ from the mockup's text)?
- Recommendation: Keep it. A word in UI text is not unsafe code; the gaps need a raw string ending in a backslash followed by `unsafe` on the same line, which review would catch.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: keep the string-aware guard.

### Q-016 — How does the first pairing session establish mutual trust?

- Raised: 2026-12-14
- Trigger: §4.1 (a new network protocol: the pairing exchange is an application-layer protocol no document specifies)
- Blocks: roadmap item 4, slice "Pairing and certificate authentication" — its pairing-session part (real sockets, the code exchange, wiring the attempt limit). The TLS transport slice and the pairing primitives have landed; mDNS discovery, the QR render, persistence, and connection monitoring are separate and continue.
- Context: `SECURITY.md` §5.1 lists the mechanisms ("Secure Device Pairing", "QR Code Pairing", certificate-based authentication) but no flow. The approved Discovery mockup shows the UI: MigrateX generates an `XXX-XXX` code, both screens show one, the user compares, and "Codes match → pair" sets trust; the landed Discovery slice recorded "the pairing code is display-only (a real code exchange belongs to the agent, Q-003)". Q-003's answer (2026-12-13) picked the technology — `rustls` + `rcgen` with the `ring` provider — but not the exchange. Two facts make the flow a real decision. First, `pairing.rs`'s doc says "both sides derive it from fresh CSPRNG bytes and display it; the user checks the two screens match" — two independent CSPRNG draws never match, so as written the primitive cannot be the whole flow; something must carry the code. Second, `secure_channel` pins certificates, so at pairing time — when nothing is pinned yet — the first TLS session needs its own trust rule; its module doc defers exactly this to "the pairing session slice".
- Question: How does the first pairing session establish mutual trust? (a) The code travels over the pairing TLS session: one side generates and sends it, both display it, the human confirms on both, and only then are both certificates stored as paired. TLS protects the exchange from passive attack, but an active man-in-the-middle can relay the same code over its two sessions undetected — this matches `pairing.rs`'s stated threat model ("the code only has to defeat a casual 'wrong device' mix-up during the pairing window, not an active network attacker"). (b) The code is derived on both sides from the TLS 1.3 exporter of the pairing session (`export_keying_material`) and never transmitted: an active man-in-the-middle runs two sessions with different transcripts, so the derived codes differ and the human comparison catches it. The pairing TLS session uses a pairing-mode verifier that records the peer's certificate without trusting it; trust is stored only after the human confirms. (c) The QR carries the certificate fingerprint out-of-band (Q-003's context: "The QR code or a short code carries the certificate fingerprint"); it needs a QR render crate and, for scanning, camera access on desktop, and departs from the mockup's compare-codes flow.
- Recommendation: (b). It keeps the mockup's UI exactly — both screens show a code, the human compares, confirming pairs the devices — needs no new crate (rustls already exposes `export_keying_material`), and the code binds to the actual session, so an active man-in-the-middle fails the human comparison instead of relaying past it. `pairing.rs`'s doc comment is updated to the derivation design; its alphabet, display form, and constant-time `matches` stay. `AttemptLimit`'s shape follows the answer: under (a) it throttles guessed or replayed codes at the verifier; under (b) there is no typed code to guess, so it throttles repeated pairing attempts per peer address during the window.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: (b). The code is derived from the pairing session's TLS exporter and never transmitted; the human comparison catches an active man-in-the-middle. `pairing.rs`'s doc comment and `AttemptLimit`'s shape follow this answer.

### Q-017 — Which application names Phase 1's first file-based or application-specific strategy?

- Raised: 2026-12-15
- Trigger: §4.4 (a design decision the documents do not cover; Q-015's answer defers the concrete data to a strategy that no document names)
- Blocks: roadmap item 7's "Application-specific strategies" (Deferred) and, through it, item 13's "Other methods" slice, which Q-015's answer makes start with "item 7's first application-specific strategy plus the scan area". Items with no executor report `Waiting(method)`, so their job cannot finish — honest, but unfinished.
- Context: Q-015 (answered 2026-12-13) fixed the mechanism: strategies declare the file locations per application, collection becomes a new read-only scan area, and restore writes the destination's original paths under the restore approval with backup-before-overwrite. It left the concrete strategy unnamed, and no Phase 1 document names one: `SPEC.md` §7 lists "File-based migration" and `ARCHITECTURE.md` §6 lists a "File-based" strategy, but neither picks an application. The wizard's fixture items already offer file-based methods, so the UI promises a method that no executor serves today.
- Question: Which application should Phase 1's first strategy target — for example an editor, a browser, or a developer tool whose settings live in a known folder? Or does Phase 1 ship without file-based and application-specific migration, leaving those methods unsupported (reported `Unsupported`/`Waiting`, never silently skipped) until a later release names an application?
- Recommendation: ship Phase 1 without file-based and application-specific migration. Naming an application inside the loop would pick a product and its file locations without the owner, and the strategy's locations must be checked against that application's current documentation (RESEARCH.md). The rest of Phase 1 keeps its promise: such items show Unsupported with the reason, per `SPEC.md` §18.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: Phase 1 ships without file-based and application-specific migration; such items report `Unsupported`/`Waiting`, never silently skipped.

### Q-018 — Three product decisions that gate item 16's real-data wiring

- Raised: 2026-12-15
- Trigger: §4.1 (a crate not on the allowlist) and §4.4 (product behavior the mockups show but no document defines)
- Blocks: roadmap item 16. The code it needs now exists (queue with queued times, saved-queue rebuild, report writers), but three choices decide how the UI uses it. Q-007 to Q-014 already gate other parts of the same wiring.
- Context: (a) The Reports mockup's Generate button writes a file; `reporting::export` can write it, but nothing chooses where. A native save dialog needs a crate (for example `rfd`, checked only by name here, not vetted). A fixed or settings-chosen folder needs no crate, and `Settings` already holds a validated package-store path (`Intent::SetStorePath`). (b) The Job Center rows the mockup shows are "Browser profiles to WORKSTATION-NEW", "Documents archive to NAS". The real `MigrationPlan` has no title, so a real row needs a naming rule, e.g. "<n> items to <destination name>". (c) Rows show "Queued 14:20", which is the local wall clock. `std` has no local time; Windows `GetLocalTime` (windows-sys, already allowlisted) can supply it, or a crate such as `time` (already pulled in by rcgen, not allowlisted on its own).
- Question: (a) Where does a generated report go — a save dialog (which crate), a folder set in Settings, or a fixed folder under the user's documents? (b) What is a real job row's title? (c) How does the app read local time — Windows APIs, a crate, or keep showing UTC?
- Recommendation: (a) a fixed `MigrateX\reports` folder under the user's documents for Phase 1, shown in the toast, with a Settings field later; no crate. (b) "`<n>` items to `<destination name>`", the only facts a plan has. (c) Windows `GetLocalTime` behind the platform adapter; UTC stays in the exported reports so files stay unambiguous.
- Answer (owner, 2026-12-15): "ทำทั้งหมด" — per the recommendation: (a) a fixed `MigrateX\reports` folder under the user's documents, shown in the toast, Settings field later, no crate; (b) "`<n>` items to `<destination name>`"; (c) Windows `GetLocalTime` behind the platform adapter, UTC in exported reports.

### Q-015 — What does a file-based item package, and where does restore write it?

- Raised: 2026-12-13
- Trigger: §4.4 (a design decision the documents do not cover, and it crosses items: the scan (item 5), the strategy registry (item 7), the package format (item 9), and the restore engine (item 13))
- Blocks: roadmap item 13, slice "Other methods" (the file-based, reinstallation and application-specific executors). Nothing in Phase 1's real flow offers those methods today, so the variables executor and every other slice continue. The engine reports such items `Waiting(method)` with no outcome, so their job cannot finish — honest, but unfished work.
- Context: `SPEC.md` §7 lists "File-based migration" and `ARCHITECTURE.md` §6 lists a "File-based" strategy, but no document says what the source collects for such an item or where restore puts the files. The package builder refuses a file-based item (`UnsupportedMethod`): the scan snapshot holds applications (registry uninstall entries), environment variables and capabilities, but no file contents, and `CLAUDE.md` forbids modifying the source device, so collection must be a read-only operation like diagnostics. `SECURITY.md` §8 treats a package as untrusted input, so restore would have to re-derive every destination path from declared data, never from the archive's names alone. The generic strategies (item 7) offer only ConfigurationExportImport for variables and Manual for unrecognized applications; application-specific strategies are Deferred because no Phase 1 document names an application to handle. The wizard's fixture items do offer file-based methods, so the UI promise already exists.
- Question: (a) What should a file-based item's package entries hold: files a strategy declares per application (which un-defers part of item 7), a generic selection of well-known configuration folders, or something else? (b) Where does restore write them: the destination's original paths under the restore approval, or a root the user picks in the UI?
- Recommendation: (a) strategies declare the file locations per application — a generic folder guess would copy unrelated user data, and `ARCHITECTURE.md` §6 already says the registry exposes strategy capabilities; collection becomes a new read-only scan area, so freshness and change detection (item 5) apply to it too. (b) the destination's original paths, gated by the existing restore approval, with the backup-before-overwrite rule of `SPEC.md` §9 (the file executor is also that slice's stated prerequisite).
- Answer (owner, 2026-12-13): per the recommendation. (a) strategies declare the file locations per application; collection becomes a new read-only scan area with freshness and change detection (item 5). (b) restore writes to the destination's original paths under the existing restore approval, with backup-before-overwrite per `SPEC.md` §9. Applies the answer and moves the entry to `Resolved`.

### Q-003 — Device pairing, discovery, and device persistence technology

- Raised: 2026-12-08
- Trigger: §4.1 (a network protocol and crates not on the allowlist) and `ARCHITECTURE.md` §14 ("Select the database technology after reviewing the data model")
- Blocks: roadmap item 4, slices "Pairing and certificate authentication", "Automatic discovery", "Device persistence". The in-memory device registry (manual add, remove trust, remove, connection status, local device capabilities) does not depend on this and continues. Since then (2026-12-08) it also blocks: plan readiness on real devices (item 6: manual devices start untrusted), destination compatibility (item 7), and destination dependency status (item 8, now `Blocked`), and network transfer: LAN, Wi-Fi, Direct PC-to-PC and the bandwidth limit (item 11, now `Blocked`; transfer to a storage folder continues), and through (c) persistent job queue state, checkpoint storage and crash recovery (item 12, now `Blocked`; the in-memory queue continues).
- Context: `SPEC.md` §5 and `SECURITY.md` §5.1 require secure pairing, QR pairing where supported, certificate-based authentication, and automatic discovery. `SECURITY.md` §6 requires authenticated, encrypted network transfer. `std` covers none of these, and no allowlisted crate does certificates, TLS, or discovery. Candidates (crates.io, checked 2026-12-08; none vetted or added):
  - TLS with certificates pinned at pairing: `rustls` 0.23.48 (github.com/rustls/rustls) and `rcgen` 0.14.12 (github.com/rustls/rcgen) for self-signed device certificates. The QR code or a short code carries the certificate fingerprint.
  - Crypto provider for those two (crates.io, checked 2026-12-08): `rustls` 0.23.48 needs one, enabled by feature; its default is `aws-lc-rs` 1.19.0 (github.com/aws/aws-lc-rs; license ISC AND (Apache-2.0 OR ISC), and its `aws-lc-sys` 0.47.0 adds Apache-2.0, MIT, BSD-3-Clause terms), with `ring` 0.17.14 (github.com/briansmith/ring; Apache-2.0 AND ISC) as the alternative. `rcgen` 0.14.12 defaults to `ring`. All these licenses are on the `deny.toml` allow list. Other required dependencies: `rustls-pki-types`, `rustls-webpki`, `subtle`, `zeroize`, `once_cell` (rustls); `time`, `yasna`, `rustls-pki-types` (rcgen). Each would need an allowlist entry.
  - Pairing code without certificates: `spake2` 0.4.0 (github.com/RustCrypto/PAKEs), a password-authenticated key exchange. This does not meet "certificate-based authentication" on its own.
  - Discovery: `mdns-sd` 0.22.1 (github.com/keepsimple1/mdns-sd), multicast DNS service discovery, or a custom UDP broadcast with no crate.
  - Persistence of device and trusted-device metadata: a JSON file through `serde_json` (pre-approved), or SQLite through `rusqlite` 0.43.0 (github.com/rusqlite/rusqlite).
- Question: (a) Which pairing and authentication design: TLS with pinned self-signed certificates (`rustls` + `rcgen`), or another? (b) Which discovery mechanism: mDNS (`mdns-sd`) or a custom UDP broadcast? (c) Device persistence: a JSON file (`serde_json`), or SQLite (`rusqlite`), or decide later together with jobs and checkpoints?
- Recommendation: (a) `rustls` + `rcgen` with the fingerprint shown as a QR code and a short code, both using the `ring` provider (rustls with default features off plus `ring`, `std`, `tls12`), so one crypto provider is linked; it meets certificate-based authentication and `SECURITY.md` §6 in one design. Pairing must refuse the local device's own identity. (b) `mdns-sd`; it is a standard protocol, and manual connection by IP covers networks that block multicast. (c) A JSON file for now, written atomically. Settings and devices are small, and the choice can be revisited with job checkpoints (item 12).
- Answer (owner, 2026-12-13): (a) `rustls` + `rcgen` with the `ring` provider, per the recommendation. (b) `mdns-sd`. (c) A JSON file through `serde_json`, written atomically, as recommended; revisitable with job checkpoints (item 12). Applies the answer and moves the entry to `Resolved`.

### Q-002 — Use the recovered mockup stylesheet for values DESIGN.md does not define?

- Raised: 2026-12-08
- Trigger: §4.4 (documents conflict, approved decision unclear)
- Blocks: roadmap item 1, slices "Shared components", "`Main.dc.html` shell", "`Dashboard.dc.html`", "Remaining pages as placeholders".
- Context: The mockups' shared stylesheet (`/_blob/481e2c95…`, `design/UI_PORT_PROMPT.md` gap 1) still exists as an asset of the owner's canvas artifact "MigrateX Desktop UI". It is now saved as `design/mockups/shared.css`, byte-identical (SHA-256 `1221b11c…ab55a3`). It defines every class the mockups use. Two rules disagree about it. `design/UI_PORT_PROMPT.md` asks for an exact match with the mockups. `design/mockups/README.md` says to take colors, spacing, radii, and type from `DESIGN.md` §4 and not to copy values from the mockups.
- Conflict with `DESIGN.md` §4.1: in the Dark theme, secondary text is `slate-400` (#94A3B8) in DESIGN.md. In the stylesheet, `--text2` (secondary text) is `slate-300` (#CBD5E1), and `slate-400` is `--text3` (captions, placeholders). Light theme and all other DESIGN.md colors match.
- Values only in the stylesheet: `--surface2`, `--border2`, `--text3`, `--primary-h`, `--on-primary`, status foreground and background pairs (`--ok`/`--ok-bg`, `--warn`, `--err`, `--inf`, `--mute-bg`), shadows and scrim, line heights and font weights, and component sizes (button 32px high, small button 28px, badge 20px, modal radius 12px, menu radius 10px, and others).
- Question: (a) May the stylesheet be the source of truth for values DESIGN.md does not define, with DESIGN.md §4 updated to list them? (b) Dark secondary text: follow the stylesheet (`slate-300`, with `slate-400` for captions) or DESIGN.md (`slate-400`)?
- Recommendation: (a) yes; (b) follow the stylesheet, since it is what the approved mockups show, and update DESIGN.md §4.1 to match.
- Answer (owner, 2026-12-08): "b ทำให้ครบทุกหน้าและให้เหมือน 100%" (b; build every page and make it match 100%). Read as: (a) yes, because a 100% match needs the values only the stylesheet holds; (b) follow the stylesheet: dark secondary text `slate-300`, captions `slate-400`. `DESIGN.md` §4 now lists the stylesheet tokens; `design/mockups/README.md` and `design/UI_PORT_PROMPT.md` gap 1 updated.

### Q-001 — Git remote for push

- Raised: 2026-12-07
- Trigger: §4.6 (adding a remote)
- Question: The repository has no remote. Which remote URL should `main` push to?
- Answer: `https://github.com/Piya-Boy/MigrateX.git` (public). Added as `origin` on 2026-12-07.
