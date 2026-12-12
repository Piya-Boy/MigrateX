//! The Reports page's JSON export: the whole report as one JSON object, mirroring the
//! HTML export's sections (`SPEC.md` §15).
//!
//! Item names come from the source device and are untrusted. `serde_json` escapes
//! strings itself, so no value can break out of its field; the JSON is written from
//! domain data that carries no secrets, and the report holds no variable values, so
//! neither does the export (`SECURITY.md` §15). Times are UTC, as ISO 8601.

use serde_json::json;

use super::labels::{
    announcement_notice, choice_label, dependency_decision_label, dependency_status_label,
    job_state_label, restore_label, status_label, transfer_method_label, transfer_state_label, utc,
    verification_label,
};
use crate::domain::entities::migration_report::MigrationReport;

/// The whole report as one JSON value, pretty-printed.
pub fn report_json(report: &MigrationReport) -> String {
    let counts = report.counts();
    let items: Vec<_> = report
        .items
        .iter()
        .map(|item| {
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
            json!({
                "name": item.name,
                "id": item.id.as_str(),
                "method": item.choice.map(choice_label),
                "status": status_label(report.reported_outcome(item)),
                "verification": verification,
                "restore": restore,
            })
        })
        .collect();
    let unsupported: Vec<_> = report
        .unsupported
        .iter()
        .map(|item| {
            json!({
                "name": item.name,
                "id": item.id.as_str(),
                "status": status_label(item.outcome),
            })
        })
        .collect();
    let dependencies: Vec<_> = report
        .dependencies
        .iter()
        .map(|d| {
            json!({
                "name": d.name,
                "id": d.id,
                "status": dependency_status_label(d.status),
                "decision": dependency_decision_label(d.decision),
            })
        })
        .collect();

    let mut notices: Vec<String> = Vec::new();
    if let Some(restore) = &report.restore {
        notices.extend(announcement_notice(&restore.announcement));
        notices.extend(
            restore
                .not_installed
                .iter()
                .map(|d| format!("Dependency not installed: {d}.")),
        );
    }

    let value = json!({
        "job": report.job.as_str(),
        "state": job_state_label(report.summary()),
        "source": device(&report.source.name, report.source.id.as_str()),
        "destination": device(&report.destination.name, report.destination.id.as_str()),
        "started_at": utc(report.started_at),
        "ended_at": utc(report.ended_at),
        "duration_seconds": report.duration().map(|d| d.as_secs()),
        "transfer": report.transfer.as_ref().map(|t| {
            json!({
                "method": transfer_method_label(t.method),
                "state": transfer_state_label(t.state),
                "transferred_bytes": t.transferred_bytes,
                "total_bytes": t.total_bytes,
            })
        }),
        "counts": {
            "completed": counts.completed,
            "with_warnings": counts.with_warnings,
            "failed": counts.failed,
            "skipped": counts.skipped,
            "unsupported": counts.unsupported,
            "not_finished": counts.not_finished,
        },
        "items": items,
        "unsupported": unsupported,
        "dependencies": dependencies,
        "notices": (!notices.is_empty()).then_some(notices),
    });
    serde_json::to_string_pretty(&value).expect("the report is representable")
}

fn device(name: &str, id: &str) -> String {
    format!("{name} ({id})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reporting::csv::tests::report;

    #[test]
    fn the_json_holds_every_section() {
        let report = report();
        let value: serde_json::Value =
            serde_json::from_str(&report_json(&report)).expect("valid JSON");
        assert_eq!(value["job"], "MX-1");
        assert_eq!(value["state"], "Completed with Warnings");
        assert_eq!(value["source"], "old (old)");
        assert_eq!(value["destination"], "new (new)");
        assert_eq!(value["started_at"], "1970-01-01T00:00:00Z");
        assert_eq!(value["duration_seconds"], 0);
        assert_eq!(value["counts"]["completed"], 1);
        assert_eq!(value["counts"]["failed"], 1);
        assert_eq!(value["counts"]["unsupported"], 1);
        assert_eq!(
            value["items"][0],
            json!({
                "name": "=HYPERLINK(\"x\")",
                "id": "app:a",
                "method": "Export / import configuration",
                "status": "Completed",
                "verification": "Passed",
                "restore": "Written",
            })
        );
        assert_eq!(value["unsupported"][0]["name"], "-driver");
        assert_eq!(value["dependencies"][0]["decision"], "Install");
        assert_eq!(value["transfer"], serde_json::Value::Null);
        assert_eq!(value["notices"], serde_json::Value::Null);
    }

    #[test]
    fn untrusted_names_stay_strings() {
        let mut report = report();
        report.items[0].name = "<script>alert(1)</script>".to_owned();
        let json = report_json(&report);
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["items"][0]["name"], "<script>alert(1)</script>");
        // The name is one string value; it cannot inject structure.
        assert_eq!(value["items"].as_array().expect("items").len(), 3);
    }

    #[test]
    fn transfer_and_notices_are_shown_when_present() {
        use crate::domain::entities::migration_report::{ReportAnnouncement, ReportTransfer};
        use crate::domain::entities::transfer_session::{TransferMethod, TransferState};
        let mut report = report();
        report.transfer = Some(ReportTransfer {
            method: TransferMethod::Lan,
            state: TransferState::Verified,
            transferred_bytes: 10,
            total_bytes: 10,
        });
        let restore = report.restore.as_mut().expect("restore results");
        restore.announcement = ReportAnnouncement::Failed("timed out".to_owned());
        restore.not_installed = vec!["Runtime <9>".to_owned()];
        let value: serde_json::Value =
            serde_json::from_str(&report_json(&report)).expect("valid JSON");
        assert_eq!(value["transfer"]["method"], "LAN");
        assert_eq!(value["transfer"]["transferred_bytes"], 10);
        let notices = value["notices"].as_array().expect("notices");
        assert_eq!(
            notices.len(),
            2,
            "{}",
            serde_json::to_string_pretty(&value).expect("valid JSON")
        );
        assert!(notices[0].as_str().expect("string").contains("timed out"));
        assert_eq!(notices[1], "Dependency not installed: Runtime <9>.");
    }

    #[test]
    fn a_job_that_did_not_run_has_no_times() {
        let mut report = report();
        report.started_at = None;
        report.ended_at = None;
        let value: serde_json::Value =
            serde_json::from_str(&report_json(&report)).expect("valid JSON");
        assert_eq!(value["started_at"], serde_json::Value::Null);
        assert_eq!(value["ended_at"], serde_json::Value::Null);
        assert_eq!(value["duration_seconds"], serde_json::Value::Null);
    }
}
