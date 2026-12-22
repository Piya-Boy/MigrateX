# ADR 0003: Unsafe Code in the Windows Adapter

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3)
- Date: 2026-12-08

## Context

The Windows adapter (roadmap item 3) reads installed applications from the registry. `std` has no registry API. `AUTONOMOUS_MODE.md` §2 pre-approves Microsoft's `windows` or `windows-sys` crate for `src/platform/windows/` only. `windows-sys` exposes raw Win32 bindings, so every call is `unsafe`. `Cargo.toml` denies `unsafe_code` crate-wide. `SECURITY.md` §17 says: avoid unsafe Rust where possible, and document and review necessary unsafe blocks.

## Decision

- Use `windows-sys` 0.61.2, the version `eframe` already pulls in, with only the `Win32_Foundation` and `Win32_System_Registry` features. It is vetted with `scripts/vet_crate.py` against `https://github.com/microsoft/windows-rs`.
- All `unsafe` code lives in one file, `src/platform/windows/registry.rs`. That file opts out with `#![expect(unsafe_code, reason = ...)]`. The crate-wide `deny` stays. `expect` fails the build if the file ever stops needing the exception.
- The clippy lint `undocumented_unsafe_blocks` is `deny`. Every `unsafe` block carries a `// SAFETY:` comment.
- `tests/architecture.rs` fails if `unsafe` or an `unsafe_code` override appears outside `src/platform/windows/`.
- The registry module stays thin and read-only:
  - It opens keys with `KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS` only.
  - It closes keys through a `Drop` guard. `Key` is neither `Clone` nor `Send`.
  - It caps name and value sizes.
  - It does not trust reported byte counts or string termination.
  - It checks a value's type before reading it.
- Mapping registry values to domain types is safe code with unit tests.

## Alternatives

- `windows-registry`, a safe wrapper from the same project. Not on `dependency-allowlist.txt`, so adding it needs owner approval (`AUTONOMOUS_MODE.md` §4.1).
- `windows`, which has safer signatures. It is a larger crate and still needs `unsafe` for these calls.
- Running `reg query` and parsing its output. This replaces a crate decision with process execution and fragile text parsing (`SECURITY.md` §17: avoid command injection).

## Consequences

- The FFI layer has no default test because tests never read the host registry. An `#[ignore]` test reads it on demand: `cargo test host_registry -- --ignored --nocapture`.
- Each new Win32 call goes into the same file and must meet the same rules. Moving unsafe code elsewhere needs a new ADR.

## Amendment (2026-12-08): system information file

- `unsafe` code may also live in `src/platform/windows/system.rs`: physical memory (`GlobalMemoryStatusEx`) and fixed-drive space (`GetLogicalDrives`, `GetDriveTypeW`, `GetDiskFreeSpaceExW`). The calls are unrelated to the registry, so they get their own file.
- The same rules apply to it: a file-level `#![expect(unsafe_code)]`, a `// SAFETY:` comment on every block, query-only calls, and review before merge. `tests/architecture.rs` already confines `unsafe` to `src/platform/windows/`.
- Added `windows-sys` features: `Win32_Storage_FileSystem`, `Win32_System_SystemInformation`, `Win32_System_WindowsProgramming` (for `DRIVE_FIXED`).
- Any further FFI file under `src/platform/windows/` follows these rules and is listed here.

## Amendment (2026-12-08): display adapters

- `src/platform/windows/system.rs` also calls `EnumDisplayDevicesW` to list display adapter names for diagnostics. It is query-only and follows the same rules: `cb` set to the structure size, a capped index loop, and `DeviceString` read up to the first NUL or the end of the array, since its termination is not documented.
- Added `windows-sys` feature: `Win32_Graphics_Gdi`.

## Amendment (2026-12-08): registry writes for restore

- `registry.rs` may now set registry values, for the restore engine only (ADR 0005). `WriteKey` opens an existing key with `KEY_QUERY_VALUE | KEY_SET_VALUE` and calls `RegSetValueExW`. It cannot create or delete keys or delete values. The read-only `Key` is unchanged, and scanning never gets a `WriteKey`.
- Tests load a private hive file from a temporary folder with `RegLoadAppKeyW`. That code is compiled only for tests and never touches the user's registry.
- The other rules still apply: a `// SAFETY:` comment on every block, untrusted-data limits (writes are capped at 64 KiB, like reads), and a `SECURITY.md` §17 review before merge.

