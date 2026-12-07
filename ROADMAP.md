# ROADMAP.md
# MigrateX — Roadmap

Tracking rules: `ROADMAP_GUIDELINES.md`.
Statuses: `Pending`, `In Progress`, `Completed`, `Blocked`, `Deferred`.

## Phase 0 — Project Setup

| Item | Status | Notes |
|---|---|---|
| Project documentation (SPEC, PRD, ARCHITECTURE, DESIGN, SECURITY, guidelines) | Completed | SPEC, PRD, ARCHITECTURE approved 2026-12-07. |
| Resolve doc conflicts | Completed | Status set follows `SPEC.md` §18 (DESIGN updated). "Dashboard first" applies to UI screens only; core order follows `ARCHITECTURE.md` §21. |
| `README.md` | Completed | |
| Remove duplicated security sections (SPEC §17, ARCHITECTURE §9 point to `SECURITY.md`) | Completed | |
| `CLAUDE.md` aligned with existing docs | Completed | Fixed references to missing files, added commands and source layout. |
| Security documentation (`SECURITY.md`) | Completed | Referenced from `CLAUDE.md`. |
| Initialize git repository + `.gitignore` | Completed | Initial commit 2026-12-07. |
| Research policy (`RESEARCH.md`) | Completed | Referenced from `CLAUDE.md`. |
| Autonomous loop mode (`AUTONOMOUS_MODE.md`, `/autopilot` skill, `QUESTIONS.md`) | Completed | Approved 2026-12-07. Start with `/loop /autopilot`. |
| Create Cargo project (single crate, layout per `ARCHITECTURE.md` §16) | Completed | 2026-12-07. eframe =0.38.0 (crates.io, MSRV 1.95), edition 2024. Layer skeleton with `tests/architecture.rs` enforcing UI and Windows boundaries. Min window width 960 is provisional. |

## Phase 1 — Initial Release (Windows)

Build order from `ARCHITECTURE.md` §21. Scope from `PRD.md` §12.

| # | Item | Status |
|---|---|---|
| 1 | UI shell with fixture data (ADR 0001, mockups in `design/mockups/`, port per `design/UI_PORT_PROMPT.md`) | Blocked |
| 2 | Project foundation and domain models | Completed |
| 3 | Platform abstraction and Windows adapter | Completed |
| 4 | Device management | Blocked |
| 5 | Diagnostics and scanning | Completed |
| 6 | Migration planning | Completed |
| 7 | Migration strategy registry | Completed |
| 8 | Dependency management | Blocked |
| 9 | Package management | In Progress |
| 10 | Security services | Completed |
| 11 | Transfer providers | Blocked |
| 12 | Job management | Blocked |
| 13 | Restore engine | Pending |
| 14 | Verification and reporting | Pending |
| 15 | Plugin infrastructure | Pending |
| 16 | UI integration with real data and refinement | Pending |

### Item 1 progress

Slices follow the order in `design/UI_PORT_PROMPT.md`.

| Slice | Status | Notes |
|---|---|---|
| Theme tokens and Light/Dark/System themes | Completed | 2026-12-08. `src/ui/theme/`: colors, type scale, spacing from `DESIGN.md` §4. Theme preference load/save through eframe storage key `theme` (unit-tested with in-memory storage); default Light (mockup initial state). Surface, text, border, and button radius use tokens; widget fills, hover, and selection colors stay egui defaults until the components slice. Visual check waits for the theme menu (shell slice). |
| Fonts (Inter, Noto Sans Thai, JetBrains Mono) and Thai shaping check | Completed | 2026-12-08. Variable fonts vendored in `assets/fonts/` with OFL licenses and SHA-256. egui 0.38 shapes text with harfrust: Thai marks position and stack correctly (unit test plus app screenshot). Weight via `RichText::variation("wght", …)`. |
| Lucide icons | Completed | 2026-12-08. All 89 icons from `Icon.dc.html` in `src/ui/theme/icons/`: a small SVG path parser flattens the paths and egui strokes them; no new crate. A test keeps the data in sync with the mockup. Approximation: round caps drawn as dots, joins use egui defaults. Checked in the app at 18 and 48 px. |
| License notices in the shipped app | Pending | Fonts (OFL 1.1) and icon paths (Lucide ISC, Feather MIT) are embedded in the exe, so show their license texts in About or Settings, or ship them with the installer. |
| Shared components | Blocked | Q-002: style values. |
| `Main.dc.html` shell | Blocked | Q-002: style values. |
| `Dashboard.dc.html` | Blocked | Q-002: style values. |
| Remaining pages as placeholders | Blocked | Q-002: style values. |

### Item 2 progress

