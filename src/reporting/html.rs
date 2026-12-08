//! The Reports page's HTML export: one self-contained page with the summary, the
//! devices, the times, the transfer, the items, the unsupported items, the dependencies
//! and the notices (`SPEC.md` §15).
//!
//! Names come from the source device and are untrusted: every piece of text is
//! escaped (`& < > " '`). The page loads nothing and runs nothing: its Content
//! Security Policy is `default-src 'none'`, so it has no style sheet either; tables use
//! the `border` attribute. Times are UTC, as ISO 8601. The
//! report holds no variable values, so neither does the page (`SECURITY.md` §15).

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::labels::{
    announcement_notice, choice_label, dependency_decision_label, dependency_status_label,
    job_state_label, restore_label, status_label, transfer_method_label, transfer_state_label,
    verification_label,
};
use crate::domain::entities::migration_report::MigrationReport;

/// The whole report as one HTML page.
pub fn report_html(report: &MigrationReport) -> String {
    let mut out = String::new();
    let job = escape(report.job.as_str());
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'\">\n\
         <title>MigrateX report {job}</title>\n</head>\n<body>\n\
         <h1>Migration report {job}</h1>\n<p><strong>{}</strong></p>\n",
        escape(job_state_label(report.summary()))
    );

    out.push_str("<dl>\n");
    definition(
        &mut out,
        "Source",
        &device(&report.source.name, report.source.id.as_str()),
    );
    definition(
        &mut out,
        "Destination",
        &device(&report.destination.name, report.destination.id.as_str()),
    );
    definition(&mut out, "Started", &time(report.started_at));
    definition(&mut out, "Ended", &time(report.ended_at));
    definition(
        &mut out,
        "Duration",
        &report
            .duration()
            .map(duration)
            .unwrap_or_else(|| "—".to_owned()),
    );
    if let Some(transfer) = &report.transfer {
        definition(
            &mut out,
            "Transfer",
            &format!(
                "{}, {}, {} of {} bytes",
                transfer_method_label(transfer.method),
                transfer_state_label(transfer.state),
                transfer.transferred_bytes,
                transfer.total_bytes
            ),
        );
    }
    out.push_str("</dl>\n");

    let counts = report.counts();
    out.push_str("<h2>Summary</h2>\n");
    table(
        &mut out,
        &[
            "Completed",
            "With warnings",
            "Failed",
            "Skipped",
            "Unsupported",
            "Not finished",
        ],
        &[[
            counts.completed,
            counts.with_warnings,
            counts.failed,
            counts.skipped,
            counts.unsupported,
            counts.not_finished,
        ]
        .map(|n| n.to_string())],
    );

    out.push_str("<h2>Items</h2>\n");
    let rows: Vec<[String; 6]> = report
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
            [
                item.name.clone(),
                item.id.as_str().to_owned(),
                item.choice.map(choice_label).unwrap_or_default().to_owned(),
                status_label(report.reported_outcome(item)).to_owned(),
                verification.unwrap_or_default().to_owned(),
                restore.unwrap_or_default(),
            ]
        })
        .collect();
    table(
        &mut out,
        &["Item", "ID", "Method", "Status", "Verification", "Restore"],
        &rows,
    );

    if !report.unsupported.is_empty() {
        out.push_str("<h2>Unsupported items</h2>\n");
        let rows: Vec<[String; 2]> = report
            .unsupported
            .iter()
            .map(|i| [i.name.clone(), i.id.as_str().to_owned()])
            .collect();
        table(&mut out, &["Item", "ID"], &rows);
    }

    if !report.dependencies.is_empty() {
        out.push_str("<h2>Dependencies</h2>\n");
        let rows: Vec<[String; 3]> = report
            .dependencies
            .iter()
            .map(|d| {
                [
                    d.name.clone(),
                    dependency_status_label(d.status).to_owned(),
                    dependency_decision_label(d.decision).to_owned(),
                ]
            })
            .collect();
        table(&mut out, &["Dependency", "Status", "Decision"], &rows);
    }

    let mut notices = Vec::new();
    if let Some(restore) = &report.restore {
        notices.extend(announcement_notice(&restore.announcement));
        notices.extend(
            restore
                .not_installed
                .iter()
                .map(|d| format!("Dependency not installed: {d}.")),
        );
    }
    if !notices.is_empty() {
        out.push_str("<h2>Notices</h2>\n<ul>\n");
        for notice in &notices {
            let _ = writeln!(out, "<li>{}</li>", escape(notice));
        }
        out.push_str("</ul>\n");
    }

    out.push_str("</body>\n</html>\n");
    out
}

