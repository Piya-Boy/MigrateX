//! Security audit log (`SECURITY.md` §15): one line per security event, kept apart from
//! ordinary diagnostics, and chained by SHA-256 so an edit can be detected.
//!
//! Line format, tab-separated, ASCII only:
//! `<seq>\t<unix-ms>\t<code>\t<subject>\t<detail>\t<sha256-hex>\n`. Each hash covers the
//! previous entry's hash and this line up to its last tab. The chain detects an edited,
//! inserted, deleted, or reordered entry. It does not detect lost entries at the end of
//! the log, or a whole log rewritten by someone who can write to it: the hash has no key.
//!
//! Events carry constant codes, ids and plugin versions only, so no secret can be
//! logged. A plugin's subject is `<id>:<version>`; plugin ids cannot hold `:`. A version
//! is untrusted text from the plugin's source: bounded in length (`MAX_VERSION_LEN`) so
//! its line always fits. Subjects are percent-encoded, so a tab or line break in an id
//! or version cannot forge an entry.

use std::fmt;
use std::io::{self, BufRead, Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::domain::entities::package_manifest::EntryPath;
use crate::domain::entities::plugin::{Plugin, PluginTrust};
use crate::domain::value_objects::check_results::ValidationVerdict;

/// The longest line the writer writes and the verifier reads, newline included.
pub const MAX_LINE_BYTES: usize = 4096;
const FIELDS: usize = 6;

/// A security event. Holds no passphrase, key, token, or payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityEvent {
    /// A package's validation result was recorded for a destination.
    PackageValidation {
        package: String,
        verdict: ValidationVerdict,
    },
    /// An encrypted entry failed to open: wrong passphrase, or the entry was changed.
    EntryOpenFailed { path: EntryPath },
    /// An entry's size or SHA-256 did not match the manifest.
    IntegrityFailed { path: EntryPath },
    /// A restore was rolled back (`SECURITY.md` §14). `job` is MigrateX's own job id.
    RestoreRolledBack { job: String, complete: bool },
    /// A job's restore was resumed from its recorded progress, after the checkpoint
    /// was validated (`SECURITY.md` §14). `job` is MigrateX's own job id; `items` is
    /// how many items restore skipped as already done.
    RestoreResumed { job: String, items: usize },
    /// A plugin was installed, updated, rolled back or removed (`SECURITY.md` §9.4).
    Plugin {
        action: PluginAction,
        id: String,
        version: String,
        trust: PluginTrust,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginAction {
    Installed,
    Updated,
    RolledBack,
    Removed,
}

impl SecurityEvent {
    /// The event for `action` on `plugin` as it is now.
    pub fn plugin(action: PluginAction, plugin: &Plugin) -> Self {
        Self::Plugin {
            action,
            id: plugin.id().to_owned(),
            version: plugin.version().to_owned(),
            trust: plugin.trust(),
        }
    }

    fn fields(&self) -> (&'static str, String, &'static str) {
        match self {
            Self::PackageValidation { package, verdict } => (
                "package-validation",
                package.clone(),
                match verdict {
                    ValidationVerdict::NotRun => "not-run",
                    ValidationVerdict::Passed => "passed",
                    ValidationVerdict::PassedWithWarnings => "passed-with-warnings",
                    ValidationVerdict::Failed => "failed",
                },
            ),
            Self::EntryOpenFailed { path } => ("entry-open-failed", path.as_str().to_owned(), "-"),
            Self::IntegrityFailed { path } => ("integrity-failed", path.as_str().to_owned(), "-"),
            Self::RestoreRolledBack { job, complete } => (
                "restore-rolled-back",
                job.clone(),
                if *complete { "complete" } else { "partial" },
            ),
            Self::RestoreResumed { job, items } => {
                ("restore-resumed", format!("{job}:{items}"), "-")
            }
            Self::Plugin {
                action,
                id,
                version,
                trust,
            } => (
                match action {
                    PluginAction::Installed => "plugin-installed",
                    PluginAction::Updated => "plugin-updated",
                    PluginAction::RolledBack => "plugin-rolled-back",
                    PluginAction::Removed => "plugin-removed",
                },
                format!("{id}:{version}"),
                match trust {
                    PluginTrust::Verified => "verified",
                    PluginTrust::Unverified => "unverified",
                },
            ),
        }
    }
}

#[derive(Debug)]
pub enum AuditError {
    Io(io::Error),
    /// The clock is set before 1970, so the entry would have no valid time.
    ClockBeforeEpoch,
    /// The entry would be, or a read line is, longer than [`MAX_LINE_BYTES`].
    LineTooLong {
        line: u64,
    },
    /// A line is not in the log's format, or has no final line break.
    Malformed {
        line: u64,
    },
    /// A line's sequence number or hash does not follow from the entry before it.
    Broken {
        line: u64,
    },
    /// An earlier write failed and may have left part of a line; nothing more is written.
    WriteFailedBefore,
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the audit log could not be read or written: {e}"),
            Self::ClockBeforeEpoch => f.write_str("the system clock is set before 1970"),
            Self::LineTooLong { line } => write!(f, "audit log line {line} is too long"),
            Self::Malformed { line } => write!(f, "audit log line {line} is not valid"),
            Self::Broken { line } => {
                write!(f, "audit log line {line} was changed, added, or removed")
            }
            Self::WriteFailedBefore => {
                f.write_str("an earlier audit log write failed, so the log is closed")
            }
        }
    }
}

