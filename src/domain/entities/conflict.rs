//! A clash between incoming data and the destination, found before restore (`SPEC.md` §12).

use super::migration_item::ItemId;
use crate::domain::errors::ConflictError;

/// The kinds of conflict `SPEC.md` §12 requires detecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    ExistingFiles,
    ExistingConfiguration,
    Version,
    ApplicationCompatibility,
    Dependency,
    InsufficientStorage,
}

/// How a conflict is handled. Names and meanings follow the mockup
/// (`design/mockups/Conflicts.dc.html`, `copts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictResolution {
    /// Combine both; the source wins on equal keys.
    Merge,
    /// Leave the destination as is.
    KeepDestination,
    /// Replace the destination. A backup copy is made first.
    Overwrite,
    /// Keep both; incoming files are renamed.
    KeepBoth,
}

impl ConflictResolution {
    /// Overwrite replaces destination data, so the UI marks it high risk.
    pub const fn is_high_risk(self) -> bool {
        matches!(self, ConflictResolution::Overwrite)
    }
}

/// A conflict and the user's resolution. There is no default resolution: data is
/// never overwritten silently (`SPEC.md` §12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    id: String,
    item: ItemId,
    kind: ConflictKind,
    options: Vec<ConflictResolution>,
    resolution: Option<ConflictResolution>,
}

impl Conflict {
    pub fn new(
        id: impl Into<String>,
        item: ItemId,
        kind: ConflictKind,
        options: Vec<ConflictResolution>,
    ) -> Result<Self, ConflictError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(ConflictError::BlankId);
        }
        if options.is_empty() {
            return Err(ConflictError::NoOptions);
        }
        Ok(Self {
            id,
            item,
            kind,
            options,
            resolution: None,
        })
    }

    /// Records the user's resolution; it must be one of the offered options.
    pub fn resolve(&mut self, resolution: ConflictResolution) -> Result<(), ConflictError> {
        if !self.options.contains(&resolution) {
            return Err(ConflictError::NotOffered(resolution));
        }
        self.resolution = Some(resolution);
        Ok(())
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn item(&self) -> &ItemId {
        &self.item
    }

    pub fn kind(&self) -> ConflictKind {
        self.kind
    }

    pub fn options(&self) -> &[ConflictResolution] {
        &self.options
    }

    /// `None` until the user resolves it.
    pub fn resolution(&self) -> Option<ConflictResolution> {
        self.resolution
    }
}

#[cfg(test)]
mod tests {
    use super::ConflictResolution::*;
    use super::*;

    /// Shaped like conflict "c1" (an existing config file) in the Conflicts mockup.
    fn config_conflict() -> Conflict {
        Conflict::new(
            "c1",
            ItemId::new("vcs").expect("valid id"),
            ConflictKind::ExistingConfiguration,
            vec![Merge, KeepDestination, Overwrite],
        )
        .expect("valid conflict")
    }

    #[test]
    fn starts_unresolved_and_takes_an_offered_option() {
        let mut c = config_conflict();
        assert_eq!(c.resolution(), None);
        assert_eq!(
            c.resolve(KeepBoth),
            Err(ConflictError::NotOffered(KeepBoth))
        );
        assert_eq!(c.resolution(), None);
        assert_eq!(c.resolve(Merge), Ok(()));
        assert_eq!(c.resolution(), Some(Merge));
    }

    #[test]
    fn only_overwrite_is_high_risk() {
        let high: Vec<_> = [Merge, KeepDestination, Overwrite, KeepBoth]
            .into_iter()
            .filter(|r| r.is_high_risk())
            .collect();
        assert_eq!(high, [Overwrite]);
    }

    #[test]
    fn invalid_conflicts_are_rejected() {
        let item = || ItemId::new("a").expect("valid id");
        assert_eq!(
            Conflict::new("", item(), ConflictKind::Version, vec![Merge]),
            Err(ConflictError::BlankId)
        );
        assert_eq!(
            Conflict::new("c", item(), ConflictKind::InsufficientStorage, vec![]),
            Err(ConflictError::NoOptions)
        );
    }
}
