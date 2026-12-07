---
name: reality-check
description: Use when about to commit, merge, finish a roadmap item, or report work as done or working, and when a change adds new files, types, traits, dependencies, abstractions, or configuration. Also use when a test passes on the first run or a claim rests on "it builds".
---

# Reality Check

Three questions before any work is called done. Each answer needs evidence from this session, not belief.

## When

- Before every commit, merge, roadmap status change, and completion report.
- Autonomous loop: step 7 (Review) of `AUTONOMOUS_MODE.md` §1.

## 1. Is There a Simpler Way?

List the moving parts the change adds: files, types, traits, generics, dependencies, config options, layers, wrappers.

For each part, ask what replaces it with less:

| Sign | Simpler option |
|---|---|
| Trait or generic with one implementation | Concrete type. Add the trait when a second implementation exists. |
| New crate for a small task | `std` or code already in the repo. |
| Wrapper that only forwards calls | Call the target directly. |
| Config option nobody sets | A constant. |
| New module for one function | Put it beside its only caller. |
| Hand-written logic an existing API covers | The existing API (check docs for the exact version). |

If a simpler option meets the requirement, switch to it now. Keep the complex version only with a stated reason, such as an architecture rule that requires the boundary.

## 2. Is It Necessary?

Trace every part of the diff to one source:

- the roadmap item being worked
- a `SPEC.md`, `PRD.md`, `ARCHITECTURE.md`, `DESIGN.md`, or `SECURITY.md` section
- an explicit user request
- a failing test or a reproduced bug

A part with no source is scope creep. Typical cases: "future-proofing", speculative options, unrelated refactors, extra error variants never produced, and helpers with no caller. Remove it, or record it as a follow-up in `ROADMAP.md`.

## 3. Does It Work as Claimed?

Write down every claim you are about to make: in the commit message, `ROADMAP.md`, the iteration log, or the report. Pair each claim with evidence produced in this session:

| Claim | Acceptable evidence |
|---|---|
| "Feature works" | A test that exercises it, or a run of the app that shows it. Name the command and the observed result. |
| "Test covers X" | Break X on purpose, watch the test fail, restore X, and watch it pass. A test that passes both ways proves nothing. |
| "Bug fixed" | The reproduction failed before the fix and passes after. |
| "UI matches mockup" | The app ran, the screen was compared region by region, and differences are listed in `design/fidelity/`. |
| "No regressions" | All five checks in `CLAUDE.md` ran after the last edit. |

"It compiles" proves only that it compiles. A claim without evidence: get the evidence now, or drop the claim.

## Output

Put this block in the completion report and the commit message body:

```
Reality check:
1. Simpler: <what was simplified | why the current form is the simplest that meets the requirement>
2. Necessary: <each part -> source | removed: ...>
3. Verified: <each claim -> command or action and observed result>
Verdict: PASS | FIXED (<what changed>) | BLOCKED (<why>)
```

`BLOCKED` means a claim cannot be verified or a part cannot be justified. Do not commit it as done. In the autonomous loop, treat it as an escalation (`AUTONOMOUS_MODE.md` §4).

## Common Mistakes

- Answering "no simpler way" without listing the parts. List them first.
- Citing "good practice" as the source for a part. Name a document section, a request, or a test.
- Reporting a test result from before the last edit. Rerun it.
- Treating a mutation check as optional for a new test. It is the only proof the test can fail.