| Slice | Status | Notes |
|---|---|---|
| Job lifecycle and completion states | Completed | 2026-12-08. `JobState` with explicit transitions (ADR 0002) and `CompletionState` (`SPEC.md` §18) in `src/domain/value_objects/`. |
| Device | Completed | 2026-12-08. `Device` entity in `src/domain/entities/device.rs`: role (Source, Destination, Storage from the Devices mockup), connection, trust, and the rule that only an online, trusted destination is available, with every blocking reason listed (`SPEC.md` §5, `SECURITY.md` §5.2, `DESIGN.md` §7.5). Capabilities and permissions wait for diagnostics (item 5) and security (item 10). |
| Migration item and method | Completed | 2026-12-08. `MigrationItem` in `src/domain/entities/migration_item.rs`: support level, the eight methods of `SPEC.md` §7, and a user choice that starts empty (never applied silently) and must be an offered method. Unsupported items take no choice and are reported. |
| Dependency and conflict | Completed | 2026-12-08. `Dependency` (Present, Missing, Outdated; Install or Skip decided by the user) and `Conflict` (the six kinds of `SPEC.md` §12; Merge, Keep destination, Overwrite, Keep both from the Conflicts mockup). Neither has a default decision. |
| Migration plan | Completed | 2026-12-08. `MigrationPlan` in `src/domain/entities/migration_plan.rs`: one source, one destination, selected items, dependencies, conflicts. `blockers()` lists every reason it is not ready for final confirmation (device state, no items, duplicate or unsupported items, unchosen methods, undecided dependencies, unresolved conflicts), mirroring the wizard step gates. |
| Migration job | Completed | 2026-12-08. `MigrationJob` in `src/domain/entities/migration_job.rs`: created only from a plan with no blockers, keeps its own copy of the plan, records one outcome per item while running. Success states come only from `finish()`, after every item has an outcome; the overall state follows the mockup's `jobFinalStatus` (all attempted failed: Failed; any failure or warning: Completed with Warnings). Retry jobs and checkpoints come with items 12 and 13. |
| Package manifest | Completed | 2026-12-08. `PackageManifest` in `src/domain/entities/package_manifest.rs`: `EntryPath` rejects absolute, `..`, drive-letter, stream, backslash, control-character, trailing dot/space, and Windows device names (per Microsoft "Naming Files, Paths, and Namespaces"); `problems()` reports unsupported format version, entry count and size limits (overflow-safe), duplicate and file-as-directory entries (case-insensitive), and unknown item references. Deferred to item 9: payload hashing, entry types and symlinks, decompression bombs, path length limits, and NTFS-exact case folding. |
| Plugin and permissions | Completed | 2026-12-08. `Plugin` in `src/domain/entities/plugin.rs`: runtime and trust, declared `PluginPermission`s (the five kinds of `SECURITY.md` §9.2, a scope, a risk level). Permissions start ungranted; `enable()` needs all granted; revoking disables; `change_version()` keeps grants only for unchanged permissions and disables until review. The Plugins mockup grants everything on install and keeps grants on update; `SECURITY.md` §9.2 wins. Version pinning, sources, and resource limits come with item 15. |
| Validation and verification results | Completed | 2026-12-08. `src/domain/value_objects/check_results.rs`: `ValidationResult` (named checks; no checks is Not run and blocks, any failure blocks, warnings do not) and `VerificationResult` (per item; manual installs and unchecked items are Unverified, which counts as a warning; all skipped is Nothing verified, not Passed). Follows the Validation and Verification mockups. |
| Migration report | Completed | 2026-12-08. `MigrationReport` in `src/domain/entities/migration_report.rs`: built from a job plus the scanned unsupported items and optional validation and verification results. Lists source, destination, items with methods and outcomes, unsupported items, and dependency decisions; `counts()` gives the mockup tiles plus Not finished for items a cancelled or failed job never ran. Timestamps and transfer results wait for items 11 and 14. |
| Application info and environment components | Completed | 2026-12-08. `src/domain/entities/inventory.rs`: `ApplicationInfo`, `EnvironmentComponent` (variable, runtime, package manager), and `Freshness` (Current; Stale must be rescanned; Unverified needs user approval, `SPEC.md` §6). Component values have a masked `Debug` and are not displayed when the scanner marks them sensitive (Scanner mockup). The scan snapshot itself comes with item 5. |
| Package and backup | Completed | 2026-12-08. `Package` in `src/domain/entities/package.rs`: starts Unverified; restore is blocked unless the last validation passed for that same destination (`SPEC.md` §9 revalidation on reuse) and after any failure. `BackupPolicy`, `Backup`, and `Retention` in `src/domain/entities/backup.rs`: the Backup Configuration mockup defaults (both backups on, destination, 30 days); expiry only marks a backup for the user to remove (`SECURITY.md` §7.3). Encryption details wait for item 10. |
| Transfer session | Completed | 2026-12-08. `TransferSession` in `src/domain/entities/transfer_session.rs`: six methods as in the Transfer Configuration mockup; network methods refuse an unprotected channel (`SECURITY.md` §6.2); progress never exceeds the declared size; finishing needs every byte, then an integrity check (Verified or Failed); an interrupted transfer is not resumed but goes to recovery (`SECURITY.md` §14). Checkpoints and recovery come with item 13. |
| Device capabilities | Completed | 2026-12-08. `DeviceCapabilities` in `src/domain/entities/device_capabilities.rs`: OS, build, CPU, memory, GPU, disks, agent version (Devices mockup fields; undetected values stay `None`). `Disk::free_bytes` saturates on inconsistent usage; `can_hold` checks a size. The mockup's 1.35 space estimate is not adopted; the required-space rule belongs to planning (item 6). Linking capabilities to `Device` comes with items 4 and 5. |

