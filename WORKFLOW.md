# WORKFLOW.md
# Development Workflow & Working Guidelines

## 1. Working Philosophy
- Focus on working, practical results rather than merely making things look finished.
- Prioritize quality, correctness, simplicity, and long-term maintainability.
- Avoid unnecessary complexity or over-engineered features.
- Avoid AI slop: content, code, UI, and documentation must have clear intent and be verified.
- Follow requirements and decisions already confirmed by the user.

## 2. AI Working Rules
- Inspect the project structure and documentation before making edits.
- Understand the existing system and potential impact before making changes.
- Plan only for tasks that have meaningful complexity.
- Make reasonable choices independently on routine technical details.
- Ask the user only when missing information affects the product, security, data, or major decisions.
- Do not ask unnecessary minor questions, and do not re-ask about things the user has already decided.
- Do not invent extra CEO, PM, or agent roles unnecessarily.
- Never claim work is done, tested, or successful unless it was actually carried out.

## 3. Execution Cycle
1. Understand — Read requirements and inspect relevant code.
2. Plan — Define scope and approach only as needed.
3. Implement — Make changes within the defined scope.
4. Verify — Build, test, lint, or verify relevant behavior.
5. Document — Update affected documentation.
6. Roadmap — Update `ROADMAP.md` when progress is made or work is completed.
7. Report — Summarize results accurately based on facts.

## 4. Scope Control
- Edit only parts relevant to the task.
- Do not refactor unrelated areas arbitrarily.
- Do not change architecture or add dependencies without justification.
- If out-of-scope issues are discovered, report them and separate them into follow-up work unless they pose a security issue or block the current task.

## 5. Definition of Done
Work is complete only when:
- All requirements within the defined scope are implemented.
- Relevant checks and tests have passed.
- Critical errors are handled or limitations are clearly stated.
- Related documentation is updated.
- `ROADMAP.md` is updated.
- Results are reported accurately based on what was actually done.
