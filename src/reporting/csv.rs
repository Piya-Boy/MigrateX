//! The Reports page's "CSV (items only)" export: one row per item with its method,
//! status, verification and restore result.
//!
//! Item names come from the source device and are untrusted. Every field is quoted,
//! with embedded quotes doubled (RFC 4180), and a field that a spreadsheet could read
//! as a formula is prefixed with `'` (OWASP, CSV Injection). Lines end in CRLF. The
//! report holds no variable values, so neither does the export (`SECURITY.md` §15).

use super::labels::{choice_label, restore_label, status_label, verification_label};
use crate::domain::entities::migration_report::MigrationReport;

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

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::domain::entities::device::{
        ConnectionStatus, Device, DeviceId, DeviceRole, TrustState,
    };
    use crate::domain::entities::migration_candidate::snapshot_of_apps;
    use crate::domain::entities::migration_item::{MethodChoice, MigrationMethod};
    use crate::domain::entities::migration_item::{MigrationItem, SupportLevel};
    use crate::domain::entities::migration_job::{JobId, MigrationJob};
    use crate::domain::entities::migration_plan::MigrationPlan;
    use crate::domain::entities::migration_report::RestoreResult;
    use crate::domain::entities::migration_report::{ReportAnnouncement, ReportRestore};
    use crate::domain::value_objects::check_results::ItemVerification;
    use crate::domain::value_objects::check_results::VerificationResult;
    use crate::domain::value_objects::completion_state::CompletionState;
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

    pub(in crate::reporting) fn report() -> MigrationReport {
        use crate::domain::entities::dependency::{Dependency, DependencyStatus};
        let export = MethodChoice::Migrate(MigrationMethod::ConfigurationExportImport);
        let id = |s: &str| crate::domain::entities::migration_item::ItemId::new(s).expect("id");
        let mut dep = Dependency::new(
            "rt",
            "Runtime",
            vec![id("app:a")],
            DependencyStatus::Missing,
            "",
        )
        .expect("valid dependency");
        dep.decide(crate::domain::entities::dependency::DependencyDecision::Install)
            .expect("decide");
        let plan = MigrationPlan {
            source: device("old", DeviceRole::Source),
            destination: device("new", DeviceRole::Destination),
            items: vec![
                item("a", "=HYPERLINK(\"x\")", export),
                item("b", "Notes, \"pro\"", export),
                item("c", "Skipped one", MethodChoice::Skip),
            ],
            dependencies: vec![dep],
            conflicts: vec![],
            include_secrets: false,
            backup: Default::default(),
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
