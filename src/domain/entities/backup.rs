//! Backups taken on the destination during a migration (`SPEC.md` §9; Backup
//! Configuration mockup).

use std::num::NonZeroU32;

use super::device::DeviceId;
use super::migration_job::JobId;

/// Where backups are stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupLocation {
    Destination,
    /// A storage device, such as an external SSD or a network share.
    Storage(DeviceId),
}

/// How long backups are kept. Expiry is not deletion: backups are never deleted
/// silently (`SECURITY.md` §7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retention {
    Days(NonZeroU32),
    UntilRemoved,
}

/// Backup settings of a migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupPolicy {
    /// Back up destination files before a conflict resolution overwrites them.
    pub before_overwrite: bool,
    /// Create a restore point on the destination before the migration.
    pub restore_point: bool,
    pub location: BackupLocation,
    pub retention: Retention,
}

impl Default for BackupPolicy {
    /// The mockup's defaults: both backups on, stored on the destination, kept 30 days.
    fn default() -> Self {
        Self {
            before_overwrite: true,
            restore_point: true,
            location: BackupLocation::Destination,
            retention: Retention::Days(NonZeroU32::new(30).expect("30 is not zero")),
        }
    }
}

/// A backup that was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub id: String,
    /// The job that created it.
    pub job: JobId,
    pub location: BackupLocation,
    pub retention: Retention,
}

impl Backup {
    /// Whether the retention period is over after `age_days`. An expired backup is only
    /// offered for removal; nothing is deleted without the user.
    pub fn is_expired(&self, age_days: u32) -> bool {
        match self.retention {
            Retention::Days(days) => age_days >= days.get(),
            Retention::UntilRemoved => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_keeps_backups_on() {
        let p = BackupPolicy::default();
        assert!(p.before_overwrite && p.restore_point);
        assert_eq!(p.location, BackupLocation::Destination);
        assert_eq!(
            p.retention,
            Retention::Days(NonZeroU32::new(30).expect("non-zero"))
        );
    }

    #[test]
    fn expiry_follows_retention() {
        let backup = |retention| Backup {
            id: "b1".to_owned(),
            job: JobId::new("MX-1").expect("valid id"),
            location: BackupLocation::Destination,
            retention,
        };
        let week = backup(Retention::Days(NonZeroU32::new(7).expect("non-zero")));
        assert!(!week.is_expired(6));
        assert!(week.is_expired(7));
        assert!(!backup(Retention::UntilRemoved).is_expired(u32::MAX));
    }
}
