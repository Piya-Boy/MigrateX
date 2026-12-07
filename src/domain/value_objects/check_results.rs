//! Results of package validation and of verification on the destination
//! (`SPEC.md` §11 steps 12 and 19, `ARCHITECTURE.md` §3.3).
//!
//! Both follow `design/mockups/Validation.dc.html` and `Verification.dc.html`. Neither
//! reports success without evidence: no checks is "not run", and an item that cannot be
//! checked automatically is "unverified", never "passed".

use crate::domain::entities::migration_item::{ItemId, MethodChoice, MigrationMethod};

/// Result of one check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckStatus {
    Passed,
    Warning,
    Failed,
}

/// One package validation check, such as "Chunk hashes (SHA-256)".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationCheck {
    pub name: String,
    pub status: CheckStatus,
    /// What was found, shown to the user.
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValidationVerdict {
    NotRun,
    Passed,
    /// Warnings do not block the migration; the user reviews them in the preview.
    PassedWithWarnings,
    Failed,
}

impl ValidationVerdict {
    /// Whether the wizard may continue past package validation.
    pub const fn allows_continue(self) -> bool {
        matches!(
            self,
            ValidationVerdict::Passed | ValidationVerdict::PassedWithWarnings
        )
    }
}

/// The checks of one package validation run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationResult {
    pub checks: Vec<ValidationCheck>,
}

impl ValidationResult {
    pub fn verdict(&self) -> ValidationVerdict {
        let has = |s: CheckStatus| self.checks.iter().any(|c| c.status == s);
        if self.checks.is_empty() {
            ValidationVerdict::NotRun
        } else if has(CheckStatus::Failed) {
            ValidationVerdict::Failed
        } else if has(CheckStatus::Warning) {
            ValidationVerdict::PassedWithWarnings
        } else {
            ValidationVerdict::Passed
        }
    }
}

/// Verification result of one migrated item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemVerification {
    Passed,
    PassedWithWarnings,
    Failed,
    /// The user chose to skip the item.
    Skipped,
    /// The method cannot be checked automatically; the user checks it on the destination.
    Unverified,
}

impl ItemVerification {
    /// Status of an item from its method and, when it was checked, the check result.
    ///
    /// Skipped items need no check; manual (guided) installs cannot be checked, so their
    /// status is unverified whatever `checked` says. Any other item without a check
    /// result is unverified too.
    pub fn of(choice: MethodChoice, checked: Option<CheckStatus>) -> Self {
        match (choice, checked) {
            (MethodChoice::Skip, _) => Self::Skipped,
            (MethodChoice::Migrate(MigrationMethod::Manual), _) | (_, None) => Self::Unverified,
            (_, Some(CheckStatus::Passed)) => Self::Passed,
            (_, Some(CheckStatus::Warning)) => Self::PassedWithWarnings,
            (_, Some(CheckStatus::Failed)) => Self::Failed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerificationVerdict {
    /// Every item was skipped, or there were none: nothing was checked.
    NothingVerified,
    Passed,
    /// Some item has warnings or needs a manual check.
    PassedWithWarnings,
    Failed,
}

/// Verification of every item of a finished job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerificationResult {
    pub items: Vec<(ItemId, ItemVerification)>,
}

impl VerificationResult {
    pub fn verdict(&self) -> VerificationVerdict {
        let has = |v: ItemVerification| self.items.iter().any(|(_, s)| *s == v);
        if has(ItemVerification::Failed) {
            VerificationVerdict::Failed
        } else if has(ItemVerification::PassedWithWarnings) || has(ItemVerification::Unverified) {
            VerificationVerdict::PassedWithWarnings
        } else if has(ItemVerification::Passed) {
            VerificationVerdict::Passed
        } else {
            VerificationVerdict::NothingVerified
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CheckStatus::*;

    fn validation(statuses: &[CheckStatus]) -> ValidationResult {
        ValidationResult {
            checks: statuses
                .iter()
                .map(|&status| ValidationCheck {
                    name: "check".to_owned(),
                    status,
                    detail: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn validation_verdict() {
        use ValidationVerdict as V;
        let cases: [(&[CheckStatus], V); 5] = [
            (&[], V::NotRun),
            (&[Passed, Passed], V::Passed),
            (&[Passed, Warning], V::PassedWithWarnings),
            (&[Warning, Failed], V::Failed),
            (&[Failed, Passed], V::Failed),
        ];
        for (statuses, expected) in cases {
            assert_eq!(validation(statuses).verdict(), expected, "{statuses:?}");
        }
        let continues: Vec<_> = [V::NotRun, V::Passed, V::PassedWithWarnings, V::Failed]
            .into_iter()
            .filter(|v| v.allows_continue())
            .collect();
        assert_eq!(continues, [V::Passed, V::PassedWithWarnings]);
    }

    #[test]
    fn item_status_from_method_and_check() {
        use ItemVerification as I;
        let copy = MethodChoice::Migrate(MigrationMethod::FileBased);
        let manual = MethodChoice::Migrate(MigrationMethod::Manual);
        assert_eq!(I::of(copy, Some(Passed)), I::Passed);
        assert_eq!(I::of(copy, Some(Warning)), I::PassedWithWarnings);
        assert_eq!(I::of(copy, Some(Failed)), I::Failed);
        assert_eq!(I::of(copy, None), I::Unverified);
        assert_eq!(I::of(manual, Some(Passed)), I::Unverified);
        assert_eq!(I::of(MethodChoice::Skip, Some(Failed)), I::Skipped);
    }

    #[test]
    fn verification_verdict_never_overstates() {
        use ItemVerification as I;
        use VerificationVerdict as V;
        let cases: [(&[I], V); 7] = [
            (&[], V::NothingVerified),
            (&[I::Skipped], V::NothingVerified),
            (&[I::Passed, I::Skipped], V::Passed),
            (&[I::Passed, I::Unverified], V::PassedWithWarnings),
            (&[I::Passed, I::PassedWithWarnings], V::PassedWithWarnings),
            (&[I::Unverified], V::PassedWithWarnings),
            (&[I::Passed, I::Unverified, I::Failed], V::Failed),
        ];
        for (statuses, expected) in cases {
            let result = VerificationResult {
                items: statuses
                    .iter()
                    .enumerate()
                    .map(|(i, &s)| (ItemId::new(format!("i{i}")).expect("valid id"), s))
                    .collect(),
            };
            assert_eq!(result.verdict(), expected, "{statuses:?}");
        }
    }
}