### Item 3 progress

| Slice | Status | Notes |
|---|---|---|
| `PlatformAdapter` trait | Completed | 2026-12-08. `src/platform/abstraction/mod.rs`: read-only trait over the domain types (`ApplicationInfo`, `EnvironmentComponent`, `DeviceCapabilities`), `supports()` plus explicit `Unsupported` errors (`ARCHITECTURE.md` §4), `ElevationRequired` and `Failed`. Test-only `FixtureAdapter`. The environment snapshot type comes with item 5. |
| Windows adapter: installed applications | Completed | 2026-12-08. `src/platform/windows/applications.rs` reads the uninstall keys (HKLM 64-bit and 32-bit views, HKCU) through a read-only registry module (`registry.rs`, the only `unsafe` code, ADR 0003) using `windows-sys` 0.61.2. Entries without a display name are skipped; only exact duplicates are merged; read failures are handled per entry (see item 5, per-entry scan problems). `EstimatedSize` is read as kilobytes. Filtering by `SystemComponent` is not done: no Microsoft source confirms the value name. |
| Windows adapter: environment components | Completed | 2026-12-08. `src/platform/windows/environment.rs` reads user variables from `HKEY_CURRENT_USER\Environment` (.NET `EnvironmentVariableTarget.User` docs), unexpanded, user scope only as in the Scanner mockup; never the process environment. `may_hold_secret` (domain) masks by name parts and by values with URL credentials, `Password=`/`Pwd=` connection strings, or PEM blocks, erring toward masking; a heuristic, so a secret under an innocuous name in another format is missed (`SECURITY.md` §7.2). Runtimes and package managers (`ComponentKind::Runtime`, `PackageManager`) come with item 5. |
| Windows adapter: memory and disks | Completed | 2026-12-08. `src/platform/windows/diagnostics.rs` with FFI in `system.rs` (ADR 0003 amendment): physical memory and fixed drives (capacity and used space as available to the user, so quotas apply). Locked or unreadable fixed drives are left out; network, removable, and optical drives are not queried. Disk kind stays `Unknown`. `agent_version` is this build's version. Known limitation, unverified: a `subst` drive letter may appear as a second fixed disk with the same space; fix by deduplicating on volume identity. |
| Windows adapter: `PlatformAdapter` implementation | Completed | 2026-12-08. `WindowsAdapter` in `src/platform/windows/mod.rs` delegates to the three read-only operations; `supports()` is true for all three (undetected diagnostics fields stay `None`, which is not unsupported). |

### Item 4 progress

| Slice | Status | Notes |
|---|---|---|
| Device registry (in memory) | Completed | 2026-12-08. `DeviceRegistry` in `src/application/services/device_registry.rs`: this computer is always registered (trusted, online source, not removable); manual add (name, IPv4, connection kind, source or destination role) starts untrusted and offline, which deviates from the Devices mockup (adds trusted and online) per `SECURITY.md` §5.2; loopback, unspecified, broadcast, and multicast addresses are rejected (link-local is allowed for direct cables); no duplicate addresses; ids are never reused; removal is explicit and doubles as "Remove trust"; connection status and capabilities are recorded per device; available destinations are online, trusted destinations only. |
| Pairing and certificate authentication | Blocked | Q-003. Trust is set only by pairing. Pairing must refuse the local device's own identity: the registry rejects loopback addresses, but this computer's LAN address cannot be detected without enumerating interfaces. |
| Automatic discovery | Blocked | Q-003. |
| Device persistence | Blocked | Q-003. |
| Connection status monitoring | Pending | Needs a transport to probe devices; depends on Q-003. |

### Item 5 progress

