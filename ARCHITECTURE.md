# MigrateX — System Architecture

**Status:** Approved  
**Primary Language:** Rust  
**Desktop UI Framework:** egui  
**Architecture Style:** Modular, layered, platform-aware  
**Initial Target:** Windows  
**Long-term Direction:** Cross-platform

## 1. Overview

MigrateX uses a modular architecture separating presentation, application workflows, domain rules, infrastructure, platform-specific functionality, and plugin execution.

The initial desktop application targets Windows, but core migration logic must not depend on a single operating system.

Architecture principles:
- Separation of concerns.
- Platform abstraction.
- Dependency inversion.
- Explicit state transitions.
- Secure boundaries.
- Testability.
- Recoverability.
- Plugin extensibility.
- Offline-first operation.

## 2. High-Level Architecture

```mermaid
flowchart TB
    UI["Presentation Layer<br/>Rust + egui"]
    APP["Application Layer<br/>Use Cases and Workflows"]
    DOMAIN["Domain Layer<br/>Migration Rules and Models"]
    INFRA["Infrastructure Layer"]
    PLATFORM["Platform Adapter Layer"]
    PLUGINS["Plugin Runtime"]
    STORAGE["Storage and Persistence"]
    TRANSFER["Transfer Providers"]
    SECURITY["Security Services"]

    UI --> APP
    APP --> DOMAIN
    APP --> INFRA
    APP --> PLATFORM
    APP --> PLUGINS
    APP --> STORAGE
    APP --> TRANSFER
    APP --> SECURITY
```

## 3. Architectural Layers

### 3.1 Presentation
Responsible for application shell, navigation, dashboard, migration screens, device/package/job screens, notifications, reports, plugins, settings, and visual states.

Technology: Rust, egui, and eframe where appropriate.

The UI must not directly execute migration operations or access platform internals.

### 3.2 Application
Coordinates use cases:
- Device discovery.
- Diagnostics and scanning.
- Migration planning.
- Package creation and validation.
- Transfer.
- Conflict resolution.
- Restore.
- Verification.
- Job and recovery management.
- Notifications and reporting.

Use cases must remain independent of the UI framework.

### 3.3 Domain
Contains core business rules and models:
- Device and DeviceCapability.
- MigrationJob and MigrationPlan.
- MigrationItem and MigrationMethod.
- ApplicationInfo and EnvironmentComponent.
- Dependency.
- Package and PackageManifest.
- Backup.
- TransferSession.
- Conflict.
- ValidationResult and VerificationResult.
- MigrationReport.
- Plugin and PluginPermission.

The domain layer must not depend on egui, OS APIs, network implementations, or plugin runtime implementations.

### 3.4 Infrastructure
Provides concrete implementations for file operations, persistence, networking, transfer protocols, logging, configuration, cryptography, background execution, and event delivery.

## 4. Platform Adapter Architecture

OS-specific functionality must be isolated behind stable interfaces.

Illustrative interface:

```rust
pub trait PlatformAdapter: Send + Sync {
    fn platform_info(&self) -> PlatformInfo;
    fn capabilities(&self) -> PlatformCapabilities;

    fn discover_applications(
        &self,
    ) -> Result<Vec<ApplicationInfo>, PlatformError>;

    fn inspect_environment(
        &self,
    ) -> Result<EnvironmentSnapshot, PlatformError>;

    fn collect_system_diagnostics(
        &self,
    ) -> Result<SystemDiagnostics, PlatformError>;
}
```

This interface is illustrative. Refine signatures based on domain models, async requirements, and actual platform capabilities.

Implemented refinement (`src/platform/abstraction/mod.rs`): each operation returns its findings plus the entries it could not read, and `area_fingerprint` reads an area's state without scanning it, so a rescan can skip an unchanged area (`SPEC.md` §6). A fingerprint must change whenever the area's findings could change; an adapter that cannot guarantee that returns none, and the area is always rescanned.

Restore writes do not go through `PlatformAdapter`, which only reads. Each kind of destination data has its own write trait, used only on the destination; the first is `VariableStore` for user environment variables (ADR 0005, `docs/adr/0005-restore-write-path.md`).

Proposed layout:

```text
platform/
├── abstraction/
├── windows/
├── linux/
└── macos/
```

Only the initial target needs a production adapter. Unsupported capabilities must be explicit.

## 5. Migration Engine

