# Autonomous Loop Mode

Approved by the project owner on 2026-12-07.

In this mode Claude works through `ROADMAP.md` continuously without waiting for user replies. It asks only about the escalation triggers in §4. Everything else it decides, records, and continues.

Start: `/loop /autopilot` or `/loop Read prompt.md and follow it.` (self-paced), in bypass or auto permission mode so routine edits do not prompt. The deny rules in `.claude/settings.json` block destructive git and delete commands in every mode. Stop: interrupt the session (Esc).

All other project rules still apply (`CLAUDE.md`, `SECURITY.md`, `CODING_STANDARDS.md`, Migration Safety Rules). This document overrides only the rules it names.

## 1. One Iteration

Each iteration completes one roadmap item, or one verifiable slice of a large item.

1. **Sync.** Read `QUESTIONS.md` for answered questions. Apply each answer, move the entry to `Resolved`, and unblock the related roadmap item.
2. **Pick.** Take the first roadmap item that is `In Progress`, else the first `Pending` item whose dependencies are met. Follow the build order in `ARCHITECTURE.md` §21. Skip `Blocked` and `Deferred` items.
3. **Branch.** Create a branch from `main` named per `GIT_WORKFLOW.md` (for example `feature/domain-models`). Set the item to `In Progress`.
4. **Research.** If the item needs a library, API, or tool decision, follow `RESEARCH.md` first.
5. **Implement.** Stay inside the item's scope (`WORKFLOW.md` §4). Write tests with fixtures only.
6. **Verify.** Run `cargo build`, `cargo test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo deny check`. All five must pass.
7. **Review.** Review the diff. Run the `reality-check` skill (simpler? necessary? verified?) and act on it. Run the `SECURITY.md` §20 questions. Remove debug code.
8. **Document.** Update affected docs and `ROADMAP.md`. Set the item to `Completed` only after step 6 passes.
9. **Commit.** Commit with a Conventional Commits message. Merge into `main` with `git merge --no-ff`. Delete the merged branch with `git branch -d`.
10. **Push.** Push `main` if a remote exists. If none exists, record one open question in `QUESTIONS.md` and keep working locally.
11. **Log.** Append one line to the iteration log in §6.
12. **Next.** Schedule the next iteration. Stop the loop under §5.

## 2. Pre-Approved Decisions

These decisions need no question. Record each one.

- **Dependencies.** Crates named in the project docs: `egui`, `eframe`, `egui_extras` (same project as egui), `aes-gcm`, `argon2`. UI assets named in `DESIGN.md` §2 and `design/mockups/README.md`: Lucide icons and the fonts Inter, Noto Sans Thai, and JetBrains Mono, vendored with their license files. Foundational crates: `serde`, `serde_json`, `thiserror`, `tracing`, `tracing-subscriber`, `uuid`, `zeroize`, `sha2` (SHA-256 package hashes, `SECURITY.md` §8), `rand_core`/`getrandom` (for CSPRNG and nonces), `tempfile` (tests only). Platform bindings: Microsoft's `windows` or `windows-sys` crate, used only in `src/platform/windows/`. The list with expected repositories lives in `dependency-allowlist.txt`. Before adding any of them to `Cargo.toml`:
  1. Research per `RESEARCH.md`.
  2. Run `python scripts/vet_crate.py <crate> <version> <expected-repository>`. Every check must pass. A failure is an escalation (§4.1), never a reason to pick a similar-named crate.
  3. Pin the exact version (`"=1.2.3"`) and note the vetting result in the commit message.
  A crate not in `dependency-allowlist.txt` is never added by the loop. `tests/dependencies.rs` fails if it is.
- **Routine technical choices.** Names, module internals, data structures, error types, test layout, and similar details inside the approved architecture.
- **Git.** Commit, merge into `main` locally, and push to an existing remote. This overrides `CLAUDE.md` "Do not commit unless the user asks" for this mode only.

## 3. Decision Records

Record a significant decision as an ADR in `docs/adr/NNNN-short-title.md` with context, decision, alternatives, consequences, and status (`ARCHITECTURE.md` §22). Record minor decisions in the commit message.

## 4. Escalation Triggers

Write a question to `QUESTIONS.md` when any of these is true:

1. A new language, UI framework, async runtime, database, network protocol, plugin runtime, or any crate not listed in §2.
2. A change to the approved architecture, layer boundaries, or source layout.
3. A security requirement in `SECURITY.md` cannot be met.
4. Project documents conflict and the approved decision is unclear.
5. A change to product scope in `PRD.md` §12 or to an approved UI screen in `DESIGN.md`.
6. An action that is hard to reverse outside the repository: force push, history rewrite, deleting user files, touching real user data, adding a remote, or publishing anything.
7. Verification fails three times on the same item for a reason Claude cannot resolve.

Then:

- Set the affected item to `Blocked` in `ROADMAP.md` and list it under `Blockers`.
- Leave its work on its branch. Do not merge unverified work into `main`.
- Send a PushNotification with the question ID and one-line summary. Load the tool first with ToolSearch `select:PushNotification`.
- Continue with the next item that does not depend on the blocked one.

Never guess past a trigger. Never weaken a security rule to keep the loop moving.

## 5. Stop Conditions

Stop the loop and send a summary notification when:

- Every Phase 1 item is `Completed`.
- Every remaining item is `Blocked` or depends on a blocked item.
- A secret or credential appears in the working tree or in a commit.
- The working tree contains changes Claude did not make and cannot explain.

The summary lists completed items, open questions, and verification results.

## 6. Iteration Log

Format: `YYYY-MM-DD | item | result | commit`.

