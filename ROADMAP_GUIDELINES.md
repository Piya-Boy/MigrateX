# ROADMAP_GUIDELINES.md
# Roadmap Management Rules

## Purpose
Use `ROADMAP.md` as the primary source of truth for tracking the project's plan and progress.

## Status
Use statuses consistently:
- `Pending` — Not started yet.
- `In Progress` — Currently underway.
- `Completed` — Finished and verified.
- `Blocked` — Stopped by a constraint that prevents further progress.
- `Deferred` — Postponed with justification.

## Rules
- When starting an item listed in the roadmap, update its status to `In Progress` as appropriate.
- When an item is finished and verified, update its status to `Completed`.
- If new work is approved or required for the scope, add it under the appropriate section.
- If the plan changes, update the roadmap to reflect the actual state.
- Do not mark an item as `Completed` merely because code was written without verification.
- Do not remove important items or decision history without a valid reason.
- Document blockers and dependencies that affect the schedule.
- Avoid overly granular subtask details that make the roadmap hard to read.

## Completion Checklist
- [ ] Implementation finished.
- [ ] Verified and tested appropriately.
- [ ] Related documentation updated.
- [ ] No undocumented blockers remain.
- [ ] Status updated to `Completed`.
