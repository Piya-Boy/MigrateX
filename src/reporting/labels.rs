//! Text for the report's values, shared by the export formats. Mockup wording where a
//! mockup has it; otherwise the names in `SPEC.md`.

use crate::domain::entities::dependency::{DependencyDecision, DependencyStatus};
use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};
use crate::domain::entities::migration_report::{ReportAnnouncement, RestoreResult};
use crate::domain::entities::transfer_session::{TransferMethod, TransferState};
use crate::domain::value_objects::check_results::ItemVerification;
use crate::domain::value_objects::completion_state::CompletionState;
use crate::domain::value_objects::job_state::JobState;
use std::time::{SystemTime, UNIX_EPOCH};

/// Mockup labels (`Reports.dc.html`) where the mockup has one, otherwise the method's
/// name in `SPEC.md` §7.
pub(super) fn method_label(method: MigrationMethod) -> &'static str {
    match method {
        MigrationMethod::FileBased => "Copy files",
        MigrationMethod::ConfigurationExportImport => "Export / import configuration",
        MigrationMethod::ApplicationSpecific => "Dump & restore data",
        MigrationMethod::PackageBased => "Package-based migration",
        MigrationMethod::ReinstallWithConfiguration => "Reinstall + restore settings",
        MigrationMethod::DependencyReconstruction => "Dependency reconstruction",
        MigrationMethod::PluginProvided => "Plugin-provided migration",
        MigrationMethod::Manual => "Guided manual install",
    }
}

pub(super) fn choice_label(choice: MethodChoice) -> &'static str {
    match choice {
        MethodChoice::Migrate(method) => method_label(method),
        MethodChoice::Skip => "Skip this item",
    }
}

/// The completion states of `SPEC.md` §18; no outcome means the job ended first.
pub(super) fn status_label(outcome: Option<CompletionState>) -> &'static str {
    match outcome {
        Some(CompletionState::Completed) => "Completed",
        Some(CompletionState::CompletedWithWarnings) => "Completed with Warnings",
        Some(CompletionState::Failed) => "Failed",
        Some(CompletionState::Skipped) => "Skipped",
        Some(CompletionState::Unsupported) => "Unsupported",
        Some(CompletionState::Cancelled) => "Cancelled",
        None => "Not finished",
    }
}

pub(super) fn verification_label(status: ItemVerification) -> &'static str {
    match status {
        ItemVerification::Passed => "Passed",
        ItemVerification::PassedWithWarnings => "Passed with warnings",
        ItemVerification::Failed => "Failed",
        ItemVerification::Skipped => "Skipped",
        ItemVerification::Unverified => "Unverified",
    }
}

pub(super) fn restore_label(result: &RestoreResult) -> String {
    match result {
        RestoreResult::SkippedByUser => "Skipped by user".to_owned(),
        RestoreResult::Written => "Written".to_owned(),
        RestoreResult::AlreadyPresent => "Already present".to_owned(),
        RestoreResult::KeptDestination => "Kept the destination's value".to_owned(),
        RestoreResult::DestinationDiffers => "Destination value differs".to_owned(),
        RestoreResult::NotText => "Not a text value".to_owned(),
        RestoreResult::ReadFailed(message) => format!("Read failed: {message}"),
        RestoreResult::WriteFailed(message) => format!("Write failed: {message}"),
        RestoreResult::Waiting(method) => format!("Waiting: {}", method_label(*method)),
        RestoreResult::AlreadyRestored => "Restored before the interruption".to_owned(),
        RestoreResult::Redirected(names) => format!(
            "Not written: Git reads its settings elsewhere ({})",
            names.join(", ")
        ),
        RestoreResult::Files {
            written,
            unchanged,
            failed,
            not_read,
        } => [
            ("Written", written),
            ("Already present", unchanged),
            ("Not written", failed),
            ("Not read by Git", not_read),
        ]
        .into_iter()
        .filter(|(_, paths)| !paths.is_empty())
        .map(|(what, paths)| format!("{what}: {}", paths.join(", ")))
        .collect::<Vec<_>>()
        .join("; "),
    }
}

