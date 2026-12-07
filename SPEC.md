# MigrateX — System Specification

**Status:** Approved  
**Product:** Cross-platform Application and Environment Migration Platform  
**Initial Desktop Stack:** Rust + egui  
**Initial Target:** Windows  
**Long-term Direction:** Cross-platform

## 1. Overview

MigrateX helps users inspect, package, transfer, restore, and verify applications, configurations, dependencies, user environments, and related data between computers.

MigrateX is initially delivered as a Windows desktop application. Its core architecture must remain platform-independent so that Linux, macOS, and other supported environments can be added later.

The product is offline-first. Cloud services are optional and must never be required for core migration workflows.

MigrateX must not assume that every application can be migrated by copying files. Each migration item must be inspected, classified, and handled using an appropriate migration method.

## 2. Product Principles

- **User control:** Users select migration items, methods, conflict resolutions, and final approval.
- **Read-only source inspection:** Scanning and diagnostics must not modify source data.
- **Safety:** The source device remains unchanged by migration operations.
- **Transparency:** Unsupported items, warnings, skipped items, and failures must be clearly reported.
- **Compatibility awareness:** Validate source and destination capabilities instead of assuming compatibility.
- **Recoverability:** Long-running operations use checkpoints and validated recovery.
- **Offline-first:** Core functionality works without cloud services.
- **Extensibility:** New platforms, migration strategies, transfer providers, and plugins can be added.

## 3. Platform Strategy

### Initial target
- Windows desktop application.

### Future targets
- Linux desktop.
- macOS.
- Additional operating systems and environments where technically feasible.

### Requirements
- Keep OS-specific functionality behind platform adapters.
- Keep core domain logic independent of operating-system APIs.
- Represent platform capabilities explicitly.
- Support platform-specific migration strategies.
- Validate source/destination compatibility.
- Report unsupported capabilities instead of silently simulating them.
- Do not make universal application-compatibility claims.

## 4. Core Modules

1. Device Management
2. Device Discovery and Pairing
3. Diagnostics and Scanning
4. Application and Environment Inventory
5. Migration Planning
6. Migration Engine
7. Migration Strategy Registry
8. Dependency Management
9. Package Management
10. Backup Management
11. Transfer Engine
12. Validation Engine
13. Conflict Resolution
14. Restore Engine
15. Verification Engine
16. Job Management
17. Recovery Management
18. Notification Management
19. Reporting
20. Plugin Management
21. Settings
22. Security Services
23. Platform Adapters

## 5. Device Management

The system must support:
- Source and destination device registration.
- Automatic discovery and manual connection.
- Secure device pairing.
- QR-based pairing where supported.
- Certificate-based authentication.
- Trusted device management.
- Device capability detection.
- Connection status monitoring.

Trusted devices remain registered until manually removed. Offline devices must not be treated as available destinations.

A destination agent must only be installed or started with user approval. Prefer on-demand operation where feasible.

## 6. Diagnostics and Scanning

Scanning is read-only.

Inspect relevant information such as:
- Installed applications and versions.
- Application locations and metadata.
- User configurations.
- Environment variables.
- Relevant dependencies and runtimes.
- Supported user data.
- System capabilities.
- Available storage.
- Compatibility information.

### Scan snapshots
- Maintain scan snapshots.
- Detect device changes.
- Validate snapshot freshness.
- Rescan changed components.
- Preserve prior results after partial scan failures.
- Mark stale or unverified information clearly.
- Require user approval before using unverified information.

## 7. Migration Methods

Each item must have an appropriate migration method. Possible methods include:
- File-based migration.
- Configuration export/import.
- Application-specific migration.
- Package-based migration.
- Reinstallation with configuration restoration.
- Dependency reconstruction.
- Plugin-provided migration.
- Manual migration.

The user chooses the method for each item. The UI must explain:
- What will be transferred.
- What will be reconstructed.
- What cannot be migrated.
- Required dependencies.
- Compatibility limitations.
- Potential risks.

Never imply that simple copying is sufficient for every application.

## 8. Dependency Management

Requirements:
- Detect dependencies and relationships.
- Identify missing or incompatible dependencies.
- Display versions and constraints where known.
- Allow user review and approval.
- Build dependency-aware restore plans.
- Record installation outcomes.

Do not silently install dependencies where user approval is required.

## 9. Packages and Backups

Packages support:
- Configurable package structure.
- Multiple item types.
- Versioned manifests and metadata.
- Compatibility information.
- Dependency metadata.
- Integrity verification.
- Encrypted sensitive payloads.
- Backup references.
- Package validation.
- Reuse only after compatibility revalidation.

