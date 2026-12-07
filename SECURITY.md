# SECURITY.md

# MigrateX Security Specification

## 1. Purpose

This document defines the security requirements, policies, and implementation guidelines for MigrateX.

MigrateX handles applications, configurations, dependencies, user data, migration packages, and device-to-device transfers. Security and data integrity must be considered throughout the entire migration lifecycle.

All components must follow the principles defined in this document.

## 2. Security Principles

MigrateX must follow these principles:

- Security by Design
- Privacy by Default
- Least Privilege
- Zero Trust Between Devices
- Defense in Depth
- Data Integrity
- Secure Defaults
- Explicit User Authorization
- Offline-first Security
- Fail Securely

Security mechanisms must not silently weaken protection to make an operation succeed.

## 3. Threat Model

MigrateX must consider the following threats:

| Threat | Description |
|---|---|
| Unauthorized Access | Unauthorized users accessing migration data or devices |
| Malicious Packages | Packages containing malicious or manipulated content |
| Data Tampering | Unauthorized modification of migration packages |
| Data Leakage | Exposure of personal data, credentials, or sensitive files |
| Compromised Plugins | Plugins attempting unauthorized operations |
| Network Attacks | Interception, spoofing, or manipulation of transfers |
| Privilege Abuse | Unnecessary or unauthorized administrative access |
| Dependency Attacks | Compromised or malicious dependencies |
| Recovery Abuse | Manipulation of checkpoints or recovery data |
| Local Attacks | Unauthorized access to local storage and application data |

## 4. Security Architecture

Security controls must be integrated into the following components:

- Device Authentication
- Device Authorization
- Migration Engine
- Package Manager
- Backup Manager
- Transfer Manager
- Encryption Service
- Integrity Verification
- Dependency Manager
- Plugin Runtime
- Job and Recovery Manager
- Logging and Audit System
- Platform Security Adapter

Security-sensitive operations must be isolated behind clearly defined interfaces.

Platform-specific security functionality must be implemented through platform adapters.

## 5. Authentication and Authorization

### 5.1 Device Authentication

All device-to-device migration sessions must require authentication.

Supported authentication mechanisms:

- Secure Device Pairing
- QR Code Pairing
- Certificate-Based Authentication
- Trusted Device Authentication
- Manual Device Verification

### 5.2 Device Authorization

Authentication does not automatically grant permission to perform every operation.

Each device must have explicitly defined permissions.

Requirements:

- Verify device identity before establishing a session.
- Validate authorization before sensitive operations.
- Reject unauthorized requests.
- Do not trust devices solely because they were previously discovered.
- Revalidate sessions when device identity or connection state changes.
- Allow users to remove trusted devices manually.

### 5.3 Session Security

- Use secure session establishment.
- Prevent session reuse outside its authorized context.
- Expire invalid or abandoned sessions.
- Protect authentication tokens.
- Never store credentials in plaintext.
- Revalidate authorization after reconnection when necessary.

## 6. Encryption

### 6.1 Data at Rest

Sensitive migration data must be encrypted before being stored in migration packages or backups.

Approved cryptographic configuration:

- Encryption Algorithm: AES-256-GCM
- Key Derivation: Argon2id
- Authentication: Authenticated Encryption with Associated Data (AEAD)

Requirements:

- Use established, well-reviewed cryptographic libraries. Never implement custom cryptographic primitives.
- Generate cryptographically secure random values.
- Never reuse AES-GCM nonces with the same key.
- Store encryption metadata required for decryption.
- Protect encryption keys from unauthorized access.
- Never hardcode encryption keys or passwords.
- Never store passwords directly in configuration files.
- Separate encryption keys from encrypted data where practical.

### 6.2 Data in Transit

All network transfers must use authenticated and encrypted communication channels.

Requirements:

- Use modern TLS configurations for network communication.
- Validate certificates and device identities.
- Reject invalid or untrusted certificates.
- Protect against man-in-the-middle attacks.
- Never transmit sensitive data through unencrypted channels.
- Avoid transmitting secrets through URLs or diagnostic logs.

### 6.3 Encryption Key Management

- Use secure random key generation.
- Derive keys using Argon2id when password-based encryption is required.
- Keep keys in memory only when needed.
- Minimize key lifetime.
- Clear sensitive buffers where practical.
- Never include encryption keys in migration reports.
- Never export private keys without explicit user authorization.

## 7. Data Protection

### 7.1 Source Device Protection

The source device must remain unchanged during migration.

- Diagnostics must operate in read-only mode.
- Scanning must not modify source files.
- Migration preparation must not silently alter source configurations.
- Source cleanup must never happen automatically.
- All source-side operations must be clearly identified.

### 7.2 Sensitive Data

Sensitive information includes:

- Passwords
- Authentication Tokens
- API Keys
- Private Keys
- Certificates
- Browser Credentials
- Personal Documents
- Application Secrets
- Database Credentials

Requirements:

- Detect sensitive information where technically possible.
- Do not silently export secrets or private keys.
- Require explicit user authorization before including sensitive information.
- Encrypt approved sensitive data.
- Exclude secrets from logs and reports.
- Clearly identify sensitive items during migration review.

### 7.3 Data Retention

- Preserve migration packages until manually deleted or according to an explicitly configured retention policy.
- Do not silently delete backups.
- Keep migration history and security logs separate from temporary data.
- Clearly communicate storage usage.
- Require confirmation before deleting important migration data.

## 8. Migration Package Security

Every migration package must be treated as untrusted input until validated.

### 8.1 Package Validation

Before importing or restoring a package:

- Validate package structure.
- Validate metadata.
- Verify integrity information.
- Verify cryptographic authentication where applicable.
- Check file sizes and declared limits.
- Detect malformed entries.
- Validate file paths.
- Detect duplicate or conflicting entries.
- Reject unsupported package formats safely.

### 8.2 Integrity Verification

Use cryptographic hashes to verify package contents.

Requirements:

- Use SHA-256 or stronger approved cryptographic hashes.
- Verify package integrity before restoration.
- Detect unexpected modifications.
- Do not trust filenames or metadata as proof of integrity.
- Report validation failures clearly.

A successful hash comparison alone does not establish that package content is safe.

### 8.3 Archive Security

Protect against:

- Path Traversal
- Directory Traversal
- Malicious Symbolic Links
- Unexpected File Types
- Decompression Bombs
- Excessive File Counts
- Oversized Files
- Malformed Archive Metadata

Never allow package extraction outside the designated destination directory.

## 9. Plugin Security

Plugins are untrusted extensions unless explicitly verified and authorized.

### 9.1 Plugin Isolation

- Use isolated plugin storage.
- Separate plugin data from application data.
- Restrict access to sensitive application resources.
- Prevent unauthorized access to other plugins.
- Avoid unrestricted filesystem access.

### 9.2 Plugin Permissions

Plugins must declare required permissions.

Examples:

- Filesystem Access
- Network Access
- Device Access
- Process Execution
- Resource Usage

Requirements:

- Validate permissions before activation.
- Apply least-privilege access.
- Do not silently grant additional permissions.
- Allow users to review plugin permissions.
- Revalidate permissions when plugin versions change.

### 9.3 Plugin Runtime Security

Supported runtime types:

- Rust Native Interface
- WebAssembly Host Interface
- External Process Runtime

Runtime-specific requirements:

**Rust Native Plugins**
- Treat native plugins as trusted-code-level components.
- Do not assume memory or filesystem isolation.
- Restrict native interfaces to approved application boundaries.

**WebAssembly Plugins**
- Restrict host capabilities.
- Apply resource limits.
- Prevent unauthorized host access.
- Validate imported functions and permissions.

**External Process Plugins**
- Use JSON-RPC over stdio.
- Validate incoming and outgoing messages.
- Restrict process permissions.
- Apply execution timeouts and resource limits.
- Avoid shell command construction from untrusted input.

### 9.4 Plugin Supply Chain

- Verify plugin source and identity.
- Validate package integrity.
- Support version pinning.
- Support rollback.
- Track plugin dependencies.
- Record installation and update events.
- Do not automatically trust community or custom repositories.

## 10. Dependency Security

- Prefer maintained and trusted dependencies.
- Review new dependencies before introducing them.
- Avoid unnecessary dependencies.
- Monitor known security vulnerabilities.
- Keep dependency versions controlled.
- Review dependency changes before updates.
- Avoid downloading dependencies from untrusted sources.
- Do not disable security checks to resolve dependency problems.

Use appropriate Rust ecosystem tools, including Cargo auditing and dependency analysis where available.

Enforcement in this repository:

- `dependency-allowlist.txt` lists every permitted crate with its expected repository. `tests/dependencies.rs` fails on any crate not listed, in the wrong section, not pinned exactly, or sourced from git or a path.
- `scripts/vet_crate.py` checks a crate on crates.io before adding it: it must exist, its repository must match, and it must meet minimum download, age, and not-yanked thresholds. This guards against hallucinated and typo-squatted crate names.
- `deny.toml` (`cargo deny check`) allows crates.io only, fails on RustSec vulnerabilities, unsound, unmaintained, or yanked crates, wildcard versions, and unapproved licenses.

## 11. Privilege and Permission Management

MigrateX must follow the principle of least privilege.

- Run without administrator privileges by default.
- Request elevation only when necessary.
- Use just-in-time privilege elevation.
- Explain why elevated access is required.
- Request approval before privileged operations.
- Limit elevated operations to the required task.
- Never keep unnecessary elevated processes running.
- Handle privilege failures safely.

## 12. File System Security

All filesystem operations must validate their targets.

Requirements:

- Normalize and validate paths.
- Prevent path traversal.
- Validate destination boundaries.
- Handle symbolic links safely.
- Avoid unsafe temporary file locations.
- Prevent accidental overwrites.
- Use atomic file operations where appropriate.
- Apply secure file permissions.
- Avoid following unexpected links outside approved directories.