/// A job's headline state (`SPEC.md` §18 names, and the job states before an end).
pub(super) fn job_state_label(state: JobState) -> &'static str {
    match state {
        JobState::Pending => "Queued",
        JobState::Preparing => "Preparing",
        JobState::Running => "Running",
        JobState::Paused => "Paused",
        JobState::Completed => "Completed",
        JobState::CompletedWithWarnings => "Completed with Warnings",
        JobState::Failed => "Failed",
        JobState::Cancelled => "Cancelled",
    }
}

/// The Transfer Configuration mockup's method card titles (`TransferCfg.dc.html`),
/// except that "Cloud (optional)" drops its "(optional)": a report names the method
/// that was used.
pub(super) fn transfer_method_label(method: TransferMethod) -> &'static str {
    match method {
        TransferMethod::RemovableStorage => "External SSD / USB",
        TransferMethod::Lan => "LAN",
        TransferMethod::WiFi => "Wi-Fi",
        TransferMethod::DirectPcToPc => "Direct PC-to-PC",
        TransferMethod::NetworkShare => "Network Drive / NAS",
        TransferMethod::Cloud => "Cloud",
    }
}

pub(super) fn transfer_state_label(state: TransferState) -> &'static str {
    match state {
        TransferState::InProgress => "In progress",
        TransferState::Paused => "Paused",
        TransferState::Interrupted => "Interrupted",
        TransferState::Transferred => "Transferred, not yet checked",
        TransferState::Verified => "Transferred and checked",
        TransferState::Failed => "Failed the integrity check",
    }
}

pub(super) fn dependency_status_label(status: DependencyStatus) -> &'static str {
    match status {
        DependencyStatus::Present => "Present",
        DependencyStatus::Missing => "Missing",
        DependencyStatus::Outdated => "Outdated",
    }
}

pub(super) fn dependency_decision_label(decision: Option<DependencyDecision>) -> &'static str {
    match decision {
        Some(DependencyDecision::Install) => "Install",
        Some(DependencyDecision::Skip) => "Skip",
        None => "No decision",
    }
}

/// `None` when nothing needs saying.
pub(super) fn announcement_notice(announcement: &ReportAnnouncement) -> Option<String> {
    match announcement {
        ReportAnnouncement::NotNeeded | ReportAnnouncement::Sent => None,
        ReportAnnouncement::Failed(message) => Some(format!(
            "Running programs were not told about the restored values ({message}). Sign \
             out and back in so that programs see them."
        )),
    }
}