<!-- Append entries below this line. -->
2026-12-08 | 1 UI shell: theme tokens and themes | Completed slice | merge of feature/ui-theme-tokens
2026-12-08 | 1 UI shell: fonts and Thai shaping check | Completed slice | merge of feature/ui-fonts
2026-12-08 | 1 UI shell: Lucide icons | Completed slice | merge of feature/ui-icons
2026-12-08 | 1 UI shell: recover mockup stylesheet | Blocked on Q-002 | merge of docs/mockup-stylesheet
2026-12-08 | 2 Domain: job lifecycle and completion states | Completed slice | merge of feature/domain-job-state
2026-12-08 | 2 Domain: device | Completed slice | merge of feature/domain-device
2026-12-08 | 2 Domain: migration item and method | Completed slice | merge of feature/domain-migration-item
2026-12-08 | 2 Domain: dependency and conflict | Completed slice | merge of feature/domain-dependency-conflict
2026-12-08 | 2 Domain: migration plan | Completed slice | merge of feature/domain-migration-plan
2026-12-08 | 2 Domain: migration job | Completed slice | merge of feature/domain-migration-job
2026-12-08 | 2 Domain: package manifest | Completed slice | merge of feature/domain-package-manifest
2026-12-08 | 2 Domain: plugin and permissions | Completed slice | merge of feature/domain-plugin. Correction: the package-manifest commit (05a267e) says 13 mutations; 12 were run.
2026-12-08 | 2 Domain: validation and verification results | Completed slice | merge of feature/domain-validation-verification
2026-12-08 | 2 Domain: migration report | Completed slice | merge of feature/domain-migration-report
2026-12-08 | 2 Domain: application info and environment components | Completed slice | merge of feature/domain-application-environment
2026-12-08 | 2 Domain: package and backup | Completed slice | merge of feature/domain-package-backup
2026-12-08 | 2 Domain: transfer session | Completed slice | merge of feature/domain-transfer-session
2026-12-08 | 2 Domain: device capabilities; item 2 Completed (every ARCHITECTURE.md 3.3 model exists and is tested) | Completed | merge of feature/domain-device-capabilities
2026-12-08 | 3 Platform: adapter trait | Completed slice | merge of feature/platform-adapter-trait. Corrections: 30525ca says 82 tests (81 ran); dfe8c1e says 87 (85 ran). Counts are now summed from cargo output.
2026-12-08 | 3 Platform: Windows installed applications (windows-sys, ADR 0003) | Completed slice | merge of feature/windows-registry-apps
2026-12-08 | 3 Platform: Windows applications review fixes | Completed slice | merge of feature/windows-registry-apps. Corrections to df76156: 11 mutations ran, not 12; its "no duplicates" check cannot detect a broken 32-bit view (results are deduplicated first). Independent oracle (PowerShell, 64-bit): named entries HKLM 64-bit 58, WOW6432Node 103, HKCU 13; sum 174 matches the adapter's 174.
2026-12-08 | 3 Platform: Windows user environment variables | Completed slice | merge of feature/windows-environment
2026-12-08 | 3 Platform: Windows environment review fixes | Completed slice | merge of feature/windows-environment. The RegEnumValueW unsafe block in 762f515 was reviewed (advisor) before merge (SECURITY.md 17). Added connection-string detection; deferred value-type preservation to item 5.
2026-12-08 | 3 Platform: Windows memory and disks | Completed slice | merge of feature/windows-diagnostics
2026-12-08 | 3 Platform: Windows diagnostics review fixes | Completed slice | merge of feature/windows-diagnostics. The four system.rs unsafe blocks in d1a725b were reviewed (advisor) before merge (SECURITY.md 17); an unsourced null-pointer claim was removed by passing a live pointer.
2026-12-08 | 3 Platform: WindowsAdapter implements PlatformAdapter; item 3 Completed (open diagnostics fields and scan follow-ups moved to item 5) | Completed | merge of feature/windows-adapter
2026-12-08 | 4 Devices: raised Q-003 (pairing, discovery, persistence); in-memory device registry | Completed slice | merge of feature/device-registry
2026-12-08 | 4 Devices: reject non-device IPv4 addresses; Q-003 crypto-provider details; item 4 Blocked on Q-003 | Completed slice | merge of feature/device-registry
2026-12-08 | 5 Scanning: scan snapshot | Completed slice | merge of feature/scan-snapshot
2026-12-08 | 5 Scanning: snapshot review fixes | Completed slice | merge of feature/scan-snapshot. d66f104's 9 mutations missed two gaps found in review (advisor): a failed environment rescan not downgrading Current findings, and the environment attention check; both mutants survived before the fix and fail now. Failed areas now count as needing attention.
2026-12-08 | 5 Scanning: per-entry scan problems, unsupported areas, scan_device use case | Completed slice | merge of feature/scan-entry-problems
2026-12-08 | 5 Scanning: per-entry review fixes | Completed slice | merge of feature/scan-entry-problems. Corrections to 280d198: 7 mutations ran, not 8 (the supports() mutation ran twice: survived, then failed after the new test); "3 drives" was not observed in that run, a rerun shows C:, D:, E:. Entry-level failures now keep missing prior findings as Unverified (advisor review).
2026-12-08 | 5 Scanning: environment value types | Completed slice | merge of feature/env-value-types. Changed unsafe: string reads and the new any-type read share one RegGetValueW byte reader (registry.rs); SECURITY.md 17 review by the advisor before merge.
2026-12-08 | 5 Scanning: environment value types review fixes | Completed slice | merge of feature/env-value-types. SECURITY.md 17 review of the shared read_bytes unsafe block (advisor): passed; the d219082 log line recorded the review before it took place. Review fixes: a backspace character in ROADMAP.md (a tool collapsed a doubled backslash); strings that would not read back unchanged now stay Raw instead of being decoded lossily.
2026-12-08 | 5 Scanning: CPU and GPU diagnostics | Completed slice | merge of feature/cpu-gpu-diagnostics. SECURITY.md 17 review of the new EnumDisplayDevicesW unsafe block (advisor, after e562da2): passed. Review fix: until_nul had no test.
2026-12-08 | 5 Scanning: disk kind researched, deferred with OS build | Deferred | merge of docs/disk-kind-deferred
2026-12-08 | 5 Scanning: change detection (domain and use case) | Completed slice | merge of feature/change-detection
2026-12-08 | 5 Scanning: change detection review fixes | Completed slice | merge of feature/change-detection. Advisor review: no logic bug; the needs_rescan mutation that hides a change (any two fingerprints match) fails 3 tests. A snapshot of another device is no longer reused. ARCHITECTURE.md 4 notes the implemented adapter refinement.
2026-12-08 | 5 Scanning: Windows fingerprints; item 5 Completed (OS build and disk kind Deferred) | Completed | merge of feature/windows-fingerprints. SECURITY.md 17 review of the RegQueryInfoKeyW block (advisor): passed, then the block gained a live value-count pointer to close a missed-change gap. Correction to 8145bb1: 5 distinct mutations ran, not 7 (three ran twice: survived, then failed after new tests).
2026-12-08 | 6 Planning: unique application key | Completed slice | merge of feature/application-key
2026-12-08 | 6 Planning: candidates from a snapshot | Completed slice | merge of feature/plan-candidates
2026-12-08 | 6 Planning: candidates review fix | Completed slice | the case-insensitive variable key moved from the domain to the Windows adapter (`EnvironmentComponent::key`). Correction to b9413f6: 12 distinct mutations ran, not 13 (two re-ran after a test was strengthened).
2026-12-08 | 6 Planning: freshness gate in plan validation | Completed slice | merge of feature/plan-freshness-gate
2026-12-08 | 6 Planning: freshness gate review fix | Completed slice | the planning use case row now orders revalidate, approve, create job (a refresh drops approvals) and states the outcomes of a detected change correctly. One more mutation, approve accepts stale, failed a test: 11 in total for 104884b.
2026-12-08 | 6 Planning: planning use case; item 6 Completed (ready plans on real devices wait on Q-003 pairing) | Completed | merge of feature/plan-use-case
2026-12-08 | 6 Planning: use case review fix | Completed slice | item ids move to inventory (`item_id`), removing the scan_snapshot/migration_candidate module cycle (SPEC.md 21); selection order tested; PlanningError gets Display; hand-offs to items 8, 13, 16 noted. Checked SPEC.md 21: per-item method selection is met; dependency review and conflicts belong to items 8 and 13.
2026-12-08 | 7 Strategy registry: item notes, registry with generic strategies, ADR 0004 | Completed slices | merge of feature/strategy-registry
2026-12-08 | 7 Strategy registry: review fix; item 7 Completed (application-specific strategies Deferred) | Completed | sensitive variables are never recommended for export (SECURITY.md 7.2); the compatibility Blockers sentence no longer claims a report that does not exist.
2026-12-08 | 8 Dependencies: restore order and dependency info; detection Deferred; destination status Blocked (Q-003) | Blocked | merge of feature/restore-order
2026-12-08 | 8 Dependencies: review fix | Blocked | a dependency is installed, and needs a decision, only while an item that needs it may be migrated; Q-003 entry lists what it now blocks.
2026-12-08 | 9 Packages: build in memory | Pending | verified locally but serde_json 1.0.154 fails cargo deny (RUSTSEC-2026-0649, -0650); shelved in git stash until 1.0.157 passes the age gate on 2026-12-10.
2026-12-08 | 10 Security: package encryption | Completed slice | merge of feature/package-crypto
2026-12-08 | 10 Security: package encryption, review fix | Completed slice | stash resume steps apply only src/; keys never stored, only the salt; settings from the format version, not the file; SECURITY.md 20 answers in the commit.
2026-12-08 | 10 Security: audit log | Completed slice | merge of feature/audit-log
2026-12-08 | 10 Security: audit log, review fix | Completed slice | a failed write closes the log; inserted-entry test; caller hand-off for append mode and ChainEnd.
2026-12-08 | 10 Security: sensitive data authorization | Completed slice | merge of feature/secret-consent
2026-12-08 | 10 Security: review fix; item 10 Completed (plugin permissions Deferred to item 15, device credentials Deferred to item 4) | Completed | item 9 resume steps account for include_secrets; consent set before MigrationJob::new.
2026-12-08 | 11 Transfer: storage folder; network slices Blocked (Q-003); cloud Deferred | Blocked | merge of feature/storage-transfer
2026-12-08 | 11 Transfer: storage folder, review fix | Blocked | junctions above a part refused in source and target before a part is trusted; staging name and duplicate paths compared ignoring case; restore re-hash hand-off.
2026-12-08 | 11 Transfer: destination storage validation | Blocked | merge of feature/transfer-space. SECURITY.md 17 review of the path-based GetDiskFreeSpaceExW block (advisor, after 48b263d): passed. Review fixes: the space_at doc states the real NUL rule; the Tracked test adapter no longer claims MeasureFreeSpace.
2026-12-08 | 12 Jobs: queue and job control; persistence Blocked (Q-003 c) | Blocked | merge of feature/job-queue
2026-12-08 | 12 Jobs: queue review fix | Blocked | run takes only a prepared job and resume only a paused one, so a paused job cannot bypass the limit; a retry checks the current devices and refuses other ones; worker slot hand-off.
2026-12-08 | 13 Restore: engine core for user environment variables (ADR 0005); 15 Blocked on Q-004 (plugin runtime) | In Progress | merge of feature/restore-variables
2026-12-08 | 13 Restore: review fix | In Progress | restore runs once per job (a second call wrote, then lost the rollback value); payloads must be listed in the package and name the approved variable; 15 split: permission model Pending, runtime host Blocked (Q-004).
2026-12-08 | 15 Plugins: version pinning, rollback, safe plugin ids; permission model found Completed by item 2 | In Progress | merge of feature/plugin-versions
2026-12-08 | 15 Plugins: review docs fix | In Progress | history order wording; channels and resource limits tracked; item 2 row points to update/roll_back.
2026-12-08 | 13 Restore: Windows variable store (registry WriteKey, private-hive fixture); stray blank log line removed | In Progress | merge of feature/windows-variable-store
2026-12-08 | 13 Restore: SECURITY.md 17 review of registry WriteKey, private_hive, open_with | after 3727e0d: passed | test fixture dropped its folder before its hive and left temp files; fixed, leftovers removed; non-elevated host check added.
2026-12-08 | 14 Verification: verify restored variables; 13 Manual items decided (Done = Completed with Warnings) | In Progress | merge of feature/verify-variables
2026-12-08 | 14 Verification: review fix | In Progress | PATH merge and verification share one expansion rule (restore had reported Completed for a PATH verify failed); a manual step recorded first no longer blocks restore; combined summary state tracked.
2026-12-08 | 14 Reporting: report summary state lowered by verification | In Progress | merge of feature/report-summary
2026-12-08 | 14 Reporting: review fix | In Progress | tiles and rows use the same reported outcome as the headline (counts had kept raw restore outcomes); retry hand-off.
2026-12-08 | 13 Restore: rollback of written variables | In Progress | merge of feature/restore-rollback; SECURITY.md 17 review of the RegDeleteValueW block pending before merge
2026-12-08 | 13 Restore: rollback review fix | In Progress | SAFETY comment on RegDeleteValueW rests on handle liveness, not rights; consent and reporting hand-offs to item 16. SECURITY.md 17 review of WriteKey::delete (RegDeleteValueW) and the test-only load_hive: after 850fe39 plus this fix: passed.
2026-12-08 | 13 Restore: notify running programs (WM_SETTINGCHANGE) | In Progress | merge of feature/announce-environment; SECURITY.md 17 review of the SendMessageTimeoutW block pending before merge
2026-12-08 | 13 Restore: notify review fix | In Progress | item 12 shutdown row: own window receives the broadcast. SECURITY.md 17 review of broadcast_environment_change (SendMessageTimeoutW): after a58cf79: passed.
2026-12-08 | 14 Reporting: job start and end times in the report | In Progress | merge of feature/job-timestamps
2026-12-08 | 14 Reporting: transfer results in the report | In Progress | merge of feature/report-transfer
2026-12-08 | 14 Reporting: transfer review fix | In Progress | with_transfer replaces earlier sessions (documented); integrity-before-restore hand-off to item 16.
2026-12-08 | 14 Reporting: restore results, warnings and errors in the report | In Progress | merge of feature/report-restore
2026-12-08 | 14 Reporting: restore results review fix | In Progress | table test over every restore result mapping; refused-restore reason hand-off; mutation count in 59f5e79 corrected (8, not 9).
2026-12-08 | 14 Reporting: CSV items export; Q-005 raised (PDF needs a crate) | In Progress | merge of feature/report-csv
2026-12-08 | 14 Reporting: CSV review fix | In Progress | Q-005 crate bullets limited to crates.io descriptions; SPEC.md 7 citation; BOM hand-off. PushNotification sent for Q-005.
2026-12-08 | 14 Reporting: HTML report export | In Progress | merge of feature/report-html
2026-12-08 | 14 Reporting: HTML review fix | In Progress | transfer method labels are the TransferCfg mockup's card titles.
2026-12-08 | 12 Job management: destination revalidation on resume | In Progress | resume takes the destination as it is now; checkpoint row split, integrity moved to the persistence row.
2026-12-08 | 12 Job management: checkpoint contents and recovery validation | In Progress | MigrationJob::checkpoint and recovery::checkpoint::validate.
2026-12-08 | 12 Job management: destination recheck on start and run | In Progress | start, run and resume share one check; start_next holds at a blocked head.
2026-12-08 | 15 Plugin infrastructure: release channels and resource limits | In Progress | PluginSettings on install; limits on the mockup's slider ranges.
2026-12-08 | 15 Plugin infrastructure: storage folders | In Progress | PluginStorage create and remove, junctions never followed.
2026-12-08 | 15 Plugin infrastructure: sources | In Progress | PluginOrigin; Verified only official + valid signature.
2026-12-08 | 15 Plugin infrastructure: PluginRelease refactor and tool dependencies | In Progress | per-version tools; duplicates refused.
2026-12-08 | 15 Plugin infrastructure: install and update events | Blocked | manage_plugins use case records plugin events; only the runtime host (Q-004) remains.
2026-12-08 | 13 Restore engine: rollback events | In Progress | roll_back_restore use case records restore-rolled-back complete/partial; recovery events split out, blocked on Q-003 (c).
2026-12-08 | 12 Job queue: slot held until the worker stops | In Progress | JobQueue hold/release; resume and retry refuse a held job; pause on a restore handed to item 16.
2026-12-08 | 12 Job management: workers and graceful shutdown | Blocked | jobs::worker (std threads, bounded channel); late outcomes kept; only persistence (Q-003 (c)) remains.
2026-12-08 | 1 UI shell: license notices | Blocked | Q-006 raised (where to show notices); item 9 backups marked Blocked (Q-003 (c), package payloads). Nothing else doable before 2026-12-10.
2026-12-08 | 1 UI shell: Q-002 answered | In Progress | shared.css is the source for values DESIGN.md lacks; dark secondary text slate-300; DESIGN.md §4.5 added; four item 1 slices unblocked. | docs/q002-stylesheet-tokens
2026-12-08 | 1 UI shell: components, buttons and marks | In Progress | Button, icon button, link, badge, dot, count, chip, pill; reference renders via the canvas runtime in Edge headless; widths match the browser within 0.05px. | feature/ui-components
2026-12-08 | 1 UI shell: button label contrast | In Progress | Q-007 raised (rendered dark labels 2.36-3.75:1 vs declared white 4.76:1 or more except Dark primary hover 3.41:1); provisional default follows the render; DESIGN.md §4.5 corrected. | docs/q007-button-label-contrast
2026-12-08 | 1 UI shell: components, surfaces and content | In Progress | Card sections, callout, stat, kv, icon tile, empty state, bars, stack, timeline, log, meter, hr; heights match the browser; tabular figures via a generated Inter subset; probe.py and diff.ps1 tooling. | feature/ui-surfaces
2026-12-08 | 1 UI shell: surfaces review fixes | In Progress | Toned callouts and timeline dots fill under their transparent border (dots were 23px, now 24px); diff.ps1 -Mask; columns stretch approximation recorded. | feature/ui-surfaces
2026-12-08 | 1 UI shell: components, form controls | In Progress | Input, select with popup, search, switch, checkbox, range, segmented control, tabs, option card, field; sizes match the browser; native control colors sampled from Edge; mutation-checked tests. | feature/ui-form-controls
2026-12-08 | 1 UI shell: components, table and floating surfaces | In Progress | Table with the browser's automatic column layout and line-box cell heights; menu, toast stack, tooltip, stepper; sizes match the browser; mutation-checked tests. Modal and drawer remain. | feature/ui-table-overlays
2026-12-08 | 1 UI shell: modal, drawer and scrim | In Progress | Modal (header, body, footer, large, 90% max height) and drawer over the scrim on egui's modal; boxes match the browser within 0.05px; Escape closes; footer buttons in document order for Tab; mutation-checked tests. Shared components item done. | feature/ui-modal-drawer
2026-12-08 | 1 UI shell: Main shell | In Progress | Sidebar, top bar, breadcrumbs, screen search, theme and application menus, About and Quit; sizes match the browser; Q-008 raised (logo asset, prototype texts), provisional placeholder; mutation-checked tests. | feature/ui-main-shell
2026-12-08 | 1 UI shell: brand logo | In Progress | `Icon.png` is the mockup's logo blob (missed when raising Q-008); sidebar draws it from a 56px export; Q-008 narrowed to prototype texts. | feature/ui-brand-logo
2026-12-08 | 1 UI: Dashboard (read-only) | In Progress | All eight widgets on the 12-column grid with container-query spans and stretched rows, header, Add widget menu, layout saved; SimulatedWorkspace behind the Workspace trait ticks once a second; shell gains job and connection pills, counts, toasts; boxes match Edge Light and Dark; mutation-checked tests. Corrected the shell note that hid the connection pill. Customize mode next. | feature/ui-dashboard
2026-12-08 | 1 UI: Dashboard Customize mode | In Progress | Size picker, move, hide, remove, drag and drop, hidden-widget chips, Reset layout toast, empty state; card headers shrink and wrap the title like flex; boxes match Edge at 1152, 672, and 1010, screenshots Light and Dark at 1152; mutation-checked tests. | feature/ui-dashboard-customize
2026-12-08 | 1 UI: New Migration and wizard chrome | In Progress | Stepper, wizard footer, and New Migration (device options, route checks, agent approval dialog); gates in the application layer; placeholders keep Continue disabled; boxes match Edge at 1152 and 672, screenshots Light and Dark; Q-009 raised (approval per destination, provisional); mutation-checked tests. | feature/ui-new-migration
2026-12-08 | 1 UI: Read-only Diagnostics step | In Progress | Run, pause for permission, simulated elevation, done; run state in the application layer; footer gate; reset on new source and New Migration; boxes match Edge at 1152 and 672, screenshots Light and Dark in three states; capture script gains scroll and wait steps; mutation-checked tests. | feature/ui-diagnostics
2026-12-08 | 1 UI: Application Scanner step | In Progress | Start, ten categories, snapshot, source change and re-validation; scan state in the application layer; `.split` collapses on the window width; footer gate; reset on new source and New Migration; boxes match Edge at 1152 and 672, screenshots Light and Dark in three states; mutation-checked tests. | feature/ui-scanner
2026-12-09 | 1 UI: Item Selection step | In Progress | Catalog and selection in the application layer (locked items never selectable, recommended skips secrets and drivers); table with sort, filters, chips, empty state, footer, details drawer; CSS min-content for table columns; architecture guard ignores string literal contents; boxes match Edge at 1152, 672 and in the drawer; screenshots Light and Dark in three states; mutation-checked tests. | feature/ui-items
2026-12-09 | 1 UI: Migration Methods step | In Progress | Method per selected item in the application layer (offered methods only, dropped on deselect, apply recommended fills unset rows); table with per-row select, notes, footer count, empty state, gate with unset count; CSS line breaking in typography (hanging trailing space, words never split) replacing min_content and the Dashboard wrap workarounds; select label cut where Edge cuts it; boxes match Edge at 1152 and 672; screenshots Light and Dark in two states; mutation-checked tests. | feature/ui-methods
2026-12-09 | 1 UI: Dependencies step | In Progress | Needed dependencies and decisions in the application layer (only items being migrated, present ones take no decision, cleared on New Migration); stats, dependency cards with the segmented decision, empty state, footer gate; `form::seg_width`. Edge match at 1152 and 672, screenshots Light and Dark; the diff caught "Needed by" in catalog order instead of the dependency's. Next: Package Configuration step. |
2026-12-09 | 1 UI: Package Configuration step | In Progress | Passphrase kept in a cleared page buffer, masked by the app's layouter (egui masks only in its default one); Generate from the OS generator instead of the mockup's Math.random words; length rule shared with Passphrase::new; Secrets behind a danger dialog; shared .split. Edge match at 1152 and 672, screenshots Light and Dark. Next: Backup Configuration step. |
2026-12-09 | 1 UI: Backup Configuration step | In Progress | Policy switches (turning backups off asks first), locations from the devices, retention, estimate from the workspace's conflicts; page_title for a header without actions (no empty line under a wrapped subtitle); Continue ungated. Edge match at 1152 and 672, screenshots Light and Dark. Next: Transfer Configuration step. |
2026-12-09 | 1 UI: Transfer Configuration step | In Progress | Six methods from the devices (cloud off until Settings), options card, gate; device lookups shared with Backup. Edge match at 1152 and 672, screenshots Light and Dark. Found: 12px badge text 1px low (shared component), added as a roadmap item. Next: Package Validation step. |
2026-12-09 | 1 UI: badge text vertical position | In Progress | 12px badge labels floored to the pixel above (Edge), seg and count unchanged (they matched); glyph rows checked on Transfer, Package, Dependencies; 5 mutants killed. Next: Package Validation step. |
2026-12-09 | 1 UI: Package Validation step | In Progress | Validation run in the workspace (8 checks, one a second, from selection, skipped deps, destination free space); stats, result callout, checks card; a run resets when its inputs change and counts only for its destination; failed-check gate asked as Q-011 (mockup kept). Edge match at 1152 and 672, not run and done; screenshots Light and Dark. Found: tabular hyphen narrower (font), added as a roadmap item. Next: Tabular hyphen, then Migration Preview. |
2026-12-09 | 1 UI: tabular hyphen | In Progress | Tabular font rebuilt with all 38 `tnum` characters (old hash reproduced first); Validation's package name matches Edge's ink. Next: Migration Preview step. |
2026-12-09 | 1 UI: Migration Preview step | In Progress | Summary, risk and steps in the application layer; filter, risk chips, opening rows, empty state, Effects and Not migrated cards; auto-fit grid shared with Validation; backups-off line differs from the mockup (Q-012). Edge match at 1152 and 672, closed and open; screenshots Light and Dark. Next: Conflicts step. |
2026-12-09 | 1 UI: Conflict Resolution step | In Progress | Resolutions in the workspace (set, safest, reset on New Migration; unoffered refused); stats with the Resolved bar, a card per conflict with its table and options, empty state, gate; collapsed-border table widths now match Chrome. Edge match at 1152 and 672; screenshots Light and Dark. Next: Final Confirmation step. |
2026-12-09 | 1 UI: Final Confirmation step | In Progress | Facts from the mockup's formulas, three statements and the typed name; Start asks again, then `start_job` re-checks `start_blocker` (6 reasons, tested in order); MX-2044 starts, earlier steps lock; resolutions keyed by destination; disabled primary edge fixed. Edge match at 1152 and 672; screenshots Light and Dark. Next: Migration Progress step. |
2026-12-09 | 1 UI: Migration Progress step | In Progress | Job model (items, transfer, elapsed, reason; weighted items; final status from item outcomes; focus, 1×/4× speed, interrupt, cancel); page with header actions, note, job card, items, log, other jobs, cancel dialog, gate; pill follows its job; interrupted wizard job blocks a new start; skipped items not reported as restored (Q-014). Edge match at 1152 and 672; 4.2%/4.3%. Next: Recovery (the way out of an interrupted wizard job), then Verification. |
2026-12-09 | 1 UI: Recovery page | In Progress | Recoverable jobs (interrupted or failed with a checkpoint); per-job checkpoint validation gates Resume; Discard cancels interrupted or failed jobs behind a danger dialog; NeedsRecovery only for a job Recovery lists; Dashboard's Recover and the Active Job widget share `OpenJob`; fixed three texts with runs of spaces (heredoc lost `\` line continuations). Edge match at 1152 and 672; 3.9%/4.0%. Next: Verification step. |
2026-12-09 | 1 UI: Verification step | In Progress | Verify a finished job one item a second (per-job run shared with Recovery as `JobRun`); outcomes moved to `workspace.rs` (`item_outcome`, `job_results`) for Results; stats, filter chips, wrapping toolbar, results table, outcome callout, gate. Edge match within 0.05 at 1152, 750, 672; screenshots 1.8% idle, 4.8% Light, 5.0% Dark. 36 of 36 mutants killed. Next: Results step.
2026-12-09 | 1 UI: Results step | In Progress | Status callout, dotted stat tiles, items table with Retry (`retry_item`, per-job `retried` feeding `job_results`), Not migrated, Next steps with a Roll back dialog, Copy summary; `Button::align_start`. Edge match within 0.05 at 1152 and 672 in four states; screenshots 4.3% Light, 4.4% Dark. 32 of 32 mutants killed (the start_job retain stays: the wizard reuses MX-2044). Next: remaining pages.
2026-12-09 | 1 UI: Job Center | In Progress | Active, Queue and History tabs; Parallel jobs limit (`parallel_jobs`); Start now, move, Retry, Cancel dialog (queued too); details drawer; empty states; `JobSummary` source, destination, started; `Table` widens past its container. Edge match within 0.1 at 1152 and 672; screenshots 2.5%-4.5% Light, 2.6% Dark. 39 mutants killed, and a `Table` width option whose mutant survived was removed. Next: Devices. |
2026-12-12 | 1 UI: Device Manager | In Progress | Page, toolbar (search, role chips, Table/Cards seg), table and cards views, Remove trust dialog, Add device form; filter, sort and click-through intents tested; all five checks pass. Add device stays untrusted/offline per SECURITY.md 5.2 (mockup adds trusted; noted). Pending: Edge box-match and screenshots — the mockup runtime is unavailable in this session. On feature/ui-devices, not merged until the fidelity pass runs. Next: Device Details, then the fidelity pass. |
2026-12-12 | 1 UI: Device Details | In Progress | Seven tabs over the new `DeviceDetails` workspace data; header tile, Device select, Use as source/destination (wizard reset), Snapshot's scanner hand-off; trusted badge honest for untrusted devices; unit and rendered-text tests; all five checks pass. Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-devices, unmerged. Next: Device Discovery.
2026-12-12 | 1 UI: Device Discovery | In Progress | Scan network with the 6-step progress bar, found-host cards, the pair dialog with the generated XXX-XXX code; `pair_device` sets trust only on a completed pairing (SECURITY.md 5.2), `ignore_found` drops a host until the next scan; click-through tests cover scan, ignore, pair and the dialog; all five checks pass. Deviations: the pairing code is display-only (Q-003), fixed fallback code when the OS generator fails. Pending: Edge box-match and screenshots with the Device Manager's. On feature/ui-devices, unmerged.
2026-12-12 | 1 UI: Devices-group Diagnostics view | In Progress | The Devices group's fourth view draws the wizard's Read-only Diagnostics page for the selected device; `migration/diagnostics.rs` takes a device id, `pages::show` routes `devices/diagnostics`; the Manager's action selects and resets the shared run, the page's Run diagnostics starts it; routing and reset tests; all five checks pass. Pending: Edge box-match with the Devices group's. On feature/ui-devices, unmerged.
2026-12-13 | 1 UI: Package Manager | In Progress | Header (Import, New package), Library (search, validation chips with counts, sortable table with the locked Encryption badge, Validate/Export/Delete, details drawer), Import (simulated drop zone, files on connected storage, Unverified note), Export (package and destination selects, SHA-256 checkbox, passphrase-never-exported caption), Storage (segmented capacity stack, backups list with badges); new workspace data (PackageSummary, ImportablePackage, BackupSummary); unit and rendered-text tests; all five checks pass. Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-packages, merged to main.
2026-12-13 | 1 UI: Notifications | In Progress | Do-not-disturb switch (hides toasts, notifications keep arriving), Mark all as read, nine filter chips with live counts, list card (pinned first, unread on surface2, priority-toned tiles, Pin/read/Delete), per-filter empty states, details drawer with Open target routing to the related screen; workspace gained Notification, Priority, NotificationKind, TargetPage and do_not_disturb; unit and rendered-text tests; all five checks pass. Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-notifications, merged to main.
2026-12-13 | 1 UI: Plugin Manager | In Progress | Runtime badge, Installed/Available tabs with counts and the updates badge, search, plugin cards with enable switch, trust/channel/pinned/update badges and install/update reviews, per-tab empty states, details drawer (unverified callout, permissions with risk badges and the nothing-granted-silently caption, CPU and memory sliders, version history with Roll back and pin, Uninstall); the mockup's seven plugins verbatim; unit and rendered-text tests; all five checks pass. Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-plugins, merged to main.
2026-12-13 | 1 UI: Settings | In Progress | Eleven-section nav and cards, theme segmented control, danger dialogs, path-validated store input, Dashboard widget switches, About with CARGO_PKG_VERSION; workspace gained Settings, Setting, SettingFlag and the set_setting/set_flag/set_store_path/reset_settings methods; set_setting(Parallel) also moves parallel_jobs, Transfer's cloud method follows settings.cloud; unit and rendered-text tests; all five checks pass. Deviations: About texts keep prototype wording (Q-008). Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-settings, merged to main.
2026-12-13 | 1 UI: Settings persistence | In Progress | Settings saved under storage key `settings` on every eframe save and restored at startup; do-not-disturb stays session-only; all five checks pass. On feature/settings-persist, merged to main.
2026-12-13 | 1 UI: Reports | In Progress | Job select and Export jump, seven read-only tabs (Summary tiles and outcome callout, Items, Verification, Inventory, Packages, Audit log with the never-logged-secrets caption, Export with format select, include checkboxes and safety callout); no new workspace data — drawn from job_results, snapshot and packages; GenerateReport raises the mockup's simulated toast (item 14 owns real formats); unit and rendered-text tests; all five checks pass. Pending: Edge box-match and screenshots (runtime unavailable). On feature/ui-reports, merged to main.
2026-12-13 | 9 Packages: build in memory | Completed | Resumed from the stash on feature/package-build exactly per the stored plan: vetted serde_json 1.0.157, applied the stash's src/ code, added the pin and the dead-code attribute; `build_package(plan, snapshot)` builds the manifest with entries, hashes and sizes in memory, no disk writes; unit tests over the manifest rules; all five checks pass. On feature/package-build, merged to main.
2026-12-13 | 9 Packages: write and read | Completed | `src/migration/packages/store.rs` writes a package as a directory (manifest.json, its SHA-256, entry files, and metadata/crypto.json with the salt when anything is encrypted) into an empty caller-supplied directory only, and reads it back verifying the manifest hash and entry sizes; secrets sealed per item 10's crypto; unit tests over the refusal and round-trip paths; all five checks pass. On feature/package-store, merged to main.
2026-12-13 | 14 Report export: JSON | Completed | `reporting::json::report_json` mirrors the HTML export's sections in one pretty-printed JSON object (job, source and destination, times, transfer, tile counts, items, unsupported items, dependencies, notices); vetted serde_json 1.0.157; unit and round-trip tests; all five checks pass. On feature/report-json, merged to main.
2026-12-13 | 13 Other methods escalated | Blocked | Wrote Q-015 to QUESTIONS.md: what a file-based item packages and where restore writes it is not covered by any document, and the decision crosses items 5, 7, 9 and 13. The slice is Blocked, listed under Blockers; the engine keeps reporting such items Waiting with no outcome. Also refreshed the stale Q-005 blocker line (JSON export done). PushNotification sent. Next: nothing unblocked outside the fidelity pass.
2026-12-13 | 4 Device persistence | Completed | `DeviceStore` in `src/application/services/device_store.rs` writes every remote device and the manual-id counter to `devices.json` via `infrastructure::persistence::write_atomic` (a staged tmp file flushed and renamed over the target; a failed rename leaves the old file whole), and reads it back strictly: version 1 only, and a missing field, unknown label, duplicate id or address, unusable address, a stored `local` id, or a counter behind a stored id refuses the whole file — nothing defaulted or skipped. The local device is never stored; a stored device keeps its recorded trust and status verbatim (`SECURITY.md` §5.2); a refused load leaves file and registry untouched; `load_stored` takes over the counter so a manual id is never reused across a restart. Unit tests over round-trip, refusal and atomic-save paths; all five checks pass. The store is not wired to the shell yet (item 16). On feature/device-persistence, merged to main.
2026-12-13 | 4 Pairing: identity and codes | Completed | Device identity (one per install: ECDSA P-384 self-signed certificate via rcgen 0.14.12; the certificate's SHA-256 fingerprint is the DeviceId, so a pinned fingerprint and a device id are the same bytes; Debug shows only id, name and fingerprint, never certificate or key; from_der_parts rebuilds it for the persistence slice) and pairing codes (six characters from getrandom over a Crockford-style base-32 alphabet without I/L/O/U so the mockup's XXX-XXX by-eye comparison is safe; matches compares constant-time, tolerant of case and separators); rustls 0.23.48 with the ring provider, features exactly per the approved Q-003 recommendation, both crates vetted and allowlisted, cargo deny passes; unit tests over identity round-trips and code parse/compare; all five checks pass. Next: the TLS transport slice. On feature/pairing-primitives, merged to main.
2026-12-14 | 4 Pairing: secure channel configurations | Completed | `infrastructure::networking::secure_channel`: TLS 1.3-only client and server rustls configurations whose trust decision is a pinned certificate fingerprint — the client pins the exact peer and presents its own identity, the server accepts only paired fingerprints with client auth mandatory, and the local device's own identity is refused as a peer at configuration time (`SECURITY.md` 5.2); ring provider kept behind a documented `#[expect(deprecated)]` (aws-lc-rs not allowlisted); seven tests drive both handshake sides single-threaded over a non-blocking in-memory duplex (with `write_vectored`, so a fatal alert queued behind a first chunk still reaches the peer), covering the happy channel, version and mutual pinning, data both ways, wrong-pin and unpaired-client refusals, and the own-identity refusal; all five checks pass. The pairing session slice builds sockets and the code exchange on top. On feature/pairing-transport, merged to main.
2026-12-14 | 4 Discovery: mDNS advertisement and browse | Completed | `infrastructure::networking::discovery` on mdns-sd 0.22.1 (default features off: the sync flume API suffices in this threaded app and dropping `logging` keeps the `log` crate out, since the project logs via tracing; vetted with scripts/vet_crate.py, allowlisted, cargo deny passes). `Discovery` owns one mDNS daemon thread: `advertise(instance, port)` registers `_migratex._tcp.local.` (label within RFC 6763 §7.2's 15 bytes) and its `Advertisement` guard unregisters on drop; `browse(own_instance, timeout)` collects devices once each, ordered by instance name, stopping cleanly at the deadline with `stop_browse` on every return path. Found records are plain data — instance name, one address (IPv4 preferred), port — never trust: discovery finds a device, pairing stays a separate user-approved step (`SECURITY.md` §5.2). `enable_addr_auto` keeps interface enumeration out of this slice; host-name conflicts resolve per RFC 6762 §9. Pure mapping (`record_from_resolved`, `pick_address`) pinned by tests built through the public `ServiceInfo` API because `ResolvedService` is `#[non_exhaustive]`; a flaky live loopback round trip was stabilized before merge; all five checks pass (832 tests). Next: the slice that wires discovery into the workspace. On feature/discovery-mdns, merged to main.
2026-12-14 | 4 Discovery: name-conflict reports and LAN addresses | Completed | `Discovery` subscribes to the mDNS daemon's event monitor and reads its status: `take_conflicts` drains the daemon's RFC 6762 §9 rename reports into `NameConflict` (original and renamed names, ServiceInstance or HostName kind by record type, interface), so the user sees the renamed device instead of two identical entries; the monitor channel is fixed-size and drops events when full, so reports are best-effort and the UI drains on every pass. `lan_addresses` reads the daemon's running status — every non-loopback address of the enabled interfaces, IPv4 before IPv6, sorted and deduplicated — so this computer's LAN address needs no platform interface enumeration; a two-second silence becomes `DiscoveryError::Unresponsive`. Pure event reduction pinned by tests, and a live two-daemon test proves a real instance-name clash is resolved and reported; all five checks pass (836 tests). On feature/discovery-conflicts, merged to main.
2026-12-14 | 4 Discovery: workspace backing service | Completed | `DiscoveryService` in `src/application/services/discovery_service.rs` is the workspace's discovery backing over item 4's mDNS `Discovery`: it owns this computer's long-lived daemon (advertisement with replace-on-re-advertise, the name-conflict monitor, `lan_addresses`) and runs every scan on its own short-lived daemon in a worker thread so a slow browse never blocks rendering — `start_scan` hands the browse to the thread, `poll` (the UI calls it every pass) collects the result when done, and a finished-but-unpolled scan is dropped by the next `start_scan` so the workspace always shows the latest scan. One scan at a time; a finished scan never blocks a new one; a panicking worker surfaces as `DiscoveryServiceError::Thread` and the next scan rebuilds. Found devices stay plain records — no trust, no compatibility claims (`SECURITY.md` §5.2); `ignore` filters an instance for this session's scans. Eight tests (live mDNS where the environment allows multicast; waits outlast the browse timeout because parallel tests share this machine's interfaces); all five checks pass (844 tests). Not wired to the shell yet (item 16) — the discovery flow stays a simulation — so it sits behind a paired dead-code gate. Next for item 4: connection monitoring and the QR render; the pairing session stays Blocked on Q-016. On feature/discovery-wiring, merged to main.
2026-12-14 | 12 Jobs: sealed queue state and checkpoint storage | Completed slice | merge of feature/job-state-persistence
2026-12-14 | 12 Recovery: resume an interrupted restore and record the event | Completed slice | merge of feature/recovery-resume
2026-12-14 | 9 Backups: sealed registry with retention | Completed slice | `application::services::backup_registry::BackupStore` keeps the taken backups plus when each was taken in `backups.state` (sealed AES-256-GCM under a locally generated `backups.state.key` beside it, shared `state_crypto` with `jobs::persistence`, nonce counter in the file, `write_atomic`); strict read-back refuses a bad or foreign file and leaves it in place; `StoredBackup::is_expired` only offers removal, never removes. 7 tests; all five checks pass (866 tests). On feature/backups-store, merged to main.
2026-12-14 | 12 Persistent queue state row | Docs fix: marked Completed; the recovery wiring it listed as remaining is `resume_restore` plus `SecurityEvent::RestoreResumed`, recorded under item 13's recovery row | docs/item12-row (merged)
2026-12-14 | 12 Persistence: the installation state folder | Completed slice | merge of feature/state-folder
2026-12-15 | 12 Queue: record the time each job was queued | Completed slice | merge of feature/queued-time
2026-12-15 | 12 Queue: rebuild the queue a restart shows | Completed slice | merge of feature/stored-queue-rebuild
2026-12-15 | 16 Report export: write the file | Completed slice | merge of feature/report-export-writer
2026-12-15 | 4 Pairing: exporter-derived code and attempt limit (Q-016) | Completed slice | merge of feature/pairing-exporter
2026-12-15 | — Questions: recorded the owner's answers to Q-004 to Q-018 and applied them to ROADMAP (PDF Deferred, plugin runtime Pending, licenses Pending, pairing and item 16 unblocked) | Completed | merge of docs/questions-sync
2026-12-15 | 4 Pairing: the pairing session over TLS 1.3 sockets | Completed slice | merge of feature/pairing-session; both sides record the peer certificate, derive the code from the exporter, swap names; the server charges attempts per peer address before the handshake; 893 tests, all five checks pass
2026-12-15 | 10 Device credentials: keep this installation's pairing identity sealed at rest | Completed slice | merge of feature/identity-persistence; AES-256-GCM under a local key file beside it, strict read-back through DeviceIdentity::from_der_parts, a refused file never replaced; 892 unit tests plus 5 architecture and 2 dependency tests, all five checks pass
2026-12-15 | 15 Plugin runtime: JSON-RPC 2.0 message layer | Completed slice | merge of feature/plugin-rpc-codec; one message per line, validated into request/notification/success/failure with the specification's codes, 1 MiB frame bound both ways; 915 unit tests plus 5 architecture and 2 dependency tests, all five checks pass
2026-12-22 | 1 UI shell: Device Manager Edge box-match | Completed slice; screenshots pending | merge of feature/devices-edge-fidelity
2026-12-22 | 1 UI shell: Device Details Edge box-match | Completed slice; screenshots pending | merge of feature/device-details-edge-fidelity
2026-12-22 | 1 UI shell: Package Manager Edge box-match | Completed slice; screenshots pending | merge of feature/packages-edge-fidelity
2026-12-22 | 1 UI shell: Notifications Edge box-match | Completed slice; screenshots pending | merge of feature/notifications-edge-fidelity
2026-12-22 | 1 UI shell: Plugin Manager Edge box-match | Completed slice; screenshots pending | merge of feature/plugins-edge-fidelity
2026-12-22 | 1 UI shell: Settings Edge box-match | Completed slice; screenshots pending | merge of feature/settings-edge-fidelity
2026-12-22 | 1 UI shell: Reports Edge box-match | Completed slice; screenshots pending | merge of feature/reports-edge-fidelity
2026-12-22 | 1 UI shell: select accessible name and value | Completed | merge of fix/select-accessible-value
2026-12-22 | 1 UI shell: Device Discovery Edge box-match | Completed slice; screenshots pending | merge of feature/discovery-edge-fidelity
2026-12-22 | 1 UI shell: text box, slider and note checkbox accessible names | Completed | merge of fix/input-accessible-name
2026-12-22 | 1 UI shell: color comparison of every screen, Light and Dark | Completed slice; 19 screens partly compared | merge of feature/fidelity-colors
2026-12-22 | 1 UI shell: 672px pages read by script; Plugin caption wrap; dump width corrected | Completed slice | merge of feature/fidelity-narrow
2026-12-22 | 4 Device management: connection status monitoring | Completed | merge of feature/connection-monitoring
2026-12-22 | 15 Plugin infrastructure: process host; Q-019 raised (LAN transfer protocol) | Completed slice | merge of feature/plugin-process-host
2026-12-22 | 15 Plugin infrastructure: process resource limits (Windows job object) | Completed slice | merge of feature/plugin-process-limits
2026-12-22 | 15 Plugin infrastructure: ADR 0006, AppContainer for plugin processes | Completed slice (decision only) | merge of docs/adr-plugin-appcontainer
2026-12-22 | 15 Plugin infrastructure: AppContainer for plugin processes (ADR 0006) | Completed slice | merge of feature/plugin-appcontainer
2026-12-22 | 16 UI integration: reports folder; Q-020 raised (first application strategy) | Completed slice | merge of feature/reports-folder
2026-12-22 | 16 UI integration: local time behind the platform adapter | Completed slice | merge of feature/local-time
2026-12-22 | 16 UI integration: empty states for Reports and Results | Completed slice | merge of feature/empty-workspace
2026-12-22 | 16 UI integration: local workspace with this computer and stored devices | Completed slice | merge of feature/local-workspace
2026-12-22 | 16 UI integration: local workspace diagnostics and this computer's details | Completed slice | merge of feature/local-diagnostics
2026-12-22 | 16 UI integration: local workspace source scan | Completed slice | merge of feature/local-scan
2026-12-22 | 16 UI integration: local workspace items and selection | Completed slice | merge of feature/local-items
2026-12-22 | 16 UI integration: rescan reports dropped selections; discovery split, announcing and pairing blocked on Q-021 | Completed slice | merge of feature/rescan-notice
2026-12-22 | 16 UI integration: local workspace discovery scan and ignore | Completed slice | merge of feature/local-discovery
2026-12-22 | 16 UI integration: local workspace validation of package contents | Completed slice | merge of feature/local-validation
2026-12-22 | License notices: About dialog and notices file | Completed | merge of feature/license-notices
2026-12-22 | Local workspace jobs: Start needs a checked package file (slice) | Completed | merge of feature/start-needs-written-package
2026-12-22 | Local workspace jobs: size totals (Q-022 raised) | Blocked on Q-022 | merge of docs/q-022-data-size
2026-12-22 | Local workspace jobs: Secrets switch reaches validation (slice) | Completed | merge of feature/validate-secrets
2026-12-22 | Local workspace jobs: package file (Q-023 raised) | Blocked on Q-023 | merge of docs/q-023-package-write
2026-12-22 | 1 UI shell: color comparison in the mockups' state | In Progress | merge of test/color-dump-mockup-state
2026-12-22 | Local workspace jobs: data size leaves out manual installs (Q-022) | Completed | merge of feature/data-size-skips-manual
2026-12-22 | Local workspace jobs: package store folder and removal (Q-023 slice) | Completed | merge of feature/package-store-folder
2026-12-23 | Local workspace jobs: Validate writes and reads back the package (Q-023) | Completed | merge of feature/validate-writes-package
2026-12-23 | Local workspace announcing: "Allow this PC to be found" (Q-021 slice) | Completed | merge of feature/allow-this-pc-to-be-found
2026-12-23 | Local workspace pairing: listener for attempts (Q-021 slice) | Completed | merge of feature/pairing-listener
2026-12-23 | Local workspace pairing: incoming requests (Q-021 slice) | Completed | merge of feature/incoming-pairing
2026-12-23 | Local workspace pairing: Pair device runs a session (Q-021 slice) | Completed | merge of feature/outgoing-pairing
2026-12-23 | Local workspace presence: answer paired devices while discoverable (Q-021 slice) | Completed | merge of feature/presence-responder
2026-12-23 | Discovery: hint when a found host is at a stored device's address (Q-021 slice) | Completed | merge of feature/announced-hint
2026-12-23 | Local workspace: tell the user when the network renames this PC (Q-021 slice) | Completed | merge of feature/renamed-notice
2026-12-23 | LAN transfer: ADR 0007 and one-stream transfer over the pinned channel (item 11 slice) | Completed | merge of feature/lan-transfer-protocol
2026-12-23 | LAN transfer: package folder to one stream and back (item 11 slice) | Completed | merge of feature/package-stream
2026-12-23 | LAN transfer: the receive listener, without its control (item 11 slice) | Completed | merge of feature/transfer-listener
2026-12-23 | Git user configuration: ADR 0008 and read-only collection (item 13 slice) | Completed | merge of feature/git-config-strategy
2026-12-23 | Git user configuration in the scan, under the development tools row (item 13 slice) | Completed | merge of feature/git-config-scan
2026-12-23 | Git user settings listed as an unsupported item (item 13 slice) | Completed | merge of feature/git-config-item
2026-12-23 | Git settings in the package builder (item 13 slice) | Completed | merge of feature/git-config-package. Correction: 24db2ef says the item-guard mutant failed a test; it passed until db9293d.
2026-12-23 | Git settings destination writer (item 13 slice) | Completed | merge of feature/git-config-restore. 137ead1 omits that no test fails without the link check: a junction is caught by the folder rule, and a file symbolic link needs a privilege.
2026-12-23 | Git settings: keeping the originals, sealed when sensitive (item 13 slice) | Completed | merge of feature/git-config-originals
2026-12-23 | Git restore writes only what Git would read (item 13 slice) | Completed | merge of feature/git-restore-reach
2026-12-23 | Q-026 raised: no approved screen restores a package on the receiving computer | Blocked on Q-026 | merge of docs/question-q026
2026-12-23 | Restore engine writes Git's settings (item 13 slice); Q-024 and Q-025 moved back under Open, where they had been misfiled | Completed | merge of feature/git-restore-engine
2026-12-23 | A sealed store that saved before loading would have repeated a nonce (backup, job state, identity) | Completed | merge of bugfix/state-nonce-reuse
2026-12-23 | A rollback after a resumed restore reported itself complete while earlier changes remained | Completed | merge of bugfix/rollback-after-resume
2026-12-23 | Git restore originals registered in the backup registry, first run and resume (item 13 slice) | Completed | merge of feature/git-restore-backup
2026-12-23 | Git restore: read-only inspect, conflict and file verification (item 13 and 14 slice) | Completed | merge of feature/git-restore-inspect
2026-12-23 | Git restore writes nothing where Git is redirected (item 13 slice) | Completed | merge of feature/git-restore-redirections
2026-12-23 | Flaky test seen once: local_workspace a_request_on_screen_is_not_replaced_or_followed (first pairing session failed); not reproduced in 6 full runs and 6 single runs, cause unconfirmed (suspect: its free test port taken before the listener binds) | Recorded | -
2026-12-23 | A job remembers the backup settings the user approved (local workspace jobs slice) | Completed | merge of feature/job-backup-policy
2026-12-23 | Environment variables are kept, sealed, before a restore writes over them (item 13 slice) | Completed | merge of feature/variable-backup
2026-12-23 | A rollback undoes variables from the job's kept records, including after a crash and resume (item 14 slice) | Completed | merge of feature/rollback-from-records
2026-12-23 | A rollback works without a restore report, after a crash or restart (item 14 slice) | Completed | merge of feature/rollback-without-report
2026-12-23 | Only an ended job is rolled back, so it cannot be resumed (item 14 slice) | Completed | merge of feature/rollback-ends-job
2026-12-23 | The validated package keeps the plan it was built from, for a job to take once (local workspace jobs slice) | Completed | merge of feature/validated-plan
2026-12-23 | A job records its package's path, and the package stays only once that job is saved (local workspace jobs slice); raised Q-027 | Completed | merge of feature/job-package-location
2026-12-23 | A received stream is unpacked into the store while no other transfer is taken (item 11 slice) | Completed | merge of feature/unpack-received
2026-12-23 | A send can be paused and resumed; the receiver reads its room per transfer (item 11 slice) | Completed | merge of feature/transfer-pause
2026-12-23 | The polled transfer socket yields before it pauses: loopback 32 to 220 MiB/s (item 11 slice) | Completed | merge of feature/transfer-speed
2026-12-23 | Device Manager measured at the narrow page and in Dark; the tile beside a wrapped name is centered | Completed | merge of test/devices-narrow
2026-12-23 | A test holds every screen's Dark layout to Light's; the mockups' boxes do not change with the theme either | Completed | merge of test/dark-layout
2026-12-23 | Every table scrolls inside its card when wider than the page; narrow starting states compared | Completed | merge of fix/table-scroll
2026-12-23 | Narrow page compared by tab and finished state; application names wrap in Device Details | Completed | merge of test/narrow-states
2026-12-23 | Device Diagnostics has the mockup's device select and title; removing d1 no longer leaves it selected (screenshots pending) | In Progress | merge of fix/diagnostics-picker
2026-12-23 | Clickable controls on each screen's opening tab and the item and job drawers have screen reader names | Completed | merge of fix/unnamed-buttons
2026-12-23 | Reports' Items, Verification and Audit log tabs compared at the narrow page; control names compared with the mockups on opening tabs | Completed | merge of test/narrow-reports
2026-12-23 | A lost transfer result no longer leaves a second package; a pause after the last data is ignored (ADR 0007) | Completed | merge of fix/transfer-duplicate
2026-12-23 | Progress page's activity log no longer squeezed to 64px low on the screen | Completed | merge of fix/short-log
2026-12-23 | Dashboard's MigrateX Agent texts centered in their row as in the mockup | Completed | merge of fix/dashboard-agent-row
2026-12-23 | Fidelity dump sets each screen's job state as its mockup board has it; Verify, Results and Jobs compared by script | Completed | merge of test/fidelity-job-state
2026-12-23 | Narrow-window drawers and dialogs need no comparison (fixed widths); mockup texts not found by script are fragments or state | Completed | merge of docs/narrow-overlays
2026-12-23 | Check-row and Jobs drawer titles use the 600 face the mockup renders | Completed | merge of fix/row-title-weight
2026-12-23 | The selected tab's underline is 1px, as Edge draws it | Completed | merge of fix/tab-underline
2026-12-23 | Devices group, Packages, Notifications, Plugins, Settings and Reports: screenshots match, rows Completed | Completed | merge of docs/device-pages-screenshots
2026-12-23 | Preview offers no risk chips when nothing rates risk | Completed | merge of fix/preview-unrated-risk
2026-12-23 | Unchecked conflicts read "Not checked" instead of none | Completed | merge of fix/conflicts-not-checked
2026-12-23 | Unchecked dependencies no longer read as none needed, and block Start | Completed | merge of fix/dependencies-not-checked
2026-12-23 | Tokens in plainly named variables are detected as secrets | Completed | merge of fix/token-detection-variables
2026-12-23 | The local workspace shows none of the sample's made-up text | Completed | merge of fix/local-fixture-text
2026-12-23 | Backup Configuration choices reach the migration plan | Completed | merge of fix/backup-choices-in-plan
2026-12-23 | Backup page and remaining texts claim nothing unavailable on real data | Completed | merge of fix/local-backup-page
2026-12-23 | A first restore run never adds to a backup already held under its job's id | Completed | merge of fix/first-run-backup
2026-12-23 | An item whose original could not be kept says why | Completed | merge of feat/why-originals-not-kept
2026-12-23 | A damaged backup registry can be reset without touching the originals (no UI yet) | Completed | merge of feat/reset-backup-registry
2026-12-23 | Stripe, Slack and Anthropic secrets are detected in values | Completed | merge of feat/vendor-token-prefixes
2026-12-23 | Diagnostics, Scanner, Package and Secrets texts claim only what real data backs; no preset store folder | Completed | merge of fix/local-unbacked-texts
2026-12-23 | Clear scan cache makes the next scan read every area again | Completed | merge of fix/clear-scan-cache
2026-12-23 | Settings that nothing reads are disabled and shown off on real data; no cloud offered | Completed | merge of fix/unread-settings
2026-12-23 | An area that fails a full reread keeps its items and selection | Completed | merge of fix/full-reread-keeps-failed
2026-12-23 | Connect is disabled on real data, where nothing connects yet | Completed | merge of fix/connect-unavailable
2026-12-23 | Swept for dead or sample-only controls: the Storage card named E:\MigrateX and the secrets export texts named private keys on real data | Completed | merge of fix/local-store-title
2026-12-23 | Structure and Compression are disabled on real data; raised Q-028 and Q-029 | Completed | merge of fix/package-options
2026-12-23 | Final Confirmation says no restore point is made on real data; the refusal of other backup places is now tested | Completed | merge of fix/backup-before-start
2026-12-23 | This computer is named by the Windows adapter (GetComputerNameExW); fixed a stale host test | Completed | merge of feat/computer-name
2026-12-23 | Transfer sending takes a bandwidth cap; raised Q-030 (plugin source) and Q-031 (backup list reset) | Completed | merge of feat/transfer-bandwidth-limit
2026-12-23 | A long computer name can be announced and paired | Completed | merge of fix/long-computer-name
2026-12-23 | Named what each unfinished row waits for; raised Q-032 and Q-033 | Completed | merge of docs/blocker-list
2026-12-23 | Item 1 marked Completed: every slice is Completed except the Deferred licence file, and the five checks pass | Completed | merge of docs/blocker-list
2026-12-23 | Packages page on real data: list, check without the passphrase, delete; raised Q-034 | Completed | merge of feat/local-package-library
2026-12-23 | Conflict detection for environment variables in the restore engine; its place in the flow waits for Q-026 | Completed | merge of feat/variable-conflict
2026-12-23 | Export a stored package to a folder the user picks; the system dialog is compiled, not yet tried by a person | Completed | merge of feat/export-package
2026-12-23 | Import a package folder the user picks into the store | Completed | merge of feat/import-package
2026-12-23 | Storage transfer copies encrypted files; an export into the store is listed; blocked rows marked. Loop stops (section 5) | Completed | merge of fix/transfer-encrypted-parts
