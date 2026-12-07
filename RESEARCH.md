# RESEARCH.md

# Current Research & Verification Policy

## 1. Purpose

This document defines how AI must research, verify, and use up-to-date technical information when working on MigrateX.

AI models may have outdated knowledge due to training data limitations.

Therefore, internal model knowledge must never be treated as the definitive source of current technical information.

Before making technical decisions, selecting dependencies, implementing integrations, or recommending tools, AI must perform current research using reliable external sources.

**The objective is to make decisions based on verified current information, not outdated model knowledge.**

## 2. Core Principles

- Research before implementation.
- Verify before recommending.
- Prefer current information over remembered information.
- Prefer official sources over secondary sources.
- Check actual compatibility, not just version numbers.
- Never invent versions, features, APIs, or capabilities.
- Identify outdated documentation and deprecated features.
- Record research sources.
- Distinguish verified facts from assumptions.
- Recheck information when it may have changed.

## 3. Mandatory Research Triggers

AI must perform research before proceeding when a task involves:

### 3.1 Technologies and Frameworks

- Programming languages
- Frameworks
- Libraries
- SDKs
- APIs
- Development tools
- Build systems
- Package managers
- Runtime environments

### 3.2 Versions and Compatibility

- Latest stable versions
- Minimum supported versions
- Breaking changes
- Deprecated APIs
- Version compatibility
- Dependency conflicts
- Platform support
- Runtime requirements

### 3.3 Security

- Security vulnerabilities
- Security advisories
- Cryptographic recommendations
- Authentication standards
- Authorization mechanisms
- Package integrity
- Security patches

### 3.4 External Integrations

- Third-party services
- External APIs
- Plugin systems
- Network protocols
- Cloud services
- Operating system integrations

### 3.5 New or Unfamiliar Approaches

- New technologies
- Emerging standards
- Recently released tools
- Alternative architectures
- New development practices
- Performance optimization techniques

### 3.6 Existing Project Dependencies

Before updating, replacing, or extending an existing dependency, research its current status and compatibility with the project.

## 4. Research Source Priority

Use sources in the following priority order.

### Tier 1: Official Sources

Highest priority.

Examples:

- Official documentation
- Official project websites
- Official GitHub repositories
- Official release notes
- Official changelogs
- Official API references
- Official security advisories

### Tier 2: Maintainer Sources

- Maintainer announcements
- Official issue trackers
- Maintainer discussions
- Official roadmap
- Project RFCs
- Release discussions

### Tier 3: Trusted Technical Sources

- Well-maintained technical publications
- Reputable engineering blogs
- Technical conference presentations
- Established developer communities

### Tier 4: Community Sources

Use as supplementary evidence only.

- Reddit
- Stack Overflow
- GitHub community discussions
- Developer forums
- Community tutorials

Do not use community discussions as the sole source for critical technical decisions.

### Research Tools

Use the following tools for research in Claude Code:

| Task | Tool |
|---|---|
| Library, crate, or framework documentation (version-specific) | Context7 (`resolve-library-id`, then `query-docs`) |
| Current releases, advisories, announcements | `WebSearch` (`standard` first; `extended` for thin, outdated, or niche results) |
| Reading official pages (crates.io, docs.rs, blog.rust-lang.org, RustSec, GitHub releases) | `web-fetch` agent |
| Multi-option comparisons or larger research tasks | `researcher` agent |
| Local toolchain and crate metadata | `rustc --version`, `cargo --version`, `cargo search <crate>`, `cargo info <crate>` |
| Dependency vulnerability scan | `cargo audit` (not installed as of 2026-12-07; install with `cargo install cargo-audit` when dependencies exist) |

Local toolchain as of 2026-12-07: `rustc 1.96.0`, `cargo 1.96.0`.

Always state which tools were used and which sources they returned. If a tool is unavailable or fails, say so and mark the affected information as Unverified.

## 5. Current Version Verification

Version verification is mandatory when recommending or using a dependency, framework, SDK, or tool.

Before selecting a version:

