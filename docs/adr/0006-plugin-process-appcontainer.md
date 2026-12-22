# ADR 0006: Run Plugin Processes in an AppContainer

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3). Implemented 2026-12-22 in `src/platform/windows/sandbox.rs`.
- Date: 2026-12-22

## Context

`SECURITY.md` §9.3 requires external-process plugins to have restricted process permissions, and §9.1 requires avoiding unrestricted filesystem access and access to other plugins. The host already bounds messages and applies job-object limits (ADR 0003), but a plugin runs with all of the user's rights.

## Decision

Start each plugin process as an AppContainer with no capabilities, through `CreateProcessW` in `src/platform/windows/`.

- **Identity.** One container per plugin: `MigrateX.Plugin.` followed by 48 hexadecimal characters of the SHA-256 of the plugin id (64 characters, the documented maximum). The id itself may not fit the allowed characters or length.
- **Profile.** `CreateAppContainerProfile` before the launch (an existing one is reused), `DeleteAppContainerProfile` after the process tree has ended and when the plugin is uninstalled. The profile is required, and it gives the plugin a second writable folder under `%LOCALAPPDATA%\Packages`; deleting it keeps plugin data in isolated storage.
- **Storage links.** A plugin can write its storage folder, so it could turn it into a junction and have the next start grant rights at the target. The host refuses a storage folder that is a link. A junction inside the storage folder is not followed by the grant (tested).
- **Files.** The container's SID gets modify rights on the plugin's storage folder and read and execute rights on its program folder, which is a different folder. MigrateX changes access rights only on folders it owns, never on user files.
- **Launch.** Attribute list with the security capabilities, the job (`PROC_THREAD_ATTRIBUTE_JOB_LIST`), and a handle list holding only the three standard handles (stderr to `NUL`). The job list puts the process in the job at creation, so the suspended start and the thread snapshot of ADR 0003 go away.
- **Environment.** `SystemRoot` and `LOCALAPPDATA` only. Windows redirects `LOCALAPPDATA`, `TEMP` and `TMP` into the profile.
- **Child processes.** Without a granted `ProcessExecution` permission: the child process restriction, with `DETACHED_PROCESS`. With it: no restriction, with `CREATE_NO_WINDOW`, so that console programs it starts get no visible window. Children stay in the container and the job. The permission's scope text ("Start pg_dump.exe") is not enforced program by program.
- **Other permissions.** A plugin that declares `FilesystemAccess`, `NetworkAccess` or `DeviceAccess` is refused with a clear error until the host can provide them. Files and devices would be provided by host methods that do the work after checking the permission, never by widening the container; network access by adding capabilities. `ResourceUsage` needs nothing: the limits always apply.

## Evidence

Microsoft Learn: [AppContainer isolation](https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation), [Launch an AppContainer](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer), [CreateAppContainerProfile](https://learn.microsoft.com/en-us/windows/win32/api/userenv/nf-userenv-createappcontainerprofile). These pages do not cover loopback, child processes, job objects or pipes, so those were measured with a throwaway program on 2026-12-22 (Windows 11 Home, build 26300, fixture files in a temporary folder). A control run without the container was allowed everything below.

| Attempt from inside the container | Result |
|---|---|
| Read, list or write a folder it was not granted | Access denied |
| List the user's profile folder | Access denied |
| Read another container's folder | Access denied |
| Write its granted folder | Allowed |
| Connect to a loopback listener | Failed (timed out) |
| Bind a loopback port | Allowed; whether anything can reach it was not measured |
| Read `C:\Windows\win.ini` | Allowed |
| Standard input and output pipes, job assignment | Work |
| A process it starts | Same restrictions |

Also measured:

- Without a profile, `CreateProcessW` failed with error 2.
- With only `SystemRoot` in the environment it failed with error 203; adding `LOCALAPPDATA` fixed it.
- With the child process restriction and `CREATE_NO_WINDOW` the process died at start (`0xC0000142`); with `DETACHED_PROCESS` it ran and starting a child failed with error 367.

## Alternatives

- **Low integrity level** on the suspended process. It mainly stops writes; the plugin could still read the user's files, which does not meet §9.1.
- **Restricted token** (`CreateRestrictedToken`). Needs `CreateProcessAsUserW` and a set of restricting identities to design and keep correct. The AppContainer already denies by default.
- **Less privileged AppContainer (LPAC).** Also denies what Windows opens to all application packages. It may stop ordinary programs from loading; not tried. Revisit if the remaining reads matter.
- **Rust native or WebAssembly plugins.** Excluded for Phase 1 (Q-004).

## Consequences

- `ProcessContainer` can no longer take a `std::process::Command`: it takes a launch description and returns the pipes and a handle that can kill and wait.
- A plugin program must be self-contained or keep what it loads in its program folder or in places open to application packages. An interpreter installed in the user's profile will not start.
- A regular AppContainer still reads what Windows opens to all application packages, such as system files. Registry access and other drives were not measured.
- One running process per plugin, since the profile is shared by its name. This is enforced within one MigrateX process, not across two.
- A crash leaves the profile behind; the next start reuses it. Removing it on uninstall is for the uninstall step, which does not exist yet.
- No new crate. `windows-sys` gains the features these calls need; `Win32_System_Diagnostics_ToolHelp` is removed.
- Tests create real profiles in the user's account, with unique names, and delete them.
