//! Migration orchestration.

/// Writes Git's settings on the destination; restore runs it once the backups of
/// what it replaces have somewhere to go.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the restore engine calls it next")
)]
pub mod git_files;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the restore engine calls it next")
)]
pub mod git_originals;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "driven by the migration flow (item 16)")
)]
pub mod restore;