/// Text made safe for HTML content and attribute values.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn definition(out: &mut String, term: &str, value: &str) {
    let _ = writeln!(out, "<dt>{}</dt><dd>{}</dd>", escape(term), escape(value));
}

fn table<const N: usize>(out: &mut String, header: &[&str; N], rows: &[[String; N]]) {
    out.push_str("<table border=\"1\">\n<tr>");
    for h in header {
        let _ = write!(out, "<th>{}</th>", escape(h));
    }
    out.push_str("</tr>\n");
    for row in rows {
        out.push_str("<tr>");
        for cell in row {
            let _ = write!(out, "<td>{}</td>", escape(cell));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
}

fn device(name: &str, id: &str) -> String {
    format!("{name} ({id})")
}

fn time(at: Option<SystemTime>) -> String {
    at.and_then(utc).unwrap_or_else(|| "—".to_owned())
}

/// `at` as `YYYY-MM-DDTHH:MM:SSZ`. `None` before 1970. The date is Howard Hinnant's
/// `civil_from_days` (howardhinnant.github.io/date_algorithms.html), for days since
/// 1970-01-01.
fn utc(at: SystemTime) -> Option<String> {
    let secs = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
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

fn duration(d: Duration) -> String {
    let secs = d.as_secs();
    format!("{} min {} s", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reporting::csv::tests::report;

    #[test]
    fn dates_are_utc_iso_8601() {
        for (secs, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_868_799, "2000-02-29T23:59:59Z"),
            (951_868_800, "2000-03-01T00:00:00Z"),
            (946_684_799, "1999-12-31T23:59:59Z"),
            (1_709_164_800, "2024-02-29T00:00:00Z"),
            (1_796_721_185, "2026-12-08T09:13:05Z"),
            (4_107_585_600, "2100-03-01T12:00:00Z"),
        ] {
            assert_eq!(
                utc(UNIX_EPOCH + Duration::from_secs(secs)).as_deref(),
                Some(text),
                "{secs}"
            );
        }
        assert_eq!(utc(UNIX_EPOCH - Duration::from_secs(1)), None);
        assert_eq!(time(None), "—");
        assert_eq!(duration(Duration::from_secs(3_725)), "62 min 5 s");
    }

    #[test]
    fn every_special_character_is_escaped() {
        assert_eq!(
            escape(r#"<a href="x">Tom & Jerry's</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&#39;s&lt;/a&gt;"
        );
        assert_eq!(escape("ภาษาไทย"), "ภาษาไทย");
    }

    #[test]
    fn untrusted_names_never_become_markup() {
        let mut report = report();
        report.items[0].name = "<script>alert(1)</script>".to_owned();
        report.source.name = "<img src=x onerror=alert(1)>".to_owned();
        let html = report_html(&report);
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("default-src 'none'"));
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
        let html = report_html(&report);
        for part in [
            "<dt>Transfer</dt><dd>LAN, Transferred and checked, 10 of 10 bytes</dd>",
            "<h2>Notices</h2>",
            "(timed out). Sign out and back in",
            "<li>Dependency not installed: Runtime &lt;9&gt;.</li>",
        ] {
            assert!(
                html.contains(part),
                "missing {part}
{html}"
            );
        }
    }

    #[test]
    fn the_page_holds_every_section() {
        let mut report = report();
        // The headline is the report's summary, not the job's own state.
        report.state = crate::domain::value_objects::job_state::JobState::Completed;
        let html = report_html(&report);
        for part in [
            "<title>MigrateX report MX-1</title>",
            "<strong>Completed with Warnings</strong>",
            "<dt>Source</dt><dd>old (old)</dd>",
            "<dt>Started</dt><dd>1970-01-01T00:00:00Z</dd>",
            "<dt>Duration</dt><dd>0 min 0 s</dd>",
            "<td>Notes, &quot;pro&quot;</td><td>app:b</td>",
            "<td>Write failed: the value is too large</td>",
            "<h2>Unsupported items</h2>",
            "<table border=\"1\">",
            "<td>-driver</td><td>app:driver</td>",
        ] {
            assert!(html.contains(part), "missing {part}\n{html}");
        }
        assert!(!html.contains("<h2>Notices</h2>"), "nothing to notice");
        assert!(!html.contains("<dt>Transfer</dt>"), "no transfer");
    }
}
