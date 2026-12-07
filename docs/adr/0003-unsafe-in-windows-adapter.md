# ADR 0003: Unsafe Code in the Windows Adapter

- Status: Accepted (autonomous loop, `AUTONOMOUS_MODE.md` §3)
- Date: 2026-12-08

## Context

The Windows adapter (roadmap item 3) reads installed applications from the registry. `std` has no registry API. `AUTONOMOUS_MODE.md` §2 pre-approves Microsoft's `windows` or `windows-sys` crate for `src/platform/windows/` only. `windows-sys` exposes raw Win32 bindings, so every call is `unsafe`. `Cargo.toml` denies `unsafe_code` crate-wide. `SECURITY.md` §17 says: avoid unsafe Rust where possible, and document and review necessary unsafe blocks.

## Decision

- Use `windows-sys` 0.61.2, the version `eframe` already pulls in, with only the `Win32_Foundation` and `Win32_System_Registry` features. It is vetted with `scripts/vet_crate.py` against `https://github.com/microsoft/windows-rs`.
- All `unsafe` code lives in one file, `src/platform/windows/registry.rs`. That file opts out with `#![expect(unsafe_code, reason = ...)]`. The crate-wide `deny` stays. `expect` fails the build if the file ever stops needing the exception.
- The clippy lint `undocumented_unsafe_blocks` is `deny`. Every `unsafe` block carries a `// SAFETY:` comment.
- `tests/architecture.rs` fails if `unsafe` or an `unsafe_code` override appears outside `src/platform/windows/`.
- The registry module stays thin and read-only:
  - It opens keys with `KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS` only.
  - It closes keys through a `Drop` guard. `Key` is neither `Clone` nor `Send`.
  - It caps name and value sizes.
  - It does not trust reported byte counts or string termination.
  - It checks a value's type before reading it.
- Mapping registry values to domain types is safe code with unit tests.

## Alternatives

- `windows-registry`, a safe wrapper from the same project. Not on `dependency-allowlist.txt`, so adding it needs owner approval (`AUTONOMOUS_MODE.md` §4.1).
- `windows`, which has safer signatures. It is a larger crate and still needs `unsafe` for these calls.
- Running `reg query` and parsing its output. This replaces a crate decision with process execution and fragile text parsing (`SECURITY.md` §17: avoid command injection).

## Consequences

- The FFI layer has no default test because tests never read the host registry. An `#[ignore]` test reads it on demand: `cargo test host_registry -- --ignored --nocapture`.
- Each new Win32 call goes into the same file and must meet the same rules. Moving unsafe code elsewhere needs a new ADR.
