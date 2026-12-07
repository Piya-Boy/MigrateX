# MigrateX — Claude Code Instructions

MigrateX is a cross-platform application and computing-environment migration platform. It inspects, packages, transfers, and migrates applications, configurations, dependencies, and related data between computers.

- **Language:** Rust · **UI:** egui · **Architecture:** modular, layered, platform-aware
- **Strategy:** offline-first, cloud optional
- **Initial platform:** Windows · **Future:** Linux, macOS

## Project Status

- Implementation phase. SPEC, PRD, ARCHITECTURE approved. Cargo project and layer skeleton exist; `tests/architecture.rs` enforces layer boundaries.
- Git repository initialized. Work lands on `main` through merged branches.
- Current progress and next tasks: `ROADMAP.md`.

## Documentation Map

Read only the documents relevant to the current task. Search for the section before reading a large file.

| Document | Use for |
|---|---|
| `SPEC.md` | Functional/technical spec. Completion states §18, out-of-scope §20 |
| `PRD.md` | Product scope, user journey, release scope §12 |
| `ARCHITECTURE.md` | Layers, adapters, engine, source layout §16, constraints §20, build order §21 |
| `DESIGN.md` | Slate Gray design system, tokens, pages, egui guidance §10, UI checklist §11 |
| `design/mockups/` | Approved screen mockups. Read `design/mockups/README.md` first |
| `design/UI_PORT_PROMPT.md` | How to port mockups to egui with exact fidelity |
| `UI_UX_GUIDELINES.md` | General UI rules and required interaction states |
| `SECURITY.md` | Security spec: threat model, crypto §6, packages §8, plugins §9, logging §15, dev review §20, release checklist §21 |
| `ROADMAP.md` | Progress tracking. Rules: `ROADMAP_GUIDELINES.md` |
| `WORKFLOW.md` | Execution cycle, scope control, definition of done |
| `CODING_STANDARDS.md` | Code, error-handling, security, verification rules |
| `GIT_WORKFLOW.md` | Branch prefixes, commit rules, git safety |
| `COMMUNICATION.md` | When to ask, completion report format |
| `TOKEN_EFFICIENCY.md` | Context and tool-use efficiency |
| `AUTONOMOUS_MODE.md` | Autonomous loop mode: iteration steps, pre-approved decisions, escalation triggers |
| `QUESTIONS.md` | Open questions raised by the autonomous loop |
| `prompt.md` | Entry prompt for the autonomous loop |
| `DOCUMENTATION_GUIDELINES.md` | When and how to write or update docs |
| `RESEARCH.md` | Research and version-verification policy, research report format §10 |

If documents conflict, follow the latest explicitly approved decision. If approval is unclear, report the conflict and ask. Record significant decisions as ADRs (`ARCHITECTURE.md` §22).

## Research Policy

`RESEARCH.md` defines the mandatory research and verification process.

- Read `RESEARCH.md` before performing research-dependent tasks.
- Research current information before selecting technologies, libraries, dependencies, APIs, or external tools.
- Never rely exclusively on internal AI knowledge for current versions or technical capabilities.
- Verify information using official and authoritative sources.
- Check compatibility with the existing project before implementation.
- Use the tools listed in `RESEARCH.md` §4 (Research Tools). State which tools were used.
- Record important findings and source URLs.
- Never invent versions, APIs, or compatibility claims.

Research must be completed before making major technical decisions or implementing research-dependent features.

## Commands

Run all five before reporting a task as done:

```sh
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo deny check
```

`cargo deny` needs `cargo install --locked cargo-deny@0.22.3`.

The pre-commit hook (`.githooks/`) runs all five on every commit and merge commit, and refuses a commit while the working tree has unstaged or untracked changes. Enable it once per clone with `git config core.hooksPath .githooks`. Never bypass it with `--no-verify`.

## Dependency Rules

- Only crates in `dependency-allowlist.txt`, pinned exactly (`"=1.2.3"`), from crates.io. `tests/dependencies.rs` and `deny.toml` enforce this.
- Before adding a crate: confirm it exists and is the real one with `python scripts/vet_crate.py <crate> <version> <expected-repository>`. Never add a crate from memory alone.
- Adding a crate to the allowlist needs owner approval unless `AUTONOMOUS_MODE.md` §2 pre-approves it.

## Source Layout

Follow the proposed layout in `ARCHITECTURE.md` §16: a single crate with `src/ui`, `src/application`, `src/domain`, `src/infrastructure`, `src/platform/{abstraction,windows}`, `src/migration`, `src/jobs`, `src/recovery`, `src/notifications`, `src/reporting`, `src/plugins`.

## Architecture Rules

- UI contains no migration business logic.
- Domain logic does not depend on egui.
- Core migration logic does not depend on one OS. OS-specific code goes only in `src/platform/<os>/` behind the abstraction.
- Long-running tasks never block rendering.
- No new language, UI framework, plugin runtime/protocol, or major dependency without approval. Pre-approved crates: `AUTONOMOUS_MODE.md` §2.
- Do not redesign the architecture to implement a small feature.

## Migration Safety Rules

- Never modify the source device. Diagnostics and scanning are read-only.
- Never select migration methods silently. The user reviews and selects them.
- Validate compatibility before restore. Restore requires explicit user approval.
- Detect and report unsupported items. Never silently discard user data.
- Preserve checkpoints and recovery information for important job transitions.
- Report results with the six completion states in `SPEC.md` §18. Never report partial success as full success.
- Tests must never run destructive operations against real user data. Use fixtures.

## Security Rules

Follow `SECURITY.md`. Key rules:

- Crypto: AES-256-GCM and Argon2id via established libraries only. No custom primitives. Never reuse an AES-GCM nonce with the same key.
- Never log or silently export passwords, keys, tokens, credentials, or sensitive payloads.
- Treat plugin input and output as untrusted. Enforce plugin permissions, isolated storage, and version pinning.
- Run the `SECURITY.md` §20 review questions on every feature. If a security requirement cannot be met, stop the affected operation and report it.

## UI Rules

- Follow `DESIGN.md`. Do not redesign approved screens without authorization.
- Use the centralized design tokens. No ad-hoc colors or spacing.
- Support Light, Dark, and System themes.
- Every visible control must work, or be clearly marked as a placeholder.
- Use confirmation dialogs for destructive actions.

## Task Completion

A task is done only when:

1. The scope is implemented and the commands above pass. Report honestly anything not run.
   The `reality-check` skill passes: no simpler way, every part necessary, every claim verified.
2. Affected documentation is updated.
3. `ROADMAP.md` is updated per `ROADMAP_GUIDELINES.md`.
4. A report is given in the `COMMUNICATION.md` format.

Do not commit unless the user asks, except in autonomous loop mode (`AUTONOMOUS_MODE.md` §2). Follow `GIT_WORKFLOW.md`.

## Autonomous Loop Mode

Start with `/loop /autopilot`. Claude works through `ROADMAP.md` without waiting for replies. It asks only about the escalation triggers in `AUTONOMOUS_MODE.md` §4, by writing to `QUESTIONS.md`, and continues with other work meanwhile.