/// `at` as `YYYY-MM-DDTHH:MM:SSZ` (UTC). `None` when it never happened or predates
/// 1970. The date is Howard Hinnant's `civil_from_days`
/// (howardhinnant.github.io/date_algorithms.html), for days since 1970-01-01.
pub(super) fn utc(at: Option<SystemTime>) -> Option<String> {
    let secs = at?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_is_named() {
        use MigrationMethod::*;
        let methods = [
            (FileBased, "Copy files"),
            (ConfigurationExportImport, "Export / import configuration"),
            (ApplicationSpecific, "Dump & restore data"),
            (PackageBased, "Package-based migration"),
            (ReinstallWithConfiguration, "Reinstall + restore settings"),
            (DependencyReconstruction, "Dependency reconstruction"),
            (PluginProvided, "Plugin-provided migration"),
            (Manual, "Guided manual install"),
        ];
        for (method, label) in methods {
            assert_eq!(method_label(method), label);
        }
        let states = [
            (Some(CompletionState::Completed), "Completed"),
            (
                Some(CompletionState::CompletedWithWarnings),
                "Completed with Warnings",
            ),
            (Some(CompletionState::Failed), "Failed"),
            (Some(CompletionState::Skipped), "Skipped"),
            (Some(CompletionState::Unsupported), "Unsupported"),
            (Some(CompletionState::Cancelled), "Cancelled"),
            (None, "Not finished"),
        ];
        for (state, label) in states {
            assert_eq!(status_label(state), label);
        }
        let checks = [
            (ItemVerification::Passed, "Passed"),
            (ItemVerification::PassedWithWarnings, "Passed with warnings"),
            (ItemVerification::Failed, "Failed"),
            (ItemVerification::Skipped, "Skipped"),
            (ItemVerification::Unverified, "Unverified"),
        ];
        for (check, label) in checks {
            assert_eq!(verification_label(check), label);
        }
        let results = [
            (RestoreResult::SkippedByUser, "Skipped by user"),
            (RestoreResult::Written, "Written"),
            (RestoreResult::AlreadyPresent, "Already present"),
            (
                RestoreResult::KeptDestination,
                "Kept the destination's value",
            ),
            (
                RestoreResult::DestinationDiffers,
                "Destination value differs",
            ),
            (RestoreResult::NotText, "Not a text value"),
            (
                RestoreResult::Redirected(vec!["HOME".to_owned()]),
                "Not written: Git reads its settings elsewhere (HOME)",
            ),
            (
                RestoreResult::Files {
                    written: vec!["a".to_owned(), "b".to_owned()],
                    unchanged: Vec::new(),
                    failed: vec!["c".to_owned()],
                    not_read: vec!["d".to_owned()],
                },
                "Written: a, b; Not written: c; Not read by Git: d",
            ),
            (RestoreResult::ReadFailed("r".to_owned()), "Read failed: r"),
            (
                RestoreResult::WriteFailed("w".to_owned()),
                "Write failed: w",
            ),
            (
                RestoreResult::Waiting(Manual),
                "Waiting: Guided manual install",
            ),
        ];
        for (result, label) in results {
            assert_eq!(restore_label(&result), label);
        }
    }

    #[test]
    fn the_other_labels_are_named() {
        use JobState::*;
        for (state, label) in [
            (Pending, "Queued"),
            (Preparing, "Preparing"),
            (Running, "Running"),
            (Paused, "Paused"),
            (Completed, "Completed"),
            (CompletedWithWarnings, "Completed with Warnings"),
            (Failed, "Failed"),
            (Cancelled, "Cancelled"),
        ] {
            assert_eq!(job_state_label(state), label);
        }
        for (method, label) in [
            (TransferMethod::RemovableStorage, "External SSD / USB"),
            (TransferMethod::Lan, "LAN"),
            (TransferMethod::WiFi, "Wi-Fi"),
            (TransferMethod::DirectPcToPc, "Direct PC-to-PC"),
            (TransferMethod::NetworkShare, "Network Drive / NAS"),
            (TransferMethod::Cloud, "Cloud"),
        ] {
            assert_eq!(transfer_method_label(method), label);
        }
        for (state, label) in [
            (TransferState::InProgress, "In progress"),
            (TransferState::Paused, "Paused"),
            (TransferState::Interrupted, "Interrupted"),
            (TransferState::Transferred, "Transferred, not yet checked"),
            (TransferState::Verified, "Transferred and checked"),
            (TransferState::Failed, "Failed the integrity check"),
        ] {
            assert_eq!(transfer_state_label(state), label);
        }
        for (status, label) in [
            (DependencyStatus::Present, "Present"),
            (DependencyStatus::Missing, "Missing"),
            (DependencyStatus::Outdated, "Outdated"),
        ] {
            assert_eq!(dependency_status_label(status), label);
        }
        for (decision, label) in [
            (Some(DependencyDecision::Install), "Install"),
            (Some(DependencyDecision::Skip), "Skip"),
            (None, "No decision"),
        ] {
            assert_eq!(dependency_decision_label(decision), label);
        }
        assert_eq!(announcement_notice(&ReportAnnouncement::Sent), None);
        assert_eq!(announcement_notice(&ReportAnnouncement::NotNeeded), None);
        let notice = announcement_notice(&ReportAnnouncement::Failed("timed out".to_owned()))
            .expect("a notice");
        assert!(
            notice.contains("timed out") && notice.contains("Sign out"),
            "{notice}"
        );
    }

    #[test]
    fn times_are_utc_iso_8601() {
        use std::time::Duration;
        let at = |secs| Some(UNIX_EPOCH + Duration::from_secs(secs));
        for (secs, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_868_799, "2000-02-29T23:59:59Z"),
            (951_868_800, "2000-03-01T00:00:00Z"),
            (946_684_799, "1999-12-31T23:59:59Z"),
            (1_709_164_800, "2024-02-29T00:00:00Z"),
            (1_796_721_185, "2026-12-08T09:13:05Z"),
            (4_107_585_600, "2100-03-01T12:00:00Z"),
        ] {
            assert_eq!(utc(at(secs)).as_deref(), Some(text), "{secs}");
        }
        assert_eq!(utc(None), None);
        assert_eq!(utc(Some(UNIX_EPOCH - Duration::from_secs(1))), None);
    }
}
