//! Domain error types.

use std::fmt;

use crate::domain::entities::migration_item::MigrationMethod;
use crate::domain::value_objects::job_state::JobState;

/// A job state change that `ARCHITECTURE.md` §11 does not allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobTransitionError {
    pub from: JobState,
    pub to: JobState,
}

impl fmt::Display for JobTransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "job cannot move from {:?} to {:?}", self.from, self.to)
    }
}

impl std::error::Error for JobTransitionError {}

/// A migration item that is inconsistent, or a method choice it cannot take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationItemError {
    BlankId,
    /// A supported item needs at least one method.
    NoMethods,
    /// An unsupported item cannot offer methods.
    UnsupportedWithMethods,
    /// The item does not offer this method.
    MethodNotAvailable(MigrationMethod),
    /// Unsupported items cannot be migrated or skipped; they are reported.
    Unsupported,
}

impl fmt::Display for MigrationItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankId => f.write_str("migration item id is blank"),
            Self::NoMethods => f.write_str("supported migration item has no methods"),
            Self::UnsupportedWithMethods => {
                f.write_str("unsupported migration item cannot have methods")
            }
            Self::MethodNotAvailable(m) => write!(f, "method {m:?} is not available for this item"),
            Self::Unsupported => f.write_str("migration item is unsupported"),
        }
    }
}

impl std::error::Error for MigrationItemError {}