Backup functionality includes manual backup/restore, validation, retention configuration, metadata, and recovery support.

The source device must remain unchanged.

## 10. Transfer Methods

Supported methods:
- External SSD.
- USB storage.
- LAN.
- Wi-Fi.
- Direct PC-to-PC.
- Network Drive.
- NAS.
- Optional Cloud.

Requirements:
- Progress monitoring.
- Integrity verification.
- Pause/resume where supported.
- Checkpoint support.
- Interrupted-transfer recovery.
- Destination storage validation.
- Secure transfer where supported.

Cloud is optional.

## 11. Migration Workflow

1. Select source device.
2. Select destination device.
3. Run read-only diagnostics.
4. Scan applications and environment.
5. Review scan results.
6. Select migration items.
7. Select a migration method for each item.
8. Review dependencies.
9. Configure package.
10. Configure backup.
11. Select transfer method.
12. Validate package.
13. Preview migration.
14. Resolve conflicts.
15. Review final confirmation.
16. Execute migration.
17. Monitor progress.
18. Pause or resume when appropriate.
19. Verify destination.
20. Generate migration report.

The user explicitly approves the final migration operation.

## 12. Conflict Resolution

Detect and present conflicts before restoration, including:
- Existing files.
- Existing configurations.
- Version conflicts.
- Application compatibility conflicts.
- Dependency conflicts.
- Insufficient storage.

Users choose how each conflict should be handled. Do not overwrite data silently.

## 13. Jobs and Recovery

Support:
- Real-time job status.
- Multiple jobs.
- User-controlled parallel execution.
- Manual queue ordering.
- Persistent queue state.
- Pause/resume.
- Graceful shutdown.
- Checkpoint persistence.
- Crash recovery with checkpoint validation.
- Retry operations.
- Separate retry jobs.
- Per-destination migration plans.

A retry on a new destination creates a separate job and performs a new scan and compatibility validation.

## 14. Notifications

Channels:
- In-App.
- Windows Notifications.
- Notification Center.

Defaults and behavior:
- All supported channels enabled by default.
- No notification sound.
- Bottom-right toast placement.
- Priority-based duration and stacking.
- Maximum five visible toasts.
- Critical notifications automatically pinned.
- Retain notifications until manually deleted.
- Opening marks as read; users can manually mark unread.
- Search and advanced filtering.
- Smart deduplication with update behavior.
- Do Not Disturb with configurable Critical-only exceptions.

Platform-specific notification channels must be capability-aware.

## 15. Reports

Reports include:
- Migration summary.
- Source and destination details.
- Selected items and methods.
- Dependency outcomes.
- Transfer and validation results.
- Restore and verification results.
- Warnings and errors.
- Skipped and unsupported items.
- Relevant timestamps.

## 16. Plugin System

### Runtime types
- Native Rust.
- WebAssembly.
- External process languages.

### Protocols
- Native Rust interface.
- WASM host interface.
- JSON-RPC over stdio for external processes.

### Sources
- Official Marketplace.
- Community Marketplace.
- Local files.
- GitHub or Git repositories.
- Custom URLs.
- Custom channels.

### Management capabilities
- Isolated plugin storage.
- Full dependency management.
- Manual backup and restore.
- Version pinning.
- Full rollback.
- Stable, Beta, Nightly, and Custom channels.
- CPU, RAM, disk, and network resource limits.
- Real-time resource monitoring.

Permissions and capabilities must be explicit. Enforcement may differ by operating system and runtime; document limitations accurately.

## 17. Security Requirements

Security requirements are defined in `SECURITY.md`, which is the single source of truth for cryptography, device authentication, package integrity, plugin security, logging, and data protection.

## 18. Completion States

Distinguish:
- Completed.
- Completed with Warnings.
- Failed.
- Skipped.
- Unsupported.
- Cancelled.

Partial success must never be reported as full success.

## 19. Non-Functional Requirements

Reliability, security, maintainability, extensibility, performance, recoverability, accessibility, observability, cross-platform readiness, and offline-first operation.

## 20. Out of Scope Unless Approved

- Silent migration without user approval.
- Destructive source cleanup.
- Guaranteed migration of every application.
- Automatic export of all credentials or private keys.
- Mandatory cloud infrastructure.
- Unsupported compatibility claims.

## 21. Acceptance Criteria

The system must:
- Keep source inspection read-only.
- Allow per-item method selection.
- Require review of dependency operations.
- Validate packages before restoration.
- Present conflicts for user resolution.
- Recover interrupted jobs safely.
- Report outcomes accurately.
- Keep source data unchanged.
- Enforce plugin security boundaries.
- Isolate platform-specific logic from core domain logic.