Completed 2026-12-08, except two Deferred slices: OS build and disk kind (reasons in their rows).

| Slice | Status | Notes |
|---|---|---|
| Scan snapshot | Completed | 2026-12-08. `ScanSnapshot` in `src/domain/entities/scan_snapshot.rs`: findings per area (applications, environment, system capabilities). A failed area on rescan keeps its previous findings, Current becoming Unverified and Stale staying Stale, and records the problem; a successful rescan replaces the area. `mark_stale` marks an area after a detected change; `areas_needing_attention` lists areas whose last scan failed or that hold non-current findings, so a failed area with no findings is never read as empty (`SPEC.md` §6). |
| Change detection | Completed | 2026-12-08. `PlatformAdapter::area_fingerprint` returns opaque bytes that must change whenever the area's findings could change (default: none, so the area is always rescanned). `scan_snapshot` reads each area's fingerprint before scanning it and rescans an area unless its last complete scan's fingerprint matches and nothing in it needs attention; an area whose fingerprint shows a change is marked stale first, so a failed rescan leaves it stale. Only a complete scan records a fingerprint. Skipped areas (`AreaScan::Skipped`) keep findings, freshness, problems, unsupported status, and fingerprint. A previous snapshot of another device is never reused. Windows: applications from each uninstall root's presence and entry names plus each entry's value count and `RegQueryInfoKeyW` last write time (documented to change when "the key or any of its value entries is modified"); the environment from the key's last write time plus its value names; diagnostics have none, so they are always rescanned. Residual risk: the docs do not say whether deleting a value updates the write time, so in an uninstall entry a value deleted and another added in the same interval could go unnoticed if the time did not change (a deletion alone changes the count; the environment fingerprint lists value names). Host: fingerprints are stable across reads; the applications fingerprint took 2 to 4 ms against 7 to 9 ms for the scan, timed after the fingerprint reads had warmed the registry cache, which favors the scan. Known limitation: an unreadable drive drops its previous disk entry; disks are not carried over yet. |
| CPU and GPU | Completed | 2026-12-08. CPU: the processor brand string from CPUID leaves 0x80000002 to 0x80000004 (`std::arch::x86_64::__cpuid`, safe), after checking the maximum extended leaf; other architectures leave it `None`. GPU: `EnumDisplayDevicesW` adapter names (new `unsafe` in `system.rs`, ADR 0003 amendment), mirroring pseudo-devices skipped, each name once, primary first. Limitations: only adapters that drive a display are listed, so a GPU with no display outputs (common for the discrete GPU in hybrid laptops) may be missing; under Remote Desktop the remote display adapter may be reported. Host: both match `Win32_Processor.Name` and `Win32_VideoController.Name` (one GPU on this host, so the hybrid case is unverified). |
| OS build | Deferred | No documented user-mode source without an app manifest: `GetVersionEx` returns 6.2 for unmanifested apps (Microsoft Learn, Operating System Version), and `RtlGetVersion` is documented for kernel mode. The documented route is a `supportedOS` app manifest, which is a build change (toolchain is MSVC, so the linker can embed one). Until then the OS is "Windows" with no build. Deferred: the manifest changes Windows compatibility behavior for the whole process, so it needs an ADR, and the field is optional. |
| Disk kind | Deferred | 2026-12-08. Disks stay `DiskKind::Unknown`. Researched (Microsoft Learn): the seek-penalty query (`IOCTL_STORAGE_QUERY_PROPERTY` with `StorageDeviceSeekPenaltyProperty`, Windows 7+) needs a handle from `CreateFileW` on a volume (`\\.\C:`) or physical drive. The CreateFileW page lists "The caller must have administrative privileges" for such handles and does not exempt `dwDesiredAccess` 0; the IOCTL page does not say whether a volume handle is accepted; and the `DEVICE_SEEK_PENALTY_DESCRIPTOR` page does not define what `IncursSeekPenalty` TRUE or FALSE means. Undocumented behavior is not relied on (same policy as OS build). Options for later: query only when MigrateX runs elevated, or read `MSFT_PhysicalDisk.MediaType` through WMI, which needs COM. |
| Per-entry scan problems | Completed | 2026-12-08. Adapter operations return `Findings` (what was read plus unreadable entries); only failing to open or list a whole area is an error. Windows reports unreadable uninstall entries, user variables, and fixed-drive sizes (a locked drive is no longer left out silently). `AreaScan` (Scanned, Failed, Unsupported) replaces `AreaResult`; the snapshot records entry problems and unsupported areas, which are empty and need no rescan. `scan_device` use case (`src/application/use_cases/scan_device.rs`) scans each area on its own and maps `PlatformError::Unsupported` and `supports() == false` to Unsupported (`ARCHITECTURE.md` §4). After a scan with unreadable entries, previous findings missing from the new list are kept as Unverified (applications by name, variables by case-insensitive name); without unreadable entries, missing means removed. For the Scanner and Diagnostics UI (item 16): `AreaScan` may need an elevation variant, since `ElevationRequired` currently becomes a failure message. |
| Environment value types | Completed | 2026-12-08. `ComponentValue` keeps how a value is stored: `Text` (`REG_SZ`), `Expandable` (`REG_EXPAND_SZ`, so `%USERPROFILE%\bin` is restored expandable), or `Raw` (any other type, and any string that would not read back unchanged, such as invalid UTF-16 or text after an embedded NUL; kept as `RegGetValueW` returned it, with its native type code, which restore on another platform must refuse). Raw values are treated as sensitive, since they cannot be checked for secrets. `Key::value_named` reads any type in one call that returns the type with the data; `Key::string` shares the same byte reader. Host: 15 variables, 10 text and 5 expandable, matching `GetValueKind`; no raw values on this host, so the raw path is covered by fixtures only. |

