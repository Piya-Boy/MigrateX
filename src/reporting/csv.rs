//! The Reports page's "CSV (items only)" export: one row per item with its method,
//! status, verification and restore result.
//!
//! Item names come from the source device and are untrusted. Every field is quoted,
//! with embedded quotes doubled (RFC 4180), and a field that a spreadsheet could read
//! as a formula is prefixed with `'` (OWASP, CSV Injection). Lines end in CRLF. The
//! report holds no variable values, so neither does the export (`SECURITY.md` §15).

use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};
use crate::domain::entities::migration_report::{MigrationReport, RestoreResult};
use crate::domain::value_objects::check_results::ItemVerification;
use crate::domain::value_objects::completion_state::CompletionState;

const HEADER: [&str; 6] = ["Item", "ID", "Method", "Status", "Verification", "Restore"];

/// First characters that make a spreadsheet treat a cell as a formula, including the
/// full-width forms (OWASP, CSV Injection).
const FORMULA_STARTS: [char; 11] = [
    '=', '+', '-', '@', '\t', '\r', '\n', '\u{FF1D}', '\u{FF0B}', '\u{FF0D}', '\u{FF20}',
];

/// The report's items, then its unsupported items, as CSV. Statuses are the reported
/// outcomes, the ones the Results page shows.
pub fn items_csv(report: &MigrationReport) -> String {
    let mut out = String::new();
    push_row(&mut out, &HEADER.map(str::to_owned));
    for item in &report.items {
        let verification = report.verification.as_ref().and_then(|v| {
            v.items
                .iter()
                .find(|(id, _)| *id == item.id)
                .map(|(_, status)| verification_label(*status))
        });
        let restore = report.restore.as_ref().and_then(|r| {
            r.items
                .iter()
                .find(|(id, _)| *id == item.id)
                .map(|(_, result)| restore_label(result))
        });
        push_row(
            &mut out,
            &[
                item.name.clone(),
                item.id.as_str().to_owned(),
                item.choice.map(choice_label).unwrap_or_default().to_owned(),
                status_label(report.reported_outcome(item)).to_owned(),
                verification.unwrap_or_default().to_owned(),
                restore.unwrap_or_default(),
            ],
        );
    }
    for item in &report.unsupported {
        push_row(
            &mut out,
            &[
                item.name.clone(),
                item.id.as_str().to_owned(),
                String::new(),
                status_label(item.outcome).to_owned(),
                String::new(),
                String::new(),
            ],
        );
    }
    out
}

fn push_row(out: &mut String, fields: &[String]) {
    let row: Vec<String> = fields.iter().map(|f| field(f)).collect();
    out.push_str(&row.join(","));
    out.push_str("\r\n");
}

/// One quoted field. A leading formula character is neutralized with `'`; leading
/// spaces do not hide one.
fn field(text: &str) -> String {
    let starts_formula =
        text.starts_with(FORMULA_STARTS) || text.trim_start().starts_with(FORMULA_STARTS);
    let text = if starts_formula {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// Mockup labels (`Reports.dc.html`) where the mockup has one, otherwise the method's
/// name in `SPEC.md` §8.
fn method_label(method: MigrationMethod) -> &'static str {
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

fn choice_label(choice: MethodChoice) -> &'static str {
    match choice {
        MethodChoice::Migrate(method) => method_label(method),
        MethodChoice::Skip => "Skip this item",
    }
}

/// The completion states of `SPEC.md` §18; no outcome means the job ended first.
fn status_label(outcome: Option<CompletionState>) -> &'static str {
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

fn verification_label(status: ItemVerification) -> &'static str {
    match status {
        ItemVerification::Passed => "Passed",
        ItemVerification::PassedWithWarnings => "Passed with warnings",
        ItemVerification::Failed => "Failed",
        ItemVerification::Skipped => "Skipped",
        ItemVerification::Unverified => "Unverified",
    }
}

