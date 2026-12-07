# MigrateX

Cross-platform application and computing-environment migration platform. MigrateX inspects, packages, transfers, and migrates applications, configurations, dependencies, and related data between computers.

- **Language:** Rust
- **UI:** egui
- **Initial platform:** Windows (Linux and macOS planned)
- **Strategy:** offline-first, cloud optional

## Status

Early implementation. Project skeleton only. See `ROADMAP.md` for progress.

## Getting Started

Requires Rust 1.95 or newer (MSVC toolchain on Windows).

```sh
git config core.hooksPath .githooks          # enable the pre-commit checks (once per clone)
cargo install --locked cargo-deny@0.22.3     # needed by the pre-commit checks
cargo run                                    # start the app
cargo test                                   # run tests
```

## Documentation

| Document | Contents |
|---|---|
| `PRD.md` | Product requirements and scope |
| `SPEC.md` | Functional and technical specification |
| `ARCHITECTURE.md` | System architecture |
| `SECURITY.md` | Security specification |
| `DESIGN.md` | UI/UX design system |
| `ROADMAP.md` | Plan and progress |
| `RESEARCH.md` | Research and verification policy |
| `WORKFLOW.md`, `CODING_STANDARDS.md`, `GIT_WORKFLOW.md` | Development guidelines |