### Item 6 progress

Completed 2026-12-08. Plans cannot be ready on real devices until pairing exists (Q-003): manual devices start Untrusted. Hand-offs: the wizard (item 16) must keep the offered unsupported items, which `plan_migration` drops when unselected, and pass them to `MigrationReport::new` (CLAUDE.md: detect and report unsupported items). Plans start with no dependencies or conflicts, so their blockers pass without that review; items 8 and 13 must fill them before item 16 wires job creation. Item 6 owns candidate listing, selection, the freshness gate, and plan validation. Support levels, methods, recommendations, and notes per item come from the strategy registry (item 7) as data; planning never picks a default method.

| Slice | Status | Notes |
|---|---|---|
| Application key | Completed | 2026-12-08. Names are not unique: this host has 174 uninstall entries with 172 distinct names, and 173 distinct name, version, and publisher combinations (PowerShell). `ApplicationInfo::key` is the root label (`HKLM64`, `HKLM32`, `HKCU`) and the uninstall subkey name, unique by construction; a subkey name that is not valid UTF-16 is reported as unreadable. Partial-scan carry-over matches applications by key, and duplicate removal ignores the key so one key read through both views is still merged. Host: 174 distinct keys. |
| Candidates from a snapshot | Completed | 2026-12-08. `migration_candidate::candidates`: one candidate per application (`app:` + key) and per environment component (kind prefix + the adapter's key, the identity partial-scan carry-over also uses, so a runtime and a variable of one name stay distinct; the Windows adapter keys variables by lower-case name, since their names ignore case), with name, freshness, and `sensitive`. Gaps list each item area that is unsupported, failed, or incomplete; capabilities are not items. Host: 189 candidates (174 applications, 15 variables, 1 sensitive), all ids unique, no gaps. |
| Freshness gate in plan validation | Completed | 2026-12-08. `MigrationPlan::blockers(snapshot)` and `MigrationJob::new(id, plan, snapshot)` take the source's latest snapshot, so no job is created without the gate. A snapshot of another device blocks; each migrated item must match a candidate id in the snapshot, and its finding must pass `Freshness::check_use`. Items the user skipped are not checked. Approvals live in `ScanSnapshot` (`approve` accepts only unverified findings) and every refresh starts with none, so an approval never outlives the findings it was given for. |
| Planning use case | Completed | 2026-12-08. `plan_migration(source, destination, offered, selection)`: takes the selected items from those offered (fixtures until item 7), applies only the methods the user chose (the recommended one is never applied), and refuses an unoffered id or a method the item does not offer. Dependencies and conflicts start empty until items 8 and 13. The module documents the order revalidate, approve, create job; tests with the shared `Tracked` adapter: an approval given before revalidation is dropped, one given on the revalidated snapshot lets the job be created, and after a detected change a failed rescan blocks as Stale, a removed item as NotInSnapshot, and a present item not at all. |

### Item 7 progress

Completed 2026-12-08, except the Deferred application-specific strategies (reason in their row).

| Slice | Status | Notes |
|---|---|---|
| Item notes | Completed | 2026-12-08. `MigrationItem` carries the one note the Items and Methods mockups show (`SPEC.md` §7: what is left out). A `Partial` or `Unsupported` item must have one. |
| Registry and generic strategies | Completed | 2026-12-08. `migration::strategies::offered_items(snapshot)`: one item per candidate, same ids and order. Unrecognized applications, runtimes, and package managers: `Partial`, `Manual` only, no recommendation, with a note (ADR 0004). Environment variables: `Full`, `ConfigurationExportImport`, recommended; PATH's note promises its entries are merged, never replaced. A variable whose value may hold a secret is offered for export but never recommended, and its note says so (`SECURITY.md` §7.2: explicit authorization, identify sensitive items); host: 1 sensitive variable, 0 recommended. Host: 189 offered items matching the candidate ids, no application offered file copying. Hand-offs: the restore engine (item 13) must merge PATH entries, never replace PATH; items 13 and 14 decide how a finished `Manual` item is reported, never as Completed unverified (`SPEC.md` §18); packaging (items 9 and 10) must encrypt every sensitive item the user chose to export, or block it, never store it in plain form (`SECURITY.md` §6.1, §7.2). |
| Application-specific strategies | Deferred | No Phase 1 document names an application that must be handled specifically (`SPEC.md`, `PRD.md`, `ARCHITECTURE.md` checked); the Items mockup's applications are fixture data, and `PRD.md` §12 places expanded migration plugins in future releases. Each strategy needs its configuration locations from official sources (`RESEARCH.md`) and a matcher tested against misclassification (`PRD.md` §13). Until then ADR 0004's fallback applies. |

### Item 8 progress

Blocked on Q-003 for the destination status slice; the rest is Completed or Deferred.

| Slice | Status | Notes |
|---|---|---|
| Restore order | Completed | 2026-12-08. `migration::dependencies::restore_order(plan)`: approved dependency installs first, then each item being migrated, in plan order; skipped, unchosen, and unsupported items get no step, nor do present or skipped dependencies. Items needing a dependency that will not be installed (skipped or undecided) are listed as at risk. Only dependency-to-item relations exist, so no graph is needed yet; an order such as "extension after its host, before the host's data" needs strategies that declare it. `Dependency` carries an `info` line (versions, size, restart needs) for the Dependencies step (`SPEC.md` §8). |
| Detection | Deferred | Requirements can only come from strategies, and the generic ones declare none; application-specific strategies are Deferred (item 7). The fallback notes say what an item needs is not detected. Hand-off: the Dependencies step (item 16) must not show "No dependencies" for items whose dependencies were not detected. |
| Destination status | Blocked | Missing, outdated, or present needs the destination's inventory during planning (`SPEC.md` §11 step 8), which needs a paired destination (Q-003). No "unknown" status is added, and status never defaults to present. |
| Installation outcomes | Pending | Owned by the restore engine (item 13), which records the result of each install step. |

### Item 9 progress

The approved Package step encrypts every package ('It is encrypted automatically'; 'Encryption cannot be turned off'), so nothing is written to disk without item 10's encryption.

| Slice | Status | Notes |
|---|---|---|
| Build in memory | Pending | Implemented and verified locally on 2026-12-08, then shelved in `git stash` as "item 9 build_package: waits for serde_json 1.0.157 (age gate 2026-12-10)". It pinned `serde_json` 1.0.154, which `cargo deny` rejects (RUSTSEC-2026-0649, RUSTSEC-2026-0650: stack overflow parsing untrusted `Value`). The fixed 1.0.157 was released 2026-12-07 and passes the 3-day vet age gate on 2026-12-10. Resume on a new branch from main: vet 1.0.157; apply only the stash's code with `git diff stash@{0}^1 stash@{0} -- src/ ':!src/domain/entities/package_manifest.rs' | git apply` (that file's only change, `Sha256Digest::from_bytes`, is already in main) (never `git stash pop`: the stash also holds an outdated Cargo.toml, Cargo.lock, ROADMAP.md and AUTONOMOUS_MODE.md); add `serde_json = "=1.0.157"` to Cargo.toml by hand (comment in `git show stash@{0}:Cargo.toml`; `sha2` is already in main); update the `packages` dead_code reason in `src/migration/mod.rs`, which still says it waits for item 10; rerun the five checks, the mutations (counted fresh) and the host check; the stashed code builds `MigrationPlan` without the later `include_secrets` field: set it to `true` in `secrets_are_refused_until_packages_are_encrypted` and in the host test `host_variables_package_in_memory`, so both still reach the `SensitiveNeedsEncryption` refusal, and to `false` everywhere else; add a build test that a sensitive item with the switch off gives exactly `Snapshot([SecretNotAuthorized(id)])`; then update the `snapshot_blockers` doc comment (not before: the stash edits that line); a sensitive item stays refused by the build until the write slice seals it with item 10's `SealingKey`, and then only when `include_secrets` is on; update this text; `git stash drop` only after it is merged. |
| Write and read a package | Pending | After the build slice. Writes only to a caller-supplied empty directory, never a default path on the source; sensitive entries sealed with item 10's `SealingKey`, the salt stored in package metadata; reading takes the Argon2id and AES-GCM settings from the format version, never from the package file (an untrusted file must not choose the memory cost); reading treats the package as untrusted (`SECURITY.md` §8): limits before parsing, domain types for paths, hashes and ids, every hash verified, tamper tests. |
| Backups | Pending | `SPEC.md` §9 backup functions; their own slice. |