The Migration Engine coordinates:
1. Migration-plan validation.
2. Item and method validation.
3. Dependency checks.
4. Package preparation.
5. Transfer.
6. Transfer integrity verification.
7. Restore preparation.
8. Restoration.
9. Destination verification.
10. Result reporting.

Do not assume every item is file-copyable.

Illustrative strategy contract:

```rust
pub trait MigrationStrategy: Send + Sync {
    fn can_handle(
        &self,
        item: &MigrationItem,
        context: &MigrationContext,
    ) -> CompatibilityResult;

    fn inspect(
        &self,
        item: &MigrationItem,
    ) -> Result<MigrationInspection, MigrationError>;

    fn prepare(
        &self,
        item: &MigrationItem,
    ) -> Result<PreparedMigration, MigrationError>;
}
```

Define execution and restoration contracts when implementing the engine.

## 6. Migration Strategy Registry

Potential strategies:
- File-based.
- Configuration-based.
- Application-specific.
- Package-based.
- Reinstallation-based.
- Dependency reconstruction.
- Plugin-provided.

The registry exposes strategy capabilities and compatibility information. The user remains responsible for selecting the migration method.

## 7. Dependency Management

The Dependency Manager handles discovery, metadata, relationships, version constraints, compatibility, installation planning, and execution results.

Use a dependency graph where appropriate. Restoration must respect dependency order. Dependency operations require the appropriate user review and approval.

## 8. Package Architecture

Proposed logical package layout:

```text
migration-package/
├── manifest.json
├── metadata/
│   ├── source.json
│   ├── destination-requirements.json
│   └── compatibility.json
├── applications/
├── configurations/
├── environments/
├── dependencies/
├── data/
├── security/
└── checksums/
```

This is a logical structure, not a finalized binary format.

Requirements:
- Versioned manifest.
- Item and migration-method metadata.
- Dependency metadata.
- Integrity information.
- Compatibility requirements.
- Encrypted sensitive payloads.
- Validation before restore.

Never place plaintext secrets in metadata or logs.

## 9. Security Architecture

Security architecture and requirements are defined in `SECURITY.md` (cryptography §6, device authentication §5, package security §8, plugin security §9). This document does not duplicate them.

## 10. Transfer Architecture

Transfer providers abstract storage and network transfer methods.

Illustrative interface:

```rust
pub trait TransferProvider: Send + Sync {
    fn capabilities(&self) -> TransferCapabilities;

    fn initialize(
        &self,
        request: TransferRequest,
    ) -> Result<TransferSession, TransferError>;

    fn verify(
        &self,
        session: &TransferSession,
    ) -> Result<TransferVerification, TransferError>;
}
```

Potential providers:
- Removable storage.
- LAN.
- Wi-Fi.
- Direct PC-to-PC.
- Network Drive.
- NAS.
- Optional Cloud.

Providers should support appropriate integrity checks, progress, and recovery. Capabilities may vary by provider.

## 11. Job and Recovery Architecture

The Job Manager handles creation, queueing, state transitions, pause/resume, safe cancellation, checkpoint persistence, retry, and recovery validation.

Suggested states:

```text
Pending -> Preparing -> Running <-> Paused
Running -> Completed
Running -> CompletedWithWarnings
Running -> Failed
Running -> Cancelled
```

Validate checkpoints before resuming. A checkpoint's existence does not prove its validity.

A retry on a new destination creates a separate job and performs a new scan and compatibility check.

## 12. Background Execution

Long-running work must not block the egui UI thread.

Suggested responsibilities:
- UI thread: rendering and interaction.
- Application workers: migration workflows.
- Transfer workers: data transfer.
- Scanner workers: diagnostics and scanning.
- Job manager: state coordination.
- Event dispatcher: UI updates and notifications.

Use bounded channels where appropriate. Define cancellation and shutdown behavior explicitly.

## 13. Plugin Architecture

### Runtime types
- Native Rust.
- WebAssembly.
- External processes.

### Protocols
- Native Rust interface.
- WASM host interface.
- JSON-RPC over stdio for external processes.

### Lifecycle
Discovery -> Validation -> Dependency Resolution -> Permission Review -> Installation -> Activation -> Execution -> Monitoring -> Disable/Rollback/Removal.

### Resource management
Support configured CPU, RAM, disk, and network limits. Enforcement depends on runtime and host OS; do not claim identical enforcement across platforms.

