//! Something a migration item needs on the destination (`SPEC.md` §8).

use super::migration_item::ItemId;
use crate::domain::errors::DependencyError;

/// State of the dependency on the destination device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DependencyStatus {
    Present,
    Missing,
    /// Present, but older than what the source uses.
    Outdated,
}

/// The user's decision for a dependency that is missing or outdated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DependencyDecision {
    /// Install or update it on the destination.
    Install,
    /// Leave it; the items that need it may fail or migrate partially.
    Skip,
}

/// A dependency with the items that need it. Nothing is installed without the
/// user's decision (`SPEC.md` §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    id: String,
    name: String,
    required_by: Vec<ItemId>,
    status: DependencyStatus,
    /// Versions, constraints, size, or restart needs, where known (`SPEC.md` §8), as
    /// the Dependencies step shows them. May be empty.
    info: String,
    decision: Option<DependencyDecision>,
}

impl Dependency {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        required_by: Vec<ItemId>,
        status: DependencyStatus,
        info: impl Into<String>,
    ) -> Result<Self, DependencyError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(DependencyError::BlankId);
        }
        if required_by.is_empty() {
            return Err(DependencyError::NotRequired);
        }
        Ok(Self {
            id,
            name: name.into(),
            required_by,
            status,
            info: info.into(),
            decision: None,
        })
    }

    /// Records the user's decision. A dependency already present needs none.
    pub fn decide(&mut self, decision: DependencyDecision) -> Result<(), DependencyError> {
        if self.status == DependencyStatus::Present {
            return Err(DependencyError::AlreadyPresent);
        }
        self.decision = Some(decision);
        Ok(())
    }

    /// True while the dependency is missing or outdated and the user has not decided.
    pub fn needs_decision(&self) -> bool {
        self.status != DependencyStatus::Present && self.decision.is_none()
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn required_by(&self) -> &[ItemId] {
        &self.required_by
    }

    pub fn status(&self) -> DependencyStatus {
        self.status
    }

    pub fn info(&self) -> &str {
        &self.info
    }

    pub fn decision(&self) -> Option<DependencyDecision> {
        self.decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(status: DependencyStatus) -> Dependency {
        let item = ItemId::new("runtime-user").expect("valid id");
        Dependency::new("runtime", "Fixture Runtime", vec![item], status, "").expect("valid")
    }

    #[test]
    fn missing_or_outdated_needs_a_decision_until_made() {
        for status in [DependencyStatus::Missing, DependencyStatus::Outdated] {
            let mut d = dep(status);
            assert!(d.needs_decision());
            assert_eq!(d.decision(), None);
            assert_eq!(d.decide(DependencyDecision::Install), Ok(()));
            assert!(!d.needs_decision());
            assert_eq!(d.decision(), Some(DependencyDecision::Install));
        }
    }

    #[test]
    fn present_dependency_needs_no_decision() {
        let mut d = dep(DependencyStatus::Present);
        assert!(!d.needs_decision());
        assert_eq!(
            d.decide(DependencyDecision::Install),
            Err(DependencyError::AlreadyPresent)
        );
    }

    #[test]
    fn invalid_dependencies_are_rejected() {
        let item = || vec![ItemId::new("a").expect("valid id")];
        assert_eq!(
            Dependency::new(" ", "x", item(), DependencyStatus::Missing, ""),
            Err(DependencyError::BlankId)
        );
        assert_eq!(
            Dependency::new("x", "x", vec![], DependencyStatus::Missing, ""),
            Err(DependencyError::NotRequired)
        );
    }
}
