//! Final outcome of a job or migration item (`SPEC.md` §18).

/// The six completion states. Partial success is never full success: only
/// [`CompletionState::Completed`] counts as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompletionState {
    Completed,
    CompletedWithWarnings,
    Failed,
    Skipped,
    Unsupported,
    Cancelled,
}

impl CompletionState {
    pub const ALL: [CompletionState; 6] = [
        CompletionState::Completed,
        CompletionState::CompletedWithWarnings,
        CompletionState::Failed,
        CompletionState::Skipped,
        CompletionState::Unsupported,
        CompletionState::Cancelled,
    ];

    /// True only for a clean, complete success.
    pub const fn is_full_success(self) -> bool {
        matches!(self, CompletionState::Completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_completed_is_full_success() {
        let full: Vec<_> = CompletionState::ALL
            .into_iter()
            .filter(|s| s.is_full_success())
            .collect();
        assert_eq!(full, [CompletionState::Completed]);
    }
}
