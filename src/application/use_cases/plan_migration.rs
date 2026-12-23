//! Build a migration plan from the user's selection (`SPEC.md` §11 steps 6 and 7).
//!
//! The items offered for a snapshot's candidates come from the migration strategy
//! registry (`ARCHITECTURE.md` §21 item 7). This use case takes the ones the user
//! selected, applies the methods the user chose, and returns the plan. It never picks a
//! method: an item without the user's choice stays unchosen and blocks the plan.
//!
//! Before a job is created, the caller keeps this order, because every snapshot
//! refresh drops approvals:
//! 1. Revalidate the source: `scan_snapshot(adapter, source, Some(&snapshot))`.
//! 2. Let the user review that snapshot and approve its unverified items.
//! 3. Create the job with that same snapshot (`MigrationJob::new`).

use std::fmt;

use crate::domain::entities::device::Device;
use crate::domain::entities::migration_item::{ItemId, MethodChoice, MigrationItem};
use crate::domain::entities::migration_plan::MigrationPlan;
use crate::domain::errors::MigrationItemError;

/// One item the user selected, and the method chosen for it, if any yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub id: ItemId,
    pub choice: Option<MethodChoice>,
}

/// Why a selection cannot become a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanningError {
    /// No item is offered with this id.
    NotOffered(ItemId),
    /// The item cannot take the chosen method.
    Choice(ItemId, MigrationItemError),
}

impl fmt::Display for PlanningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOffered(_) => f.write_str("the selected item is not offered for migration"),
            Self::Choice(_, e) => write!(f, "the selected method cannot be used: {e}"),
        }
    }
}

impl std::error::Error for PlanningError {}

