//! Writing a report to a file (the Reports page's Generate button; item 16). The three
//! bodies are `csv`, `html` and `json`; this module picks one and writes it whole, so a
//! half-written export never appears (`infrastructure::persistence::write_atomic`).

use std::io;
use std::path::Path;

use crate::domain::entities::migration_report::MigrationReport;
use crate::infrastructure::persistence::write_atomic;

use super::csv::items_csv;
use super::html::report_html;
use super::json::report_json;

/// The export formats this build writes. PDF is not one: `Q-005` leaves it out of
/// Phase 1, so the page keeps that choice visibly unsupported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportFormat {
    Html,
    Json,
    Csv,
}

impl ReportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Json => "json",
            Self::Csv => "csv",
        }
    }

    /// The file name for this report: `MigrateX-MX-1-report.csv`. A job id holds any
    /// non-blank text, so every character but letters, digits, `-` and `_` becomes `-`:
    /// an id can never add a path separator or traverse out of the folder.
    pub fn file_name(self, report: &MigrationReport) -> String {
        let job: String = report
            .job
            .as_str()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        format!("MigrateX-{job}-report.{}", self.extension())
    }
}

/// Writes `report` to `path` as `format`, replacing any file there in one step. CSV gets
/// a UTF-8 BOM so Excel opens it as UTF-8 and Thai names are not garbled (Microsoft
/// Support, "Opening CSV UTF-8 files correctly in Excel"); HTML and JSON are written as
/// they are.
pub fn write_report(report: &MigrationReport, format: ReportFormat, path: &Path) -> io::Result<()> {
    let bytes = match format {
        ReportFormat::Html => report_html(report).into_bytes(),
        ReportFormat::Json => report_json(report).into_bytes(),
        ReportFormat::Csv => {
            let mut bytes = b"\xEF\xBB\xBF".to_vec();
            bytes.extend_from_slice(items_csv(report).as_bytes());
            bytes
        }
    };
    write_atomic(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::migration_job::JobId;
    use crate::reporting::csv::tests::report;

    #[test]
    fn each_format_writes_its_body_to_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        let report = report();
        for format in [ReportFormat::Html, ReportFormat::Json, ReportFormat::Csv] {
            let path = dir.path().join(format.file_name(&report));
            write_report(&report, format, &path).expect("written");
            let bytes = std::fs::read(&path).expect("read");
            match format {
                ReportFormat::Html => {
                    assert!(bytes.starts_with(b"<!DOCTYPE html>\n"));
                    assert_eq!(bytes, report_html(&report).into_bytes());
                }
                ReportFormat::Json => {
                    assert_eq!(bytes, report_json(&report).into_bytes());
                }
                ReportFormat::Csv => {
                    assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
                    assert_eq!(
                        &bytes[3..],
                        items_csv(&report).as_bytes(),
                        "BOM, then the CSV"
                    );
                }
            }
        }
        // One file per format, and no staging file left behind.
        assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 3);
    }

    #[test]
    fn an_unusual_job_id_stays_one_file_name() {
        let mut report = report();
        report.job = JobId::new("../evil\\name:1").expect("id");
        for format in [ReportFormat::Html, ReportFormat::Json, ReportFormat::Csv] {
            let name = format.file_name(&report);
            assert!(!name.contains('/'), "{name}");
            assert!(!name.contains('\\'), "{name}");
            assert!(!name.contains(':'), "{name}");
            assert_eq!(
                name,
                format!("MigrateX----evil-name-1-report.{}", format.extension()),
                "one dash per replaced character"
            );
        }
    }

    #[test]
    fn a_failed_write_leaves_no_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("missing-folder").join("report.json");
        assert!(write_report(&report(), ReportFormat::Json, &path).is_err());
        assert!(!path.exists());
    }
}