## Amendment (2026-12-08): value deletes for rollback

- `WriteKey::delete` calls `RegDeleteValueW` so a restore can be rolled back: a variable that did not exist before the restore is removed again (ADR 0005). It uses the same `KEY_SET_VALUE` right, so the key's rights do not change. It still cannot create or delete keys.
- An empty name is refused before the call: Windows would delete the key's default value. A value that does not exist is not an error (`ERROR_FILE_NOT_FOUND`, observed on a private hive; the API page does not document it).
- Tests also load a private hive without `KEY_SET_VALUE`, to check that Windows errors are reported (`ERROR_ACCESS_DENIED`). That code is compiled only for tests.

## Amendment (2026-12-08): environment change broadcast

- `system.rs` is no longer query-only. It also sends one broadcast after a restore or rollback changed variables: `SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, "Environment", SMTO_ABORTIFHUNG, 5000 ms)`, as Microsoft documents for environment changes. It changes no value; it tells running programs, such as Explorer, to read the environment again.
- lParam is NUL-terminated UTF-16 that outlives the call; the result pointer is a live local. A return of 0 is reported as one fixed failure message (`GetLastError` can be `ERROR_SUCCESS` on failure, per the API page). Windows gives no result per window.
- The call waits for each top-level window in turn, up to the timeout, so the worst case is 5 s times the number of top-level windows. It runs on the restore thread, never the UI thread, and cannot be cancelled once started.
- Unit tests never broadcast: the test store uses a stand-in. An ignored host test sends the real broadcast and is run by hand.
- Added `windows-sys` feature: `Win32_UI_WindowsAndMessaging`.

## Amendment (2026-12-22): job objects for plugin processes

- `unsafe` code may also live in `src/platform/windows/job.rs`, which holds a plugin process and what it starts to CPU and memory limits (`SECURITY.md` §9.3): `CreateJobObjectW`, `SetInformationJobObject`, `AssignProcessToJobObject`, and, to resume the process after it joined the job, `CreateToolhelp32Snapshot`, `Thread32First`, `Thread32Next`, `OpenThread`, `ResumeThread`. Tests also call `QueryInformationJobObject`.
- Handles are owned by `std`'s `OwnedHandle`, which closes them.
- The thread snapshot lists the threads of every process; only those owned by the new process are opened, with `THREAD_SUSPEND_RESUME` alone. It exists because `std` does not return the main thread's handle, and its attribute-list API, which could name the job at creation, is unstable.
- A job limits resources. It does not restrict what the process may access.
- Added `windows-sys` features: `Win32_Security` (required by `CreateJobObjectW`), `Win32_System_Diagnostics_ToolHelp`, `Win32_System_JobObjects`, `Win32_System_Threading`.

## Amendment (2026-12-22): AppContainer launch for plugin processes (ADR 0006)

- `unsafe` code may also live in `src/platform/windows/sandbox.rs`: the container profile (`CreateAppContainerProfile`, `DeriveAppContainerSidFromAppContainerName`, `DeleteAppContainerProfile`, `FreeSid`), access rights on the plugin's folders (`GetNamedSecurityInfoW`, `SetEntriesInAclW`, `SetNamedSecurityInfoW`, `LocalFree`), and the process (`SetHandleInformation`, the attribute list calls, `CreateProcessW`, `WaitForSingleObject`).
- The process now joins its job at creation, so `job.rs` no longer assigns, snapshots or resumes threads; `Win32_System_Diagnostics_ToolHelp` is removed.
- A test in `sandbox.rs` compiles a small probe that declares `RegOpenKeyExW` itself, to check that a plugin cannot read the registry.
- One `unsafe impl Send`: the container owns the memory its SID pointer refers to.
- Added `windows-sys` features: `Win32_Security_Authorization`, `Win32_Security_Isolation`.

## Amendment (2026-12-22): documents folder

- `system.rs` also calls `SHGetKnownFolderPath` for the documents folder and frees the result with `CoTaskMemFree`. It is query-only.
- Added `windows-sys` features: `Win32_UI_Shell`, `Win32_System_Com`.

## Amendment (2026-12-22): local time

- `system.rs` also calls `FileTimeToSystemTime` and `SystemTimeToTzSpecificLocalTime` to show a stored time on the user's clock. Query-only.
- Added `windows-sys` feature: `Win32_System_Time`.
