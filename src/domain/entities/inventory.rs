//! What a source scan finds: applications and environment components (`SPEC.md` §6,
//! `ARCHITECTURE.md` §3.3, §4), and how fresh each finding is.

use std::fmt;

use crate::domain::errors::FreshnessBlocker;

/// How far a scan finding can be trusted (`SPEC.md` §6, scan snapshots).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Freshness {
    /// From the current snapshot.
    Current,
    /// The source changed after the snapshot; the finding must be rescanned.
    Stale,
    /// Kept from an earlier scan after a partial scan failure; not confirmed now.
    Unverified,
}

impl Freshness {
    /// Whether a finding may be used for planning. Stale findings never may; unverified
    /// ones only with the user's approval (`SPEC.md` §6).
    pub const fn check_use(self, user_approved: bool) -> Result<(), FreshnessBlocker> {
        match self {
            Freshness::Current => Ok(()),
            Freshness::Stale => Err(FreshnessBlocker::Stale),
            Freshness::Unverified if user_approved => Ok(()),
            Freshness::Unverified => Err(FreshnessBlocker::NeedsApproval),
        }
    }
}

/// An installed application found on the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationInfo {
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub size_bytes: Option<u64>,
    pub freshness: Freshness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    EnvironmentVariable,
    Runtime,
    PackageManager,
}

/// The value of an environment component. Its `Debug` output is always masked, so the
/// value cannot reach logs or error messages through formatting (`SECURITY.md` §15).
#[derive(Clone, PartialEq, Eq)]
pub struct ComponentValue(String);

impl ComponentValue {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The raw value, for migration code that must apply it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ComponentValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ComponentValue(<masked>)")
    }
}

/// An environment component found on the source, such as a variable, a runtime, or a
/// package manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvironmentComponent {
    pub kind: ComponentKind,
    pub name: String,
    pub version: Option<String>,
    pub value: Option<ComponentValue>,
    /// Set by the scanner when the value holds or may hold a secret.
    pub sensitive: bool,
    pub freshness: Freshness,
}

impl EnvironmentComponent {
    /// The value to show the user: `None` when there is none or it is sensitive
    /// (Scanner mockup: "Values with secrets are masked").
    pub fn display_value(&self) -> Option<&str> {
        if self.sensitive {
            return None;
        }
        self.value.as_ref().map(ComponentValue::expose)
    }
}

/// Parts of a variable name that suggest a secret (`SECURITY.md` §7.2: passwords,
/// tokens, API and private keys, certificates, credentials). Matched anywhere in the
/// upper-cased name, so it masks more than it misses: `KEYBOARD` also matches.
const SECRET_NAME_PARTS: &[&str] = &[
    "PASS",
    "PWD",
    "SECRET",
    "TOKEN",
    "CRED",
    "AUTH",
    "KEY",
    "PRIVATE",
    "CERT",
    "SESSION",
    "COOKIE",
    "SIGNATURE",
    "CONN",
];

/// Whether an environment variable may hold a secret, from its name or value
/// (`SECURITY.md` §7.2: detect sensitive information where technically possible).
///
/// A heuristic that errs toward masking: a false positive hides a harmless value,
/// a false negative shows a secret. Values flagged: a URL with credentials before
/// the host (`scheme://user:pass@host`), a connection string with `Password=` or
/// `Pwd=` (any case), and PEM blocks (`-----BEGIN`).
pub fn may_hold_secret(name: &str, value: &str) -> bool {
    let name = name.to_uppercase();
    if SECRET_NAME_PARTS.iter().any(|part| name.contains(part)) {
        return true;
    }
    let url_with_credentials = value.match_indices("://").any(|(start, _)| {
        let rest = &value[start + 3..];
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        authority.contains('@')
    });
    let upper = value.to_uppercase();
    let connection_password = ["PASSWORD=", "PWD="]
        .iter()
        .any(|part| upper.contains(part));
    url_with_credentials || connection_password || value.contains("-----BEGIN")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_heuristic_masks_names_and_values() {
        for name in [
            "GITHUB_TOKEN",
            "aws_secret_access_key",
            "DB_PASSWORD",
            "npm_config__auth",
            "OPENAI_API_KEY",
            "SSL_CERT_FILE",
            "DATABASE_CONN",
            "PGPASSWORD",
        ] {
            assert!(may_hold_secret(name, "x"), "{name}");
        }
        for name in ["Path", "TEMP", "OneDrive", "JAVA_HOME", "GOPATH"] {
            assert!(!may_hold_secret(name, r"C:\Tools"), "{name}");
        }
        assert!(may_hold_secret(
            "DATABASE_URL",
            "postgres://u:p@db:5432/app"
        ));
        assert!(may_hold_secret("X", "https://u@host/a@b"));
        assert!(!may_hold_secret("HOMEPAGE", "https://example.com/@user"));
        assert!(!may_hold_secret("MAILTO", "someone@example.com"));
        assert!(may_hold_secret("X", "-----BEGIN PRIVATE KEY-----"));
        assert!(may_hold_secret(
            "MYAPP_DB",
            "Server=db;User Id=app;Password=x"
        ));
        assert!(may_hold_secret("MYAPP_DB", "server=db;uid=app;pwd=x"));
        assert!(!may_hold_secret(
            "MYAPP_DB",
            "Server=db;Integrated Security=true"
        ));
    }

    #[test]
    fn stale_never_usable_unverified_needs_approval() {
        assert_eq!(Freshness::Current.check_use(false), Ok(()));
        assert_eq!(
            Freshness::Stale.check_use(true),
            Err(FreshnessBlocker::Stale)
        );
        assert_eq!(
            Freshness::Unverified.check_use(false),
            Err(FreshnessBlocker::NeedsApproval)
        );
        assert_eq!(Freshness::Unverified.check_use(true), Ok(()));
    }

    fn variable(value: &str, sensitive: bool) -> EnvironmentComponent {
        EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            name: "FIXTURE_TOKEN".to_owned(),
            version: None,
            value: Some(ComponentValue::new(value)),
            sensitive,
            freshness: Freshness::Current,
        }
    }

    #[test]
    fn value_never_appears_in_debug_output() {
        let secret = "fixture-secret-value";
        for sensitive in [true, false] {
            let text = format!("{:?}", variable(secret, sensitive));
            assert!(!text.contains(secret), "{text}");
            assert!(text.contains("<masked>"), "{text}");
        }
    }

    #[test]
    fn sensitive_value_is_not_displayed() {
        assert_eq!(
            variable(r"C:\Tools", false).display_value(),
            Some(r"C:\Tools")
        );
        assert_eq!(variable("fixture-secret-value", true).display_value(), None);
        assert_eq!(
            variable("fixture-secret-value", true)
                .value
                .as_ref()
                .map(ComponentValue::expose),
            Some("fixture-secret-value")
        );
    }
}