1. Identify the exact package or technology.
2. Identify its official distribution source.
3. Check the latest stable release.
4. Check the release publication date.
5. Check whether the release is deprecated, withdrawn, or affected by known issues.
6. Check compatibility with the project's current toolchain.
7. Review breaking changes and migration notes.
8. Verify that the required APIs actually exist in that version.
9. Record the verified version and source.

### 5.1 Version Accuracy

Never assume that a version remembered by the AI is current.

For example:

- AI remembers a dependency version as `2.0.9`.
- The official package registry currently identifies `1.2.3` as the latest stable release.

AI must verify the actual package and release history before recommending either version.

Do not assume a higher version number is newer across different packages or technologies.

### 5.2 Distinguish Version Types

Always distinguish between:

- Programming language version
- Compiler version
- Toolchain version
- Framework version
- Library version
- Package version
- Runtime version
- API version

For Rust projects, for example:

- Rust compiler version (`rustc`)
- Cargo version
- Rust edition
- Crate version
- Minimum Supported Rust Version (MSRV)

These are different version systems and must not be confused.

### 5.3 Stable, Beta, and Nightly

Clearly identify release channels:

- Stable
- Beta
- Nightly
- Release Candidate
- Development Build

Use stable releases by default unless the project explicitly requires another channel.

Do not recommend prerelease versions as stable releases.

## 6. Rust Ecosystem Research

Because MigrateX is built with Rust, Rust ecosystem research must follow these rules.

### 6.1 Rust Toolchain

Verify:

- Current stable Rust version
- Rust edition support
- Cargo compatibility
- Target platform support
- Minimum Supported Rust Version
- Relevant compiler changes

Preferred sources:

- https://www.rust-lang.org/
- https://doc.rust-lang.org/
- https://blog.rust-lang.org/

### 6.2 Crate Research

Before introducing a new crate, verify:

- Official crate name
- Latest stable version
- Repository and maintainer
- Documentation availability
- Release history
- Maintenance activity
- Known security advisories
- Dependency tree
- MSRV
- Supported operating systems
- License
- Compatibility with existing project dependencies

Preferred sources:

- https://crates.io/
- https://docs.rs/
- Official GitHub repository
- RustSec Advisory Database

### 6.3 Cargo Dependency Management

Before changing dependencies:

- Inspect `Cargo.toml`.
- Inspect `Cargo.lock`.
- Check existing dependency versions.
- Check transitive dependencies.
- Verify feature flags.
- Avoid unnecessary dependency upgrades.
- Avoid introducing duplicate crates for the same functionality.
- Preserve reproducible builds.

Do not update every dependency just because newer versions are available.

## 7. Project-Specific Research

Research must consider the actual MigrateX project environment.

Before recommending a solution, inspect:

- Current project architecture
- Existing dependencies
- Existing implementation
- Supported platforms
- Target operating systems
- Rust toolchain configuration
- Existing UI framework
- Current security requirements
- Approved product specifications

A technology may be modern but still unsuitable for MigrateX.

Do not recommend a technology based only on popularity or release date.

## 8. Compatibility Verification

A newer version is not automatically a better choice.

Verify compatibility with:

- Existing dependencies
- Rust toolchain
- Operating systems
- Target architectures
- Build configuration
- Runtime environment
- Existing APIs
- Application architecture

Classify compatibility as:

- Compatible
- Compatible with Changes
- Partially Compatible
- Incompatible
- Not Verified

Never describe an unverified combination as compatible.

## 9. Research Workflow

Follow this workflow before making technical decisions.

### Step 1: Define the Research Question

Identify exactly what needs to be verified.

Examples:

- What is the latest stable version?
- Is this crate still maintained?
- Does this API still exist?
- Does the framework support Windows and Linux?
- Is this feature deprecated?
- Is there a more suitable alternative?

### Step 2: Inspect the Project

Inspect relevant project files and current implementations.

Avoid recommending solutions that duplicate existing functionality.

### Step 3: Find Current Sources

Search official documentation, repositories, registries, changelogs, and release information.

### Step 4: Verify Information

Cross-check important claims against authoritative sources.

Do not rely on search result summaries alone when the underlying documentation is available.

### Step 5: Evaluate Alternatives

Compare relevant alternatives using:

