# ADR 0004: Fallback for Unrecognized Applications

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3). The owner may overturn it.
- Date: 2026-12-08

## Context

The migration strategy registry (`ARCHITECTURE.md` §6) must offer an item for every scan finding. Most installed applications have no application-specific strategy yet, and researching one needs official sources per application (`RESEARCH.md`).

The documents constrain what to offer but do not name a fallback:

- `SPEC.md` §7 and `DESIGN.md` §7.2: never imply that copying files is enough for every application.
- `CLAUDE.md`: never select a method silently; report unsupported items.
- The approved Items mockup (`design/mockups/Items.dc.html`) shows applications MigrateX cannot copy, such as Adobe Photoshop and Microsoft 365, as `partial` with the methods "Guided manual install" and "Skip", and a note saying why.

## Decision

An application no strategy recognizes is offered as:

- Support level `Partial`.
- Methods: `Manual` only (the mockup's "Guided manual install"). Skip is always available as a choice.
- No recommended method.
- Note: "MigrateX has no strategy for this application. Reinstall it on the destination yourself; its files and settings are not migrated, and what it needs to run is not detected."

Runtimes and package managers without a strategy get the same treatment with their own note. Environment variables are `Full`, offered `ConfigurationExportImport`.

`SupportLevel::Partial` is documented to cover "only guides a manual step", matching the mockup.

## Alternatives

- `Unsupported`: the item could not be selected or skipped, only reported. The user would lose the checklist entry for reinstalling it, and the mockup does not use it for this case.
- `FileBased` as a default: rejected by `SPEC.md` §7.
- `Manual` as the recommended method: it is the only method, so recommending it adds nothing, and leaving it unset keeps the choice explicitly the user's.

## Consequences

- Every scanned application can be planned, but MigrateX migrates none of an unrecognized application's files or settings.
- How a completed `Manual` item is reported is open: MigrateX cannot verify a manual install, so it must not report it as Completed (`SPEC.md` §18). Items 13 and 14 decide.
- Dependencies of these items are not detected, which differs from having none: the Dependencies step must not show "No dependencies" for them (item 16).
- Application-specific strategies replace this fallback one application at a time, each from researched configuration locations.
