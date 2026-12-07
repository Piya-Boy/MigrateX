//! A migration package in the package store, and whether it may be restored
//! (`SPEC.md` §9, `SECURITY.md` §8).

use super::device::DeviceId;
use super::package_manifest::PackageManifest;
use crate::domain::errors::PackageError;
use crate::domain::value_objects::check_results::ValidationVerdict;

/// Result of the last package validation (Packages mockup: Valid, Unverified, Failed check).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageValidation {
    /// Not validated, or not yet for the destination at hand.
    Unverified,
    /// Passed validation for this destination.
    Valid { destination: DeviceId },
    /// Failed validation. The package is blocked from restore.
    Failed,
}

/// Why a package cannot be restored to a destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreBlocker {
    NotValidated,
    /// Validated for another destination; a package is reused only after it is
    /// validated again for the new one (`SPEC.md` §9).
    ValidatedForOtherDestination,
    ValidationFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub manifest: PackageManifest,
    validation: PackageValidation,
}

impl Package {
    /// A package starts unverified, also when it was just exported: it is untrusted
    /// input until validated (`SECURITY.md` §8).
    pub fn new(id: impl Into<String>, name: impl Into<String>, manifest: PackageManifest) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            manifest,
            validation: PackageValidation::Unverified,
        }
    }

    /// Records a validation run for `destination`.
    pub fn record_validation(
        &mut self,
        destination: DeviceId,
        verdict: ValidationVerdict,
    ) -> Result<(), PackageError> {
        self.validation = match verdict {
            ValidationVerdict::NotRun => return Err(PackageError::ValidationNotRun),
            ValidationVerdict::Failed => PackageValidation::Failed,
            ValidationVerdict::Passed | ValidationVerdict::PassedWithWarnings => {
                PackageValidation::Valid { destination }
            }
        };
        Ok(())
    }

    /// `None` when the package may be restored to `destination`.
    pub fn restore_blocker(&self, destination: &DeviceId) -> Option<RestoreBlocker> {
        match &self.validation {
            PackageValidation::Unverified => Some(RestoreBlocker::NotValidated),
            PackageValidation::Failed => Some(RestoreBlocker::ValidationFailed),
            PackageValidation::Valid { destination: d } if d == destination => None,
            PackageValidation::Valid { .. } => Some(RestoreBlocker::ValidatedForOtherDestination),
        }
    }

    pub fn validation(&self) -> &PackageValidation {
        &self.validation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::package_manifest::SUPPORTED_FORMAT_VERSION;

    fn package() -> Package {
        let manifest = PackageManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            items: vec![],
            entries: vec![],
        };
        Package::new("p1", "fixture-package", manifest)
    }

    fn device(id: &str) -> DeviceId {
        DeviceId::new(id).expect("valid id")
    }

    #[test]
    fn new_package_is_not_restorable() {
        assert_eq!(
            package().restore_blocker(&device("new-pc")),
            Some(RestoreBlocker::NotValidated)
        );
    }

    #[test]
    fn validation_holds_only_for_its_destination() {
        let mut p = package();
        p.record_validation(device("new-pc"), ValidationVerdict::PassedWithWarnings)
            .expect("ran");
        assert_eq!(p.restore_blocker(&device("new-pc")), None);
        assert_eq!(
            p.restore_blocker(&device("other-pc")),
            Some(RestoreBlocker::ValidatedForOtherDestination)
        );
    }

    #[test]
    fn failed_validation_blocks_restore() {
        let mut p = package();
        p.record_validation(device("new-pc"), ValidationVerdict::Passed)
            .expect("ran");
        p.record_validation(device("new-pc"), ValidationVerdict::Failed)
            .expect("ran");
        assert_eq!(
            p.restore_blocker(&device("new-pc")),
            Some(RestoreBlocker::ValidationFailed)
        );
    }

    #[test]
    fn a_run_that_did_not_happen_changes_nothing() {
        let mut p = package();
        p.record_validation(device("new-pc"), ValidationVerdict::Passed)
            .expect("ran");
        assert_eq!(
            p.record_validation(device("new-pc"), ValidationVerdict::NotRun),
            Err(PackageError::ValidationNotRun)
        );
        assert_eq!(p.restore_blocker(&device("new-pc")), None);
    }
}
