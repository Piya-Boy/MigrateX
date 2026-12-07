# ADR 0002: Job State Transitions

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3)
- Date: 2026-12-08

## Context

`ARCHITECTURE.md` §11 suggests these job states and transitions:

```text
Pending -> Preparing -> Running <-> Paused
Running -> Completed
Running -> CompletedWithWarnings
Running -> Failed
Running -> Cancelled
```

The diagram leaves out cases the rest of the documents need:

- A job can fail before it runs. Preparation includes validation and dependency checks (`ARCHITECTURE.md` §5).
- The Job Center supports cancel "according to job state" (`DESIGN.md` §7.5). A user should be able to cancel a queued or paused job, not only a running one.

## Decision

`JobState` (`src/domain/value_objects/job_state.rs`) allows exactly these transitions:

| From | To |
|---|---|
| Pending | Preparing, Cancelled |
| Preparing | Running, Failed, Cancelled |
| Running | Paused, Completed, CompletedWithWarnings, Failed, Cancelled |
| Paused | Running, Cancelled |

Completed, CompletedWithWarnings, Failed, and Cancelled are terminal. A retry creates a separate job (`SPEC.md` §13), so no terminal state leads back to Pending.

Every other transition returns `JobTransitionError`.

## Alternatives

- Only the diagram's transitions. Then a failed preparation or a cancelled queued job has no valid state.
- Paused -> Failed, for a checkpoint that fails validation on resume. Left out: resuming moves the job to Running first, and Running can fail. Revisit with the recovery work (roadmap item 12).

## Consequences

- The allowed set is in one `const fn`, and a test checks it pair by pair.
- Job management (roadmap item 12) must go through `JobState::transition`.