## 14. Persistence Architecture

Persist:
- Application settings.
- Device and trusted-device metadata.
- Jobs and checkpoints.
- Package metadata.
- Notifications.
- Plugin metadata.
- Dashboard configuration.
- Migration history.

Keep operational metadata separate from migration payload storage.

Select the database technology after reviewing the data model, transaction needs, and deployment requirements.

## 15. Event Architecture

Use typed application events for module communication.

Examples:
- DeviceDiscovered.
- DeviceConnected.
- ScanStarted.
- ScanCompleted.
- MigrationCreated.
- MigrationStarted.
- MigrationPaused.
- TransferProgressUpdated.
- PackageValidated.
- ConflictDetected.
- RestoreCompleted.
- VerificationCompleted.
- JobFailed.
- RecoveryStarted.

Events must not carry unnecessary sensitive data.

## 16. Proposed Source Layout

```text
src/
├── main.rs
├── app.rs
├── ui/
│   ├── app_shell.rs
│   ├── navigation/
│   ├── components/
│   ├── layouts/
│   ├── pages/
│   ├── dialogs/
│   └── theme/
├── application/
│   ├── use_cases/
│   ├── services/
│   ├── commands/
│   └── events/
├── domain/
│   ├── models/
│   ├── entities/
│   ├── value_objects/
│   └── errors/
├── infrastructure/
│   ├── persistence/
│   ├── networking/
│   ├── transfer/
│   ├── security/
│   └── logging/
├── platform/
│   ├── abstraction/
│   └── windows/
├── migration/
│   ├── engine/
│   ├── strategies/
│   ├── dependencies/
│   ├── packages/
│   └── verification/
├── jobs/
├── recovery/
├── notifications/
├── reporting/
└── plugins/
```

This is a proposed logical structure. Adjust it as implementation evolves without violating architectural boundaries.

## 17. Error Handling

Use typed errors and explicit propagation.

Distinguish:
- User input errors.
- Validation errors.
- Compatibility errors.
- Platform errors.
- Storage errors.
- Transfer errors.
- Security errors.
- Plugin errors.
- Recovery errors.

Errors must be actionable and must not be hidden behind generic success states.

## 18. Testing Architecture

- **Unit tests:** Domain rules, migration strategies, validation, state transitions.
- **Integration tests:** Persistence, transfer providers, packages, workflows.
- **Platform tests:** OS-specific adapters on supported environments.
- **Security tests:** Authentication, encryption usage, package validation, plugin boundaries.
- **UI tests:** Navigation, interactions, state changes, error presentation.
- **Recovery tests:** Interruption, checkpoint validation, retry, resume.

Use realistic fixtures. Avoid destructive tests against user data.

## 19. Observability

Provide structured logs, job event history, transfer metrics, error context, diagnostic reports, and plugin resource monitoring.

Never log credentials, private keys, or sensitive payload contents.

## 20. Architectural Constraints

- UI contains no migration business logic.
- Domain logic does not depend on egui.
- Core migration logic does not depend on one OS.
- Platform-specific behavior uses adapters.
- Plugins operate within explicit security boundaries.
- Long-running tasks do not block rendering.
- Source data remains unchanged.
- Restore requires explicit approval.
- Important job transitions are recoverable.

## 21. Implementation Strategy

1. UI shell with fixture data: app frame, design tokens, themes, navigation, Dashboard, and clearly labeled placeholder pages (ADR 0001).
2. Project foundation and domain models.
3. Platform abstraction and initial adapter.
4. Device management.
5. Diagnostics and scanning.
6. Migration planning.
7. Migration strategy registry.
8. Dependency management.
9. Package management.
10. Security services.
11. Transfer providers.
12. Job management.
13. Restore engine.
14. Verification and reporting.
15. Plugin infrastructure.
16. UI integration with real data and refinement.

Maintain implementation status in `ROADMAP.md`.

## 22. Architecture Decision Records

Record significant decisions separately when useful. Each record should include context, decision, alternatives, consequences, and status.

Do not silently change confirmed architectural decisions.

## 23. Definition of Architectural Completion

Architecture is sufficiently implemented when module boundaries are respected, platform code is isolated, domain logic is testable, long-running tasks do not block UI, job transitions are explicit, recovery is validated, security boundaries are enforced, critical workflows are tested, and documentation matches implementation.
