# ADR 0005: Restore Write Path

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3). The owner may overturn it.
- Date: 2026-12-08

## Context

The restore engine (roadmap item 13) is the first code that changes a device. `ARCHITECTURE.md` §5 leaves the execution and restoration contracts to be defined with the engine. Existing rules constrain them:

- `PlatformAdapter` only reads: scanning and diagnostics never modify the source device (`SPEC.md` §6, `CLAUDE.md`).
- OS-specific code stays in `src/platform/<os>/` behind the abstraction (`ARCHITECTURE.md` §4).
- Compatibility is validated before restore, and restore requires explicit user approval (`CLAUDE.md`).
- Data is never overwritten silently (`SPEC.md` §12). Rollback is supported, and recovery and rollback events are recorded (`SPEC.md` §11, `SECURITY.md` §14).

## Decision

1. Writes go through traits separate from `PlatformAdapter`, one per kind of destination data, used only on the destination. The first is `VariableStore` (`src/platform/abstraction`): read a user environment variable, write one. `PlatformAdapter` keeps no method that changes the system.
2. `migration::engine::restore::restore` writes nothing unless all hold:
   - the job is running;
   - the package's last validation passed for the job's destination (`Package::restore_blocker`);
   - a `RestoreApproval` names this package and this destination. The UI creates it only from the user's Restore action.
3. Before each write the engine reads the destination's value.
   - A different value is replaced only when the user resolved that item's conflict with Overwrite.
   - KeepDestination leaves the value unchanged.
   - Anything else fails the item without writing.
   - PATH is merged, never replaced: missing entries are appended and existing entries keep their order.
4. Every write reports the value it replaced, or that there was none, so rollback and checkpoints can use it.
5. The engine receives decoded, typed payloads. Decoding and verifying package contents belongs to the package reader (item 9).
6. Rollback (`roll_back`) undoes the reported writes, newest first, through the same store: the previous value is written back, or a variable that did not exist is removed (`VariableStore::remove_variable`). Each value is read first and put back only while it still holds what the restore wrote; a value changed after the restore is left as it is and reported (`SPEC.md` §12).
7. After a restore or rollback that changed at least one variable, running programs are told once (`VariableStore::announce_changes`; on Windows the `WM_SETTINGCHANGE` broadcast, ADR 0003). Nothing changed, nothing is announced. A failed announcement is reported and changes no item's outcome.

## Alternatives

- **Write methods on `PlatformAdapter`.** Rejected: scanning code could then change the system, which breaks the read-only promise.
- **One general destination-writer trait for every kind of data.** Rejected for now: only variables have an executor. Each new kind of data gets its own trait with its executor.
- **A boolean approval flag.** Rejected: it could not show which package and destination the user approved.

## Consequences

- The Windows `VariableStore` (registry writes, `unsafe`) is its own slice and needs the `SECURITY.md` §17 review.
- Items whose method has no executor yet get no outcome, so a job holding them cannot finish.
- Destination conflict detection waits for pairing (Q-003). Until then, the read-before-write check is the only guard against overwriting.