Never trust paths supplied by external packages or plugins.

## 13. Network Security

Network communication must be secure by default.

Requirements:

- Authenticate remote devices.
- Encrypt network communication.
- Validate remote endpoints.
- Reject unauthorized connections.
- Apply connection timeouts.
- Limit message sizes.
- Validate protocol messages.
- Protect against replay attacks where applicable.
- Avoid exposing unnecessary network services.
- Do not automatically expose the application to public networks.

Offline operation must remain available without requiring cloud connectivity.

## 14. Job and Recovery Security

Migration jobs and checkpoints must be protected against manipulation.

- Validate checkpoint metadata.
- Verify checkpoint integrity.
- Associate checkpoints with the correct migration job and destination.
- Reject incompatible or corrupted recovery data.
- Revalidate the destination before resuming.
- Preserve original migration results.
- Never resume an unverified job automatically.
- Record recovery and rollback events.

Recovery must not bypass migration validation or authorization.

## 15. Logging and Audit

Security-relevant events must be recorded.

Examples:

- Device Authentication
- Device Authorization
- Pairing Events
- Permission Changes
- Privilege Elevation
- Package Validation
- Integrity Verification
- Plugin Installation
- Plugin Updates
- Security Failures
- Recovery Operations
- Sensitive Data Access

Requirements:

- Never log passwords, encryption keys, private keys, or authentication tokens.
- Avoid logging sensitive personal data.
- Protect logs against unauthorized modification.
- Use timestamps consistently.
- Include sufficient context for troubleshooting.
- Keep security logs separate from ordinary application notifications.

## 16. Error Handling

Security-related errors must fail safely.

- Do not continue when integrity verification fails.
- Do not silently bypass authentication.
- Do not ignore authorization failures.
- Do not automatically trust corrupted packages.
- Do not expose secrets in error messages.
- Do not reveal sensitive internal details to untrusted plugins.
- Provide actionable but safe error messages.
- Preserve relevant diagnostic information without exposing sensitive data.

## 17. Application Security

The application itself must follow secure development practices.

- Validate all external inputs.
- Avoid unsafe Rust where possible.
- Document and review necessary unsafe blocks.
- Avoid command injection.
- Avoid path injection.
- Avoid insecure deserialization.
- Handle untrusted data defensively.
- Protect sensitive in-memory data where practical.
- Avoid hardcoded secrets.
- Keep security-sensitive code small and reviewable.

## 18. Security Testing

Security must be tested throughout development.

Required testing areas:

- Authentication and authorization
- Encryption and decryption
- Package integrity verification
- Archive extraction safety
- Filesystem path validation
- Plugin isolation
- Dependency validation
- Network communication
- Privilege elevation
- Recovery validation
- Sensitive data handling
- Error handling

Recommended techniques:

- Unit Testing
- Integration Testing
- Fuzz Testing
- Property-Based Testing
- Dependency Auditing
- Static Analysis
- Security Regression Testing

Every discovered security issue must be evaluated and tracked.

## 19. Security Incident Handling

When a security issue is discovered:

1. Stop the affected operation when necessary.
2. Prevent further unauthorized access.
3. Preserve relevant diagnostic information.
4. Identify the affected components.
5. Assess potential data exposure or integrity impact.
6. Fix the root cause.
7. Add regression tests.
8. Update relevant documentation.
9. Update `ROADMAP.md` when follow-up work is required.

Do not hide security failures or mark unresolved vulnerabilities as fixed.

## 20. Security Requirements for Development

Every new feature must be reviewed for security implications.

Before completing a feature, verify:

- Does it access sensitive data?
- Does it communicate with another device?
- Does it execute external code?
- Does it require elevated privileges?
- Does it modify files or configurations?
- Does it process untrusted input?
- Does it expose new APIs or interfaces?
- Does it affect encryption or authentication?
- Does it introduce a new dependency?

If any answer is yes, apply the relevant security requirements and tests.

## 21. Security Checklist

Before releasing a feature or version:

- [ ] Authentication is properly enforced.
- [ ] Authorization is checked.
- [ ] Sensitive data is protected.
- [ ] Encryption is correctly implemented.
- [ ] Package integrity is verified.
- [ ] Filesystem paths are validated.
- [ ] Untrusted input is handled safely.
- [ ] Plugin permissions are enforced.
- [ ] Network communication is protected.
- [ ] Privileges are minimized.
- [ ] Logs do not expose secrets.
- [ ] Recovery data is validated.
- [ ] Security tests have been performed.
- [ ] Known security issues are documented.

## 22. Final Security Rule

Security must never be sacrificed for convenience or implementation speed.

Never silently weaken security controls, bypass validation, expose sensitive data, or perform unauthorized operations.

When security requirements cannot be satisfied, stop the affected operation, explain the limitation, and propose a safe alternative.

All implementation decisions must remain consistent with `SPEC.md`, `PRD.md`, and `ARCHITECTURE.md`.