/// The plan for moving the selected items from `source` to `destination`, in
/// selection order. Dependencies and conflicts start empty; dependency management and
/// conflict detection (`ARCHITECTURE.md` §21 items 8 and 13) add them. Readiness is
/// checked separately with [`MigrationPlan::blockers`] against the latest snapshot.
pub fn plan_migration(
    source: Device,
    destination: Device,
    offered: &[MigrationItem],
    selection: &[Selection],
) -> Result<MigrationPlan, PlanningError> {
    let items = selection
        .iter()
        .map(|selected| {
            let mut item = offered
                .iter()
                .find(|item| item.id() == &selected.id)
                .cloned()
                .ok_or_else(|| PlanningError::NotOffered(selected.id.clone()))?;
            if let Some(choice) = selected.choice {
                item.choose(choice)
                    .map_err(|e| PlanningError::Choice(selected.id.clone(), e))?;
            }
            Ok(item)
        })
        .collect::<Result<_, _>>()?;
    Ok(MigrationPlan {
        source,
        destination,
        items,
        dependencies: Vec::new(),
        conflicts: Vec::new(),
        include_secrets: false,
        backup: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::use_cases::scan_device::scan_snapshot;
    use crate::application::use_cases::tracked::{Tracked, app, device};
    use crate::domain::entities::device::{ConnectionStatus, DeviceId, DeviceRole, TrustState};
    use crate::domain::entities::migration_candidate::candidates;
    use crate::domain::entities::migration_item::{MigrationMethod, SupportLevel};
    use crate::domain::entities::migration_job::{JobId, MigrationJob};
    use crate::domain::entities::migration_plan::PlanBlocker;
    use crate::domain::entities::scan_snapshot::ScanSnapshot;
    use crate::domain::errors::{FreshnessBlocker, JobError};

    fn source() -> Device {
        Device {
            id: DeviceId::new("local").expect("id"),
            name: "OLD".to_owned(),
            role: DeviceRole::Source,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn destination() -> Device {
        Device {
            id: DeviceId::new("new-pc").expect("id"),
            role: DeviceRole::Destination,
            ..source()
        }
    }

    fn editor_id() -> ItemId {
        ItemId::new("app:Editor").expect("id")
    }

    /// What the strategy registry would offer for the editor (fixture until item 7).
    fn offered() -> Vec<MigrationItem> {
        vec![
            MigrationItem::new(
                "app:Editor",
                "Editor",
                SupportLevel::Full,
                vec![MigrationMethod::FileBased],
                Some(MigrationMethod::FileBased),
                "",
            )
            .expect("valid"),
        ]
    }

    fn copy_editor() -> Vec<Selection> {
        vec![Selection {
            id: editor_id(),
            choice: Some(MethodChoice::Migrate(MigrationMethod::FileBased)),
        }]
    }

    fn plan() -> MigrationPlan {
        plan_migration(source(), destination(), &offered(), &copy_editor()).expect("offered")
    }

    fn rescan(adapter: &Tracked, previous: &ScanSnapshot) -> ScanSnapshot {
        scan_snapshot(adapter, source().id, Some(previous))
    }

    fn job(snapshot: &ScanSnapshot) -> Result<MigrationJob, JobError> {
        MigrationJob::new(JobId::new("MX-1").expect("id"), plan(), snapshot)
    }

    #[test]
    fn selected_items_take_the_chosen_methods() {
        let plan = plan();
        assert_eq!(plan.items.len(), 1);
        assert_eq!(
            plan.items[0].choice(),
            Some(MethodChoice::Migrate(MigrationMethod::FileBased))
        );
        assert_eq!((plan.source, plan.destination), (source(), destination()));
    }

    #[test]
    fn items_follow_the_selection_order() {
        let mut offered = offered();
        offered.push(
            MigrationItem::new(
                "app:Viewer",
                "Viewer",
                SupportLevel::Full,
                vec![MigrationMethod::FileBased],
                None,
                "",
            )
            .expect("valid"),
        );
        let viewer = ItemId::new("app:Viewer").expect("id");
        let selection = [viewer.clone(), editor_id()].map(|id| Selection { id, choice: None });
        let plan = plan_migration(source(), destination(), &offered, &selection).expect("ok");
        let ids: Vec<_> = plan.items.iter().map(|item| item.id().clone()).collect();
        assert_eq!(ids, [viewer, editor_id()]);
    }

    #[test]
    fn no_method_is_chosen_for_the_user() {
        let unchosen = [Selection {
            id: editor_id(),
            choice: None,
        }];
        let plan = plan_migration(source(), destination(), &offered(), &unchosen).expect("ok");
        // The recommended method is not applied.
        assert_eq!(plan.items[0].choice(), None);
        // Nor is the choice to include secrets made for the user.
        assert!(!plan.include_secrets);
    }

    #[test]
    fn selections_must_be_offered_and_choices_valid() {
        let unknown = [Selection {
            id: ItemId::new("app:Other").expect("id"),
            choice: None,
        }];
        assert_eq!(
            plan_migration(source(), destination(), &offered(), &unknown),
            Err(PlanningError::NotOffered(
                ItemId::new("app:Other").expect("id")
            ))
        );
        let manual = [Selection {
            id: editor_id(),
            choice: Some(MethodChoice::Migrate(MigrationMethod::Manual)),
        }];
        assert_eq!(
            plan_migration(source(), destination(), &offered(), &manual),
            Err(PlanningError::Choice(
                editor_id(),
                MigrationItemError::MethodNotAvailable(MigrationMethod::Manual)
            ))
        );
    }

    #[test]
    fn a_current_snapshot_lets_the_job_be_created() {
        let adapter = Tracked::new(device());
        let snapshot = scan_snapshot(&adapter, source().id, None);
        assert_eq!(candidates(&snapshot).items[0].id, editor_id());
        assert!(job(&snapshot).is_ok());
    }

    /// The editor's entry becomes unreadable, so it is carried over unverified.
    fn unverified(adapter: &Tracked) -> ScanSnapshot {
        let first = scan_snapshot(adapter, source().id, None);
        adapter.with(|d| {
            d.apps = Vec::new();
            d.apps_unreadable = vec!["an entry".to_owned()];
            // No fingerprint: the area is rescanned, but no change is detected, so
            // nothing is marked stale.
            d.apps_fingerprint = None;
        });
        rescan(adapter, &first)
    }

    #[test]
    fn approval_before_revalidation_is_dropped() {
        let adapter = Tracked::new(device());
        let mut snapshot = unverified(&adapter);
        snapshot.approve(&editor_id()).expect("unverified");
        let revalidated = rescan(&adapter, &snapshot);
        assert_eq!(
            job(&revalidated),
            Err(JobError::PlanNotReady(vec![PlanBlocker::Freshness(
                editor_id(),
                FreshnessBlocker::NeedsApproval
            )]))
        );
    }

    #[test]
    fn approval_on_the_revalidated_snapshot_lets_the_job_be_created() {
        let adapter = Tracked::new(device());
        let snapshot = unverified(&adapter);
        let mut revalidated = rescan(&adapter, &snapshot);
        revalidated.approve(&editor_id()).expect("unverified");
        assert!(job(&revalidated).is_ok());
    }

    #[test]
    fn a_detected_change_is_resolved_by_the_rescan() {
        // The rescan fails: the editor stays stale.
        let adapter = Tracked::new(device());
        let snapshot = scan_snapshot(&adapter, source().id, None);
        adapter.with(|d| {
            d.apps_fingerprint = Some(Ok(b"apps-2".to_vec()));
            d.apps_fail = true;
        });
        assert_eq!(
            plan().blockers(&rescan(&adapter, &snapshot)),
            [PlanBlocker::Freshness(editor_id(), FreshnessBlocker::Stale)]
        );

        // The editor was removed.
        let adapter = Tracked::new(device());
        let snapshot = scan_snapshot(&adapter, source().id, None);
        adapter.with(|d| {
            d.apps_fingerprint = Some(Ok(b"apps-2".to_vec()));
            d.apps = Vec::new();
        });
        assert_eq!(
            plan().blockers(&rescan(&adapter, &snapshot)),
            [PlanBlocker::NotInSnapshot(editor_id())]
        );

        // The editor is still there.
        let adapter = Tracked::new(device());
        let snapshot = scan_snapshot(&adapter, source().id, None);
        adapter.with(|d| {
            d.apps_fingerprint = Some(Ok(b"apps-2".to_vec()));
            d.apps = vec![app("Editor")];
        });
        assert_eq!(plan().blockers(&rescan(&adapter, &snapshot)), []);
    }
}