### Item 11 progress

| Slice | Status | Notes |
|---|---|---|
| Storage folder (external SSD, USB drive, network drive, NAS share) | Completed | 2026-12-08. `infrastructure::transfer::storage::copy_to_storage(source, target, entries, cancel, progress)`: copies a package's manifest entries from its folder to a target folder, including a UNC share, with plain file I/O. Each part is read in 64 KiB chunks, at most one byte past its manifest size, written to `.migratex-staging` inside the target (a reserved first path component), checked by reading it back and hashing with SHA-256, then renamed into place; a failed check is written again up to 3 times, then the transfer stops with the part's path. The target folder is the checkpoint: a rerun keeps parts with the right size and hash and rewrites the rest, so pause is cancel then rerun. Refuses, before creating anything, a target equal to, inside, or containing the source, an entry under the staging name, and two entries naming the same file (both compared ignoring case, as Windows folders do). Refuses a source part of another size, a missing part or folder (never created in the source), and a link, junction or folder at a part or at any folder above it, in the source and in the target, so nothing is read or written outside them; folders are checked before a part is trusted as already copied. The source folder is byte-identical after a run, by test. No `TransferProvider` trait until a second provider exists. Limit: the read-back may come from the OS cache, so it checks the copy, not the media; a drive that loses data can still pass. Hand-offs: `manifest.json` needs its own checked entry or checksum file (item 9 write slice); the job runs it off the UI thread with progress and cancel (item 12); restore re-hashes every part on the destination before using it (item 13). |
| Destination storage validation | Completed | 2026-12-08. `PlatformAdapter::free_space(dir)` (capability `MeasureFreeSpace`; unsupported by default) reads the bytes the current user can still write, after quotas, with `GetDiskFreeSpaceExW` through the same reviewed `unsafe` block the drive diagnostics use, now path-based; a path holding a NUL is refused, and a UNC folder gets its trailing backslash. Plain and canonical (`\\?\`) paths both measure on this host. `storage::space_folder(target)` names the folder to measure (the target, or its nearest existing parent); `storage::check_space(target, entries, free)` refuses with `NotEnoughSpace { needed, free }`. Rule, without reading any part: the full size of each part not at the target as a plain file of the right size, plus the largest part that is, as room to rewrite one in staging. Folders above a part are checked for links, so a junction cannot make a file outside count. Advisory: space can change before the copy, which then stops with a write error and removes its staged part. |
| LAN, Wi-Fi, Direct PC-to-PC, bandwidth limit | Blocked | Q-003: the approved Transfer step secures these with TLS 1.3 and a code confirmed on both PCs, which is device pairing (a network protocol and crates not on the allowlist). |
| Cloud | Deferred | `PRD.md` §12 lists optional cloud services under future releases. |

### Item 12 progress

| Slice | Status | Notes |
|---|---|---|
| Queue and job control | Completed | 2026-12-08. `jobs::queue::JobQueue` owns every job and is the only way to change their states, so the parallel limit cannot be bypassed. Parallel limit 1 to 3 (the approved Job Center's choices); a preparing or running job takes a slot, a paused one does not ('Pause or finish a running job, or raise the limit'). Queued jobs start in queue order up to the limit, or one starts ahead of its place; the order moves one place at a time; cancelling a queued job removes it from the queue; resuming needs a free slot; lowering the limit stops new starts, not running jobs. A retry is a separate job for a failed job's plan, checked again against a new scan of the source (`ARCHITECTURE.md` §11), linked to the job it retries, which stays unchanged. Success still comes only from recorded item outcomes. Nothing runs a job or persists yet. |
| Checkpoints and recovery validation | Pending | Checkpoint contents tied to job and destination, integrity, and validation before resume (`SECURITY.md` §14: never resume an unverified job automatically). |
| Persistent queue state, checkpoint storage, crash recovery | Blocked | Q-003 (c): the storage technology for devices, jobs and checkpoints (a JSON file or SQLite, `ARCHITECTURE.md` §14). |
| Graceful shutdown, background execution | Pending | With the workers that run jobs off the UI thread (`ARCHITECTURE.md` §12). |

### Item 10 progress

| Slice | Status | Notes |
|---|---|---|
| Package encryption | Completed | 2026-12-08. `infrastructure::security::package_crypto`: AES-256-GCM (`aes-gcm` 0.11.1) with a key from Argon2id (`argon2` 0.6.0) at the approved Package step's settings: 64 MiB, 3 passes, 4 lanes; passphrases of at least 12 characters (counted as characters, not bytes). A fresh random 16-byte salt (`getrandom` 0.4.3) per package gives each package its own key; nonces come from a counter under that key, so none repeats. Only `SealingKey` (fresh salt only) encrypts; `OpeningKey` (re-derived from a stored salt) only decrypts, so a re-derived key cannot reuse a nonce. Each entry's path is authenticated data. Keys clear on drop (`zeroize`), passphrases and plaintexts are `Zeroizing`, and `Debug` and errors never show a secret. Keys are never stored: the package will store only the salt (item 9 write slice), and format version 1 fixes the Argon2id and AES-GCM settings. `aes-gcm` checks the tag before decrypting (read in `decrypt_inout_detached`), so a tampered entry never yields plaintext. Hand-off: deriving a key takes 64 MiB and runs off the UI thread in the Package step's caller (item 16). |
| Security audit log | Completed | 2026-12-08. `infrastructure::logging::audit`, separate from diagnostics (`SECURITY.md` §15). One tab-separated ASCII line per event: sequence number, UTC Unix milliseconds (a clock before 1970 is an error), constant event code, percent-encoded id, constant detail, and a SHA-256 chained over the previous entry's hash (`sha2` 0.11.3). Events hold codes and ids only, never free text: package validation, entry failed to open, integrity failure; later items add their own. The writer takes any `Write` and refuses lines over 4096 bytes; `verify` reads at most 4096 bytes per line before parsing, checks the field count and every hash, and returns the chain end so a log can be continued. After a failed write the log writes nothing more, so a full disk leaves at most one partial last line, reported as malformed, never as tampering in the middle. Detects an edited, inserted, deleted, reordered, renumbered or spliced entry. Does not detect lost entries at the end, or a whole log rewritten by someone with write access: the hash has no key. Hand-off (item 16): where the log is stored, and the file permissions that stop other users changing it, are decided with the app-data location; the source device stays unchanged. The caller must `verify` an existing log first and pass the `ChainEnd` it returns (never `ChainEnd::EMPTY` for a non-empty file), and open the file in append mode, never with `File::create`, which empties it. |
| Sensitive data authorization | Completed | 2026-12-08. `MigrationPlan.include_secrets`, off by default and never set by `plan_migration` (`SECURITY.md` §7.2: explicit authorization, never silent export). While off, migrating an item the scan marked sensitive blocks the plan with `PlanBlocker::SecretNotAuthorized`, so no job is created; a skipped sensitive item needs no choice. One switch for the package, as on the approved Package step ('Include private keys and saved credentials', off by default, with a confirmation). Hand-off (item 16): that switch and its confirmation set the field before `MigrationJob::new`, which refuses a plan that is not ready; the Package step comes before Confirm in the approved flow (`design/mockups/README.md`), so the switch is reachable. |
| Plugin permissions | Deferred | Belongs with plugin infrastructure (item 15, `SECURITY.md` §9): there is no plugin to give permissions to yet. |
| Device credentials | Deferred | Certificates and pairing keys belong with device pairing (item 4, Blocked on Q-003, `SECURITY.md` §5). |

## Future Releases

From `PRD.md` §12. Not scheduled.

| Item | Status |
|---|---|
| Linux support | Deferred |
| macOS support | Deferred |
| Additional platform adapters | Deferred |
| Expanded migration plugins | Deferred |
| Optional cloud services | Deferred |
| Additional automation capabilities | Deferred |

## Blockers

- Q-002 (`QUESTIONS.md`): style values for components, shell, and pages. Blocks the remaining item 1 slices. The stylesheet is recovered as `design/mockups/shared.css`; the owner decides whether its values apply and how to resolve the dark secondary-text conflict with `DESIGN.md` §4.1. Item 2 onward does not depend on it.
- Q-003 (`QUESTIONS.md`): pairing and certificate authentication, automatic discovery, and device persistence technology. Blocks those item 4 slices; the in-memory device registry continues. Item 6 plans cannot be ready on real devices until pairing exists: manual devices start Untrusted and plan validation blocks an untrusted destination. Planning logic continues with fixture devices; trust is never stubbed. Item 7 does not check compatibility with a destination yet: that needs the destination's capabilities, which come with pairing. Until then the wizard (item 16) must label compatibility as not checked (mockup: 'Not checked for current destinations'). Item 8's destination dependency status is Blocked for the same reason. Item 11's network transfer (LAN, Wi-Fi, Direct PC-to-PC, bandwidth limit) is Blocked: the approved Transfer step secures it with pairing; transfer to a storage folder continues. Item 12's persistent queue state, checkpoint storage and crash recovery wait for Q-003 (c), the storage technology; the in-memory queue continues.
