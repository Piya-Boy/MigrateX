# CODING_STANDARDS.md
# Coding Standards

## General
- Write readable, clear, and maintainable code.
- Use meaningful names for variables, functions, types, and modules.
- Separate responsibilities by function.
- Avoid duplicate code, but do not introduce abstractions prematurely.
- Handle errors explicitly and preserve error context.
- Avoid hardcoding constants that should be configurable.
- Add dependencies only when they provide clear value.
- Do not modify code unrelated to the task.

## Architecture
- Maintain boundaries between UI, application logic, domain, and infrastructure according to the project's architecture.
- Avoid circular dependencies.
- Define clear interfaces between modules.
- Do not couple business logic to the UI unnecessarily.
- Prioritize simplicity and testability.

## Error Handling
- Never swallow errors without a valid reason.
- Display user-friendly messages while logging technical details.
- Avoid unbounded retries.
- Ensure retryable operations account for idempotency.
- Define failure states and recovery paths appropriately.

## Security
- Never embed passwords, tokens, private keys, or secrets in source code.
- Validate inputs from untrusted sources.
- Apply the principle of least privilege.
- Do not write sensitive data to logs.
- Verify dependencies and their sources before adopting them.
- High-risk actions must require confirmation and impact verification.

## Verification
- Add or update tests when behavior changes.
- Verify build, tests, type checking, and linting using the project's tooling.
- Do not lower verification standards just to make checks pass.
- Report anything that has not been tested honestly.
