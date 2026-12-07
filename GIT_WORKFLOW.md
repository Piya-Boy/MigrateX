# GIT_WORKFLOW.md
# Git Workflow

## Branch Naming
Use prefixes according to the type of work:
- `feature/` — New features.
- `bugfix/` — Bug fixes.
- `refactor/` — Structural improvements without changing intended behavior.
- `experiment/` — Experimental approaches.
- `docs/` — Documentation.
- `chore/` — Project maintenance tasks.

## Commit Rules
- One commit per feature or logical change.
- Use meaningful commit messages.
- Review the diff and changed files before committing.
- Do not bundle unrelated changes into a single commit.
- Do not commit secrets, credentials, build artifacts, or temporary files that do not belong in the repository.

## Safety
- Never force push or rewrite history without justification and approval.
- Never discard or overwrite the user's changes.
- Check the working tree status before starting work and before committing.
- Push only when authorized by the user or as part of an established workflow. Autonomous loop mode is such a workflow (`AUTONOMOUS_MODE.md` §1).

## Completion
After committing, report:
- Commit hash.
- Commit message.
- Summary of changes.
- Relevant verification results.
