# TOKEN_EFFICIENCY.md
# Token & Tool Efficiency

## Goals
Reduce token and tool-call usage without sacrificing quality, accuracy, or safety.

## Rules
- Read only files relevant to the task.
- Use search to locate positions before reading large files.
- Avoid reading or summarizing the same information repeatedly.
- Use tool outputs purposefully; do not dump excessive output.
- Limit logs to errors and necessary context only.
- Do not explain internal steps that do not help the user make decisions.
- Use available skills when they reduce repetitive work or improve accuracy.
- Combine related verification commands when safe to do so.
- Do not invoke tools repeatedly without reason.
- Do not skip necessary tests to save tokens.

## Context Management
- Read `AGENTS.md`, `CLAUDE.md`, or relevant tool instruction files before starting work.
- Follow the project's primary documentation; do not create multiple redundant sets of instructions.
- Store persistent details in documentation rather than relying solely on chat history.
- When context grows large, summarize only Decisions, Current State, Blockers, and Next Actions.

## Output
- Report only what the user needs to know.
- Do not display entire files if edits were made directly in the workspace.
- Show only diffs or snippets when needed for review.