fn restore_label(result: &RestoreResult) -> String {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::{MigrationItem, SupportLevel};
    use crate::domain::entities::migration_job::{JobId, MigrationJob};
    use crate::domain::entities::migration_plan::MigrationPlan;
    use crate::domain::entities::migration_report::{ReportAnnouncement, ReportRestore};
    use crate::domain::value_objects::check_results::VerificationResult;
    use crate::domain::value_objects::job_state::JobState;
    use std::time::UNIX_EPOCH;

    fn device(id: &str, role: DeviceRole) -> Device {
        Device {
            id: DeviceId::new(id).expect("valid id"),
            name: id.to_owned(),
            role,
            status: ConnectionStatus::Online,
            trust: TrustState::Trusted,
        }
    }

    fn item(id: &str, name: &str, choice: MethodChoice) -> MigrationItem {
        let mut item = MigrationItem::new(
            format!("app:{id}"),
            name,
            SupportLevel::Full,
            vec![MigrationMethod::ConfigurationExportImport],
            None,
            "",
        )
        .expect("valid item");
        item.choose(choice).expect("offered");
        item
    }

    fn report() -> MigrationReport {
        let export = MethodChoice::Migrate(MigrationMethod::ConfigurationExportImport);
        let plan = MigrationPlan {
            source: device("old", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items: vec![
                item("a", "=HYPERLINK(\"x\")", export),
                item("b", "Notes, \"pro\"", export),
                item("c", "Skipped one", MethodChoice::Skip),
            ],
            dependencies: vec![],
            conflicts: vec![],
            include_secrets: false,
        };
        let mut job = MigrationJob::new(
            JobId::new("MX-1").expect("valid id"),
            plan,
            &snapshot_of_apps("old", &["a", "b", "c"]),
        )
        .expect("ready");
        job.advance(JobState::Preparing, UNIX_EPOCH)
            .expect("allowed");
        job.advance(JobState::Running, UNIX_EPOCH).expect("allowed");
        let id = |s: &str| crate::domain::entities::migration_item::ItemId::new(s).expect("id");
        job.record(&id("app:a"), CompletionState::Completed)
            .expect("running");
        job.record(&id("app:b"), CompletionState::Failed)
            .expect("running");
        job.record(&id("app:c"), CompletionState::Skipped)
            .expect("running");
        job.finish(UNIX_EPOCH).expect("all recorded");
        let driver = MigrationItem::new(
            "app:driver",
            "-driver",
            SupportLevel::Unsupported,
            vec![],
            None,
            "kernel driver",
        )
        .expect("valid item");
        let verification = VerificationResult {
            items: vec![
                (id("app:a"), ItemVerification::Passed),
                (id("app:b"), ItemVerification::Failed),
                (id("app:c"), ItemVerification::Skipped),
            ],
        };
        MigrationReport::new(&job, &[driver], None, Some(verification))
            .expect("valid")
            .with_restore(ReportRestore {
                items: vec![
                    (id("app:a"), RestoreResult::Written),
                    (
                        id("app:b"),
                        RestoreResult::WriteFailed("the value is too large".to_owned()),
                    ),
                    (id("app:c"), RestoreResult::SkippedByUser),
                ],
                not_installed: vec![],
                announcement: ReportAnnouncement::Sent,
            })
            .expect("planned")
    }

    #[test]
    fn items_are_exported_one_row_each() {
        let csv = items_csv(&report());
        let rows: Vec<&str> = csv.split_terminator("\r\n").collect();
        assert_eq!(
            rows,
            [
                r#""Item","ID","Method","Status","Verification","Restore""#,
                r#""'=HYPERLINK(""x"")","app:a","Export / import configuration","Completed","Passed","Written""#,
                r#""Notes, ""pro""","app:b","Export / import configuration","Failed","Failed","Write failed: the value is too large""#,
                r#""Skipped one","app:c","Skip this item","Skipped","Skipped","Skipped by user""#,
                r#""'-driver","app:driver","","Unsupported","","""#,
            ]
        );
        assert!(csv.ends_with("\r\n"));
        assert_eq!(csv.matches('\n').count(), csv.matches("\r\n").count());
    }

    #[test]
    fn a_field_never_starts_a_formula() {
        for danger in [
            "=1+1",
            "+1",
            "-1",
            "@SUM(A1)",
            "\tx",
            "\rx",
            "\nx",
            "\u{FF1D}1",
            "\u{FF0B}1",
            "\u{FF0D}1",
            "\u{FF20}x",
            "  =1",
        ] {
            let quoted = field(danger);
            assert!(quoted.starts_with("\"'"), "{danger:?} -> {quoted:?}");
        }
        assert_eq!(field("Visual Studio Code"), "\"Visual Studio Code\"");
        assert_eq!(field("a\"b"), "\"a\"\"b\"");
        assert_eq!(field(""), "\"\"");
    }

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
    fn a_report_without_checks_leaves_their_columns_empty() {
        let mut report = report();
        report.verification = None;
        report.restore = None;
        let csv = items_csv(&report);
        let first = csv.split("\r\n").nth(1).expect("first item");
        assert!(
            first.ends_with(r#""Completed with Warnings","","""#),
            "{first}"
        );
    }
}