impl std::error::Error for AuditError {}

impl From<io::Error> for AuditError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Where a log's chain ends: what the next entry must follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainEnd {
    pub entries: u64,
    last_hash: [u8; 32],
}

impl ChainEnd {
    /// The end of an empty log.
    pub const EMPTY: Self = Self {
        entries: 0,
        last_hash: [0; 32],
    };
}

/// Appends entries to a log whose chain ends at `end`.
pub struct AuditLog<W: Write> {
    out: W,
    end: ChainEnd,
    /// Set by a failed write. A partial line may be in `out`; appending after it would
    /// make every later entry unverifiable, so the log stops instead.
    failed: bool,
}

impl<W: Write> AuditLog<W> {
    /// `end` is [`ChainEnd::EMPTY`] for a new log, or what [`verify`] returned for the
    /// log being appended to.
    pub fn new(out: W, end: ChainEnd) -> Self {
        Self {
            out,
            end,
            failed: false,
        }
    }

    /// The writer, for reading back what was recorded in tests.
    #[cfg(test)]
    pub(crate) fn into_inner(self) -> W {
        self.out
    }

    pub fn record(&mut self, at: SystemTime, event: &SecurityEvent) -> Result<(), AuditError> {
        if self.failed {
            return Err(AuditError::WriteFailedBefore);
        }
        let millis = at
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AuditError::ClockBeforeEpoch)?
            .as_millis();
        let (code, subject, detail) = event.fields();
        let body = format!(
            "{}\t{millis}\t{code}\t{}\t{detail}\t",
            self.end.entries,
            encode(&subject)
        );
        let hash = chain(&self.end.last_hash, &body);
        let line = format!("{body}{}\n", hex(&hash));
        if line.len() > MAX_LINE_BYTES {
            return Err(AuditError::LineTooLong {
                line: self.end.entries + 1,
            });
        }
        if let Err(e) = self
            .out
            .write_all(line.as_bytes())
            .and_then(|()| self.out.flush())
        {
            self.failed = true;
            return Err(AuditError::Io(e));
        }
        self.end = ChainEnd {
            entries: self.end.entries + 1,
            last_hash: hash,
        };
        Ok(())
    }
}

/// Check every entry of a log and return where its chain ends.
pub fn verify(input: impl BufRead) -> Result<ChainEnd, AuditError> {
    let mut input = input;
    let mut end = ChainEnd::EMPTY;
    loop {
        let line = end.entries + 1;
        let mut buf = Vec::new();
        let read = (&mut input)
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut buf)?;
        if read == 0 {
            return Ok(end);
        }
        if buf.len() > MAX_LINE_BYTES {
            return Err(AuditError::LineTooLong { line });
        }
        let text = buf
            .strip_suffix(b"\n")
            .and_then(|b| std::str::from_utf8(b).ok())
            .ok_or(AuditError::Malformed { line })?;
        let (body, hash) = text
            .rsplit_once('\t')
            .ok_or(AuditError::Malformed { line })?;
        let body = &text[..=body.len()];
        let fields: Vec<&str> = text.split('\t').collect();
        if fields.len() != FIELDS || fields[1].parse::<u64>().is_err() {
            return Err(AuditError::Malformed { line });
        }
        // The hash covers the sequence number and the entry before, so a renumbered,
        // missing, or moved entry fails here.
        let expected = chain(&end.last_hash, body);
        if hash != hex(&expected) {
            return Err(AuditError::Broken { line });
        }
        end = ChainEnd {
            entries: line,
            last_hash: expected,
        };
    }
}

