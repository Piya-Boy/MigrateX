---
name: autopilot
description: Run one iteration of MigrateX autonomous loop mode - pick the next ROADMAP item, implement, verify, commit, and schedule the next iteration. Use with `/loop /autopilot`.
---

# Autopilot iteration

Follow `AUTONOMOUS_MODE.md` exactly. Read it at the start of every iteration; it is the source of truth.

1. Check the working tree with `git status`. If it holds changes you did not make and cannot explain, stop the loop (§5).
2. Run one iteration (§1): sync `QUESTIONS.md`, pick an item, branch, research, implement, verify, review (including the `reality-check` skill), document, commit, merge, push, log.
3. On an escalation trigger (§4), write the question to `QUESTIONS.md`, mark the item `Blocked`, send a PushNotification, and move to the next independent item. Do not call AskUserQuestion; the user may be away.
4. Keep chat output to one status line per phase and a short result at the end.
5. PushNotification and ScheduleWakeup may be deferred tools. Load them first with ToolSearch `select:PushNotification,ScheduleWakeup`.
6. If a stop condition (§5) holds, send a PushNotification summary and end the loop with ScheduleWakeup `stop: true`.
7. Otherwise schedule the next iteration with ScheduleWakeup: `delaySeconds: 60`, `prompt: "/autopilot"`, `noop: false`.