- Maintenance status
- Compatibility
- Security
- Performance
- Platform support
- Development complexity
- Dependency footprint
- Long-term sustainability

### Step 6: Make a Recommendation

Recommend a solution based on verified evidence and actual project requirements.

### Step 7: Record Findings

Document important findings, source URLs, verified versions, and research dates.

### Step 8: Implement

Only proceed after the necessary technical facts and compatibility have been verified.

## 10. Research Report Format

For research that affects architecture, dependencies, security, or major technical decisions, use this format.

### Research Summary

Briefly describe the research objective and findings.

### Current Information

| Item | Verified Information |
|---|---|
| Technology | Name |
| Latest Stable Version | Verified version |
| Release Date | Date |
| Research Date | Date |
| Official Source | URL |
| Maintenance Status | Active / Limited / Archived / Unknown |

### Technical Findings

Describe verified features, limitations, and relevant technical details.

### Compatibility

Describe compatibility with:

- MigrateX architecture
- Rust toolchain
- egui
- Windows
- Linux
- macOS
- Existing dependencies

Use Not Verified when evidence is insufficient.

### Alternatives

Compare relevant alternatives when necessary.

### Recommendation

State the recommended solution and explain why.

### Risks and Limitations

Identify known issues, migration risks, security concerns, and unresolved questions.

### Sources

List the sources used, prioritizing official documentation, and the tools used to retrieve them.

## 11. Research Freshness

Different information requires different verification frequencies.

| Information | Verification Requirement |
|---|---|
| Latest package versions | At the time of selection |
| Security vulnerabilities | Before security-sensitive decisions |
| API documentation | Before implementation |
| Framework compatibility | Before adopting or upgrading |
| Release status | Before recommending |
| Architecture concepts | When needed |
| Stable programming concepts | When needed |

Research must be repeated when:

- A dependency is upgraded.
- An API changes.
- A previous source becomes outdated.
- A security advisory is published.
- A supported platform changes.
- Implementation reveals a compatibility issue.

Do not reuse old research as proof of current status.

## 12. Handling Uncertainty

If current information cannot be verified:

- State that verification is unavailable.
- Identify which information remains uncertain.
- Do not invent a latest version.
- Do not assume an API exists.
- Do not claim compatibility without evidence.
- Avoid making irreversible technical decisions based on assumptions.

Use these labels:

- Verified — Confirmed by reliable current sources.
- Partially Verified — Some details are confirmed.
- Unverified — Insufficient evidence.
- Outdated — Information is no longer current.
- Conflicting — Reliable sources disagree.

## 13. Research and Documentation

When research affects the project:

- Update relevant technical documentation.
- Record important architectural decisions.
- Update dependency specifications where applicable.
- Document important risks.
- Update `ROADMAP.md` when research creates or completes project tasks.

For major decisions, create or update an Architecture Decision Record (ADR) when the project uses ADRs.

Do not create unnecessary research documents for trivial changes.

## 14. Prohibited Practices

AI must never:

- Rely exclusively on internal training knowledge for current technical information.
- Invent package versions.
- Invent APIs or configuration options.
- Present outdated tutorials as current documentation.
- Assume GitHub repositories are actively maintained.
- Assume the latest version is compatible.
- Ignore deprecation notices.
- Ignore known security vulnerabilities.
- Treat AI-generated answers as authoritative evidence.
- Recommend a dependency without checking whether it actually exists.
- Claim research was performed when no sources were checked.

## 15. Definition of Done

Research is complete when:

- [ ] The research question is clearly defined.
- [ ] Relevant project context has been inspected.
- [ ] Current authoritative sources have been checked.
- [ ] Version information has been verified when applicable.
- [ ] Compatibility has been evaluated.
- [ ] Important risks and limitations are identified.
- [ ] Recommendations are supported by evidence.
- [ ] Sources and research dates are recorded.
- [ ] Relevant project documentation is updated.

## 16. Final Rule

**Never trust outdated knowledge when current information can be verified.**

Research first. Verify the facts. Evaluate compatibility. Then make technical decisions.

The quality of implementation depends on the accuracy of the information used to build it.