fn chain(previous: &[u8; 32], body: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(previous);
    hasher.update(body.as_bytes());
    hasher.finalize().into()
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Keeps ASCII letters, digits, and `. _ - / :`; every other byte becomes `%XX`.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"._-/:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(ms: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(ms)
    }

    fn validation(package: &str) -> SecurityEvent {
        SecurityEvent::PackageValidation {
            package: package.to_owned(),
            verdict: ValidationVerdict::Failed,
        }
    }

    fn open_failed(path: &str) -> SecurityEvent {
        SecurityEvent::EntryOpenFailed {
            path: EntryPath::new(path).expect("path"),
        }
    }

    fn log_of(events: &[SecurityEvent]) -> String {
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        for (i, event) in events.iter().enumerate() {
            log.record(at(1_000 + i as u64), event).expect("recorded");
        }
        String::from_utf8(log.out).expect("ascii")
    }

    fn three() -> String {
        log_of(&[
            validation("p1"),
            open_failed("security/0.bin"),
            SecurityEvent::IntegrityFailed {
                path: EntryPath::new("environments/1.json").expect("path"),
            },
        ])
    }

    #[test]
    fn entries_are_lines_with_time_code_and_ids() {
        let log = three();
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("0\t1000\tpackage-validation\tp1\tfailed\t"));
        assert!(lines[1].starts_with("1\t1001\tentry-open-failed\tsecurity/0.bin\t-\t"));
        assert!(lines[2].starts_with("2\t1002\tintegrity-failed\tenvironments/1.json\t-\t"));
        assert_eq!(verify(log.as_bytes()).expect("valid").entries, 3);
    }

    #[test]
    fn a_restore_rollback_says_whether_it_was_complete() {
        let log = log_of(&[
            SecurityEvent::RestoreRolledBack {
                job: "MX-1".to_owned(),
                complete: true,
            },
            SecurityEvent::RestoreRolledBack {
                job: "MX-1".to_owned(),
                complete: false,
            },
        ]);
        let lines: Vec<&str> = log.lines().collect();
        assert!(lines[0].starts_with("0\t1000\trestore-rolled-back\tMX-1\tcomplete\t"));
        assert!(lines[1].starts_with("1\t1001\trestore-rolled-back\tMX-1\tpartial\t"));
        assert_eq!(verify(log.as_bytes()).expect("valid").entries, 2);
    }

    /// The longest id and version, every version byte encoded as `%XX`, still fit a line.
    #[test]
    fn the_longest_plugin_event_fits_a_line() {
        use crate::domain::entities::plugin::{MAX_ID_LEN, MAX_VERSION_LEN};
        let event = SecurityEvent::Plugin {
            action: PluginAction::RolledBack,
            id: "a".repeat(MAX_ID_LEN),
            version: "~".repeat(MAX_VERSION_LEN),
            trust: PluginTrust::Unverified,
        };
        let mut log = AuditLog::new(
            Vec::new(),
            ChainEnd {
                entries: u64::MAX - 1,
                last_hash: [0; 32],
            },
        );
        log.record(
            UNIX_EPOCH + Duration::from_millis(253_402_300_799_999),
            &event,
        )
        .expect("fits");
    }

    #[test]
    fn plugin_events_name_the_version_and_cannot_forge_a_line() {
        let event = |action, version: &str, trust| SecurityEvent::Plugin {
            action,
            id: "db-dump".to_owned(),
            version: version.to_owned(),
            trust,
        };
        let log = log_of(&[
            event(PluginAction::Installed, "2.1.0", PluginTrust::Verified),
            event(
                PluginAction::Updated,
                "2.2 beta\n1\t2",
                PluginTrust::Unverified,
            ),
            event(PluginAction::RolledBack, "2.1.0", PluginTrust::Verified),
            event(PluginAction::Removed, "2.1.0", PluginTrust::Verified),
        ]);
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("0\t1000\tplugin-installed\tdb-dump:2.1.0\tverified\t"));
        assert!(
            lines[1]
                .starts_with("1\t1001\tplugin-updated\tdb-dump:2.2%20beta%0A1%092\tunverified\t")
        );
        assert!(lines[2].starts_with("2\t1002\tplugin-rolled-back\tdb-dump:2.1.0\tverified\t"));
        assert!(lines[3].starts_with("3\t1003\tplugin-removed\tdb-dump:2.1.0\tverified\t"));
        assert_eq!(verify(log.as_bytes()).expect("valid").entries, 4);
    }

    #[test]
    fn an_edited_entry_breaks_the_chain() {
        let log = three().replacen("security/0.bin", "security/9.bin", 1);
        assert!(matches!(
            verify(log.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
        let log = three().replacen("\t1001\t", "\t1009\t", 1);
        assert!(matches!(
            verify(log.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
    }

    #[test]
    fn deleted_or_reordered_entries_break_the_chain() {
        let log = three();
        let lines: Vec<&str> = log.lines().collect();
        let deleted = format!("{}\n{}\n", lines[0], lines[2]);
        assert!(matches!(
            verify(deleted.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
        let reordered = format!("{}\n{}\n{}\n", lines[1], lines[0], lines[2]);
        assert!(matches!(
            verify(reordered.as_bytes()),
            Err(AuditError::Broken { line: 1 })
        ));
    }

    #[test]
    fn entries_from_another_log_do_not_fit() {
        let other = log_of(&[validation("p2"), open_failed("security/5.bin")]);
        let log = three();
        let first = log.lines().next().expect("line");
        let second = other.lines().nth(1).expect("line");
        let spliced = format!(
            "{first}
{second}
"
        );
        assert!(matches!(
            verify(spliced.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
    }

    #[test]
    fn an_inserted_entry_breaks_the_chain() {
        let log = three();
        let lines: Vec<&str> = log.lines().collect();
        let inserted = format!(
            "{}
{}
{}
{}
",
            lines[0], lines[0], lines[1], lines[2]
        );
        assert!(matches!(
            verify(inserted.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
    }

    /// Accepts `room` bytes, then fails, like a full disk.
    struct Full {
        written: Vec<u8>,
        room: usize,
    }

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.written.len() >= self.room {
                return Err(io::Error::other("full"));
            }
            let n = buf.len().min(self.room - self.written.len());
            self.written.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn nothing_is_written_after_a_failed_write() {
        let mut log = AuditLog::new(
            Full {
                written: Vec::new(),
                room: 10,
            },
            ChainEnd::EMPTY,
        );
        assert!(matches!(
            log.record(at(0), &validation("p1")),
            Err(AuditError::Io(_))
        ));
        assert_eq!(log.out.written.len(), 10);
        log.out.room = usize::MAX;
        assert!(matches!(
            log.record(at(1), &validation("p1")),
            Err(AuditError::WriteFailedBefore)
        ));
        assert_eq!(log.out.written.len(), 10);
        // The partial line shows as damage on the last line, not tampering in the middle.
        assert!(matches!(
            verify(log.out.written.as_slice()),
            Err(AuditError::Malformed { line: 1 })
        ));
    }

    #[test]
    fn a_renumbered_entry_breaks_the_chain() {
        // Only the sequence number changes; the hash covers it, and it must follow on.
        let log = three().replacen("1\t1001\t", "5\t1001\t", 1);
        assert!(matches!(
            verify(log.as_bytes()),
            Err(AuditError::Broken { line: 2 })
        ));
    }

    #[test]
    fn a_hostile_id_cannot_forge_an_entry() {
        let log = log_of(&[validation("p1\t-\tfake\n9\t0\tpackage-validation\tx")]);
        assert_eq!(log.lines().count(), 1);
        assert!(log.contains("p1%09-%09fake%0A9%090"));
        assert_eq!(verify(log.as_bytes()).expect("valid").entries, 1);
    }

    #[test]
    fn over_long_lines_are_refused() {
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let event = validation(&"x".repeat(MAX_LINE_BYTES));
        assert!(matches!(
            log.record(at(0), &event),
            Err(AuditError::LineTooLong { line: 1 })
        ));
        assert!(log.out.is_empty());
        let long = "0".repeat(MAX_LINE_BYTES + 1);
        assert!(matches!(
            verify(long.as_bytes()),
            Err(AuditError::LineTooLong { line: 1 })
        ));
    }

    #[test]
    fn malformed_lines_are_refused() {
        let log = three();
        let unterminated = log.trim_end_matches('\n');
        assert!(matches!(
            verify(unterminated.as_bytes()),
            Err(AuditError::Malformed { line: 3 })
        ));
        let extra_field = log.replacen("\tfailed\t", "\tfailed\textra\t", 1);
        assert!(matches!(
            verify(extra_field.as_bytes()),
            Err(AuditError::Malformed { line: 1 })
        ));
    }

    #[test]
    fn a_log_can_be_continued_after_verification() {
        let first = three();
        let end = verify(first.as_bytes()).expect("valid");
        let mut log = AuditLog::new(Vec::new(), end);
        log.record(at(2_000), &open_failed("security/1.bin"))
            .expect("recorded");
        let whole = first + &String::from_utf8(log.out).expect("ascii");
        assert_eq!(verify(whole.as_bytes()).expect("valid").entries, 4);
    }

    #[test]
    fn a_clock_before_1970_is_an_error() {
        let mut log = AuditLog::new(Vec::new(), ChainEnd::EMPTY);
        let before = UNIX_EPOCH - Duration::from_secs(1);
        assert!(matches!(
            log.record(before, &validation("p1")),
            Err(AuditError::ClockBeforeEpoch)
        ));
    }
}
