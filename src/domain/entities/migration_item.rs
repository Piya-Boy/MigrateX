//! Something the user can migrate, and the method chosen for it (`SPEC.md` §7).

use crate::domain::errors::MigrationItemError;

/// How an item can be moved to the destination (`SPEC.md` §7).
///
/// The mockups (`design/mockups/Items.dc.html`) name five of these; their keys are noted.
/// Their "skip" is [`MethodChoice::Skip`], not a method.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MigrationMethod {
    /// Mockup `copy`: "Copy files".
    FileBased,
    /// Mockup `export`: "Export / import configuration".
    ConfigurationExportImport,
    /// Mockup `dump`: "Dump & restore data".
    ApplicationSpecific,
    PackageBased,
    /// Mockup `reinstall`: "Reinstall + restore settings".
    ReinstallWithConfiguration,
    DependencyReconstruction,
    PluginProvided,
    /// Mockup `guided`: "Guided manual install".
    Manual,
}

/// How much of an item MigrateX can migrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SupportLevel {
    Full,
    /// MigrateX migrates only some parts, or only guides a manual step; the item's
    /// note says what is not migrated.
    Partial,
    /// No method exists. The item is reported, never silently dropped.
    Unsupported,
}

/// The user's decision for an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MethodChoice {
    Migrate(MigrationMethod),
    Skip,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(String);

impl ItemId {
    /// Returns `None` for an empty or blank id.
    pub fn new(id: impl Into<String>) -> Option<Self> {
        let id = id.into();
        (!id.trim().is_empty()).then_some(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// An id made of a fixed, non-blank prefix and a key, so it is never blank.
    pub(crate) fn prefixed(prefix: &'static str, key: &str) -> Self {
        debug_assert!(!prefix.trim().is_empty());
        Self(format!("{prefix}:{key}"))
    }
}

/// A scanned item with the methods available for it.
///
/// No method is chosen on creation, not even the recommended one: the user reviews
/// and selects each method (`CLAUDE.md` Migration Safety Rules).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationItem {
    id: ItemId,
    name: String,
    support: SupportLevel,
    methods: Vec<MigrationMethod>,
    recommended: Option<MigrationMethod>,
    /// What the methods do and what they leave out (`SPEC.md` §7), shown with the item
    /// on the Items and Methods steps.
    note: String,
    choice: Option<MethodChoice>,
}

impl MigrationItem {
    /// Checks that `support`, `methods`, and `recommended` agree, and that an item
    /// MigrateX cannot fully migrate has a note saying what is left out.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        support: SupportLevel,
        methods: Vec<MigrationMethod>,
        recommended: Option<MigrationMethod>,
        note: impl Into<String>,
    ) -> Result<Self, MigrationItemError> {
        let id = ItemId::new(id).ok_or(MigrationItemError::BlankId)?;
        match (support, methods.is_empty()) {
            (SupportLevel::Unsupported, false) => {
                return Err(MigrationItemError::UnsupportedWithMethods);
            }
            (SupportLevel::Full | SupportLevel::Partial, true) => {
                return Err(MigrationItemError::NoMethods);
            }
            _ => {}
        }
        if let Some(method) = recommended
            && !methods.contains(&method)
        {
            return Err(MigrationItemError::MethodNotAvailable(method));
        }
        let note = note.into();
        if support != SupportLevel::Full && note.trim().is_empty() {
            return Err(MigrationItemError::MissingNote);
        }
        Ok(Self {
            id,
            name: name.into(),
            support,
            methods,
            recommended,
            note,
            choice: None,
        })
    }

    /// Records the user's choice. Unsupported items take no choice; a method must be
    /// one of the item's methods.
    pub fn choose(&mut self, choice: MethodChoice) -> Result<(), MigrationItemError> {
        if self.support == SupportLevel::Unsupported {
            return Err(MigrationItemError::Unsupported);
        }
        if let MethodChoice::Migrate(method) = choice
            && !self.methods.contains(&method)
        {
            return Err(MigrationItemError::MethodNotAvailable(method));
        }
        self.choice = Some(choice);
        Ok(())
    }

    pub fn id(&self) -> &ItemId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn support(&self) -> SupportLevel {
        self.support
    }

    pub fn methods(&self) -> &[MigrationMethod] {
        &self.methods
    }

    pub fn recommended(&self) -> Option<MigrationMethod> {
        self.recommended
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    /// `None` until the user chooses.
    pub fn choice(&self) -> Option<MethodChoice> {
        self.choice
    }
}

#[cfg(test)]
mod tests {
    use super::MigrationMethod::*;
    use super::*;

    /// Shaped like the "vscode" item in `design/mockups/Items.dc.html`.
    fn editor() -> MigrationItem {
        MigrationItem::new(
            "editor",
            "Fixture Editor",
            SupportLevel::Full,
            vec![
                ReinstallWithConfiguration,
                ConfigurationExportImport,
                FileBased,
            ],
            Some(ReinstallWithConfiguration),
            "",
        )
        .expect("valid item")
    }

    #[test]
    fn recommendation_is_not_applied_silently() {
        let item = editor();
        assert_eq!(item.recommended(), Some(ReinstallWithConfiguration));
        assert_eq!(item.choice(), None);
    }

    #[test]
    fn user_choice_must_be_an_available_method() {
        let mut item = editor();
        assert_eq!(
            item.choose(MethodChoice::Migrate(PackageBased)),
            Err(MigrationItemError::MethodNotAvailable(PackageBased))
        );
        assert_eq!(item.choice(), None);
        assert_eq!(item.choose(MethodChoice::Migrate(FileBased)), Ok(()));
        assert_eq!(item.choice(), Some(MethodChoice::Migrate(FileBased)));
        assert_eq!(item.choose(MethodChoice::Skip), Ok(()));
        assert_eq!(item.choice(), Some(MethodChoice::Skip));
    }

    #[test]
    fn unsupported_item_takes_no_choice() {
        let mut item = MigrationItem::new(
            "driver",
            "Fixture Driver",
            SupportLevel::Unsupported,
            vec![],
            None,
            "fixture note",
        )
        .expect("valid item");
        assert_eq!(
            item.choose(MethodChoice::Skip),
            Err(MigrationItemError::Unsupported)
        );
        assert_eq!(item.choice(), None);
    }

    #[test]
    fn inconsistent_items_are_rejected() {
        let new = |id: &str, support, methods, recommended| {
            MigrationItem::new(id, "x", support, methods, recommended, "note").map(|_| ())
        };
        assert_eq!(
            new(" ", SupportLevel::Full, vec![FileBased], None),
            Err(MigrationItemError::BlankId)
        );
        assert_eq!(
            new("a", SupportLevel::Partial, vec![], None),
            Err(MigrationItemError::NoMethods)
        );
        assert_eq!(
            new("a", SupportLevel::Unsupported, vec![Manual], None),
            Err(MigrationItemError::UnsupportedWithMethods)
        );
        assert_eq!(
            new("a", SupportLevel::Full, vec![FileBased], Some(Manual)),
            Err(MigrationItemError::MethodNotAvailable(Manual))
        );
        for support in [SupportLevel::Partial, SupportLevel::Unsupported] {
            let methods = if support == SupportLevel::Partial {
                vec![Manual]
            } else {
                vec![]
            };
            assert_eq!(
                MigrationItem::new("a", "x", support, methods, None, " ").map(|_| ()),
                Err(MigrationItemError::MissingNote)
            );
        }
        assert!(MigrationItem::new("a", "x", SupportLevel::Full, vec![Manual], None, "").is_ok());
    }
}
