//! What a source scan finds: applications and environment components (`SPEC.md` §6,
//! `ARCHITECTURE.md` §3.3, §4), and how fresh each finding is.

use std::fmt;

use crate::domain::entities::migration_item::ItemId;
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
    /// Identifies the application among those found: unique within one scan and the
    /// same in every scan of the device while the application stays installed. Set by
    /// the platform adapter; names are not unique (two installs can share one).
    pub key: String,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub size_bytes: Option<u64>,
    pub freshness: Freshness,
}

impl ApplicationInfo {
    /// The id of this finding as a migration item: `app:` and its key, so it is the
    /// same in every snapshot while the application stays installed.
    pub fn item_id(&self) -> ItemId {
        ItemId::prefixed("app", &self.key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    EnvironmentVariable,
    Runtime,
    PackageManager,
}

/// The value of an environment component, with what is needed to restore it as it was.
/// Its `Debug` output is always masked, so the value cannot reach logs or error
/// messages through formatting (`SECURITY.md` §15).
#[derive(Clone, PartialEq, Eq)]
pub enum ComponentValue {
    /// Text used as written.
    Text(String),
    /// Text whose references to other variables (`%USERPROFILE%`) are expanded when it
    /// is read, such as a Windows `REG_EXPAND_SZ`. It must be restored as expandable,
    /// or the references stop working.
    Expandable(String),
    /// Data that is not text, or text that would not read back unchanged, kept as the
    /// platform returned it. `native_type` is the source platform's own type code:
    /// restoring on another platform must refuse it, never reinterpret it.
    Raw { native_type: u32, bytes: Vec<u8> },
}

impl ComponentValue {
    /// The text, for showing and applying it. `None` for data that is not text.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Expandable(text) => Some(text),
            Self::Raw { .. } => None,
        }
    }
}

impl fmt::Debug for ComponentValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => f.write_str("ComponentValue::Text(<masked>)"),
            Self::Expandable(_) => f.write_str("ComponentValue::Expandable(<masked>)"),
            Self::Raw { native_type, .. } => {
                write!(
                    f,
                    "ComponentValue::Raw {{ native_type: {native_type}, <masked> }}"
                )
            }
        }
    }
}

/// An environment component found on the source, such as a variable, a runtime, or a
/// package manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvironmentComponent {
    pub kind: ComponentKind,
    /// Identifies the component among those of its kind: unique within one scan and
    /// the same in every scan while the component exists. Set by the platform
    /// adapter, which knows whether names differing only in case are one component.
    pub key: String,
    pub name: String,
    pub version: Option<String>,
    pub value: Option<ComponentValue>,
    /// Set by the scanner when the value holds or may hold a secret.
    pub sensitive: bool,
    pub freshness: Freshness,
}

impl EnvironmentComponent {
    /// Identifies the component among all those found: its kind and its key.
    pub fn identity(&self) -> (ComponentKind, String) {
        (self.kind, self.key.clone())
    }

    /// The id of this finding as a migration item: a prefix for its kind and its key.
    pub fn item_id(&self) -> ItemId {
        let prefix = match self.kind {
            ComponentKind::EnvironmentVariable => "var",
            ComponentKind::Runtime => "runtime",
            ComponentKind::PackageManager => "package-manager",
        };
        ItemId::prefixed(prefix, &self.key)
    }

    /// The value to show the user: `None` when there is none or it is sensitive
    /// (Scanner mockup: "Values with secrets are masked").
    pub fn display_value(&self) -> Option<&str> {
        if self.sensitive {
            return None;
        }
        self.value.as_ref().and_then(ComponentValue::text)
    }
}

/// How GitHub's and GitLab's tokens start. Matched anywhere in a value.
const TOKEN_STARTS: [&str; 7] = [
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "glpat-",
];

/// Secret keys and tokens of Stripe (<https://docs.stripe.com/keys>), Slack
/// (<https://docs.slack.dev/authentication/tokens>) and Anthropic
/// (<https://platform.claude.com/docs/en/get-api-key>, and
/// <https://docs.slack.dev/authentication/using-token-rotation>), read 2026-12-23. Matched only
/// where no letter or digit comes before: `disk_test_` is not Stripe's `sk_test_`.
const WORD_TOKEN_STARTS: [&str; 11] = [
    "sk_live_",
    "sk_test_",
    "sk_org_live_",
    "sk_org_test_",
    "rk_live_",
    "rk_test_",
    "xoxb-",
    "xoxp-",
    "xapp-",
    // A Slack refresh token.
    "xoxe-",
    "sk-ant-",
];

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
/// `Pwd=` (any case), PEM blocks (`-----BEGIN`), and GitHub and GitLab tokens by
/// their prefixes. A secret with none of these under a plain name is missed.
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
    let starts_a_word = |at: usize| !value[..at].ends_with(|c: char| c.is_ascii_alphanumeric());
    let token = TOKEN_STARTS.iter().any(|start| value.contains(start))
        || WORD_TOKEN_STARTS
            .iter()
            .any(|start| value.match_indices(start).any(|(at, _)| starts_a_word(at)));
    url_with_credentials || connection_password || token || value.contains("-----BEGIN")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bodies are built here and are obviously not real tokens.
    #[test]
    fn other_vendors_tokens_are_masked_only_where_one_starts() {
        for start in [
            "sk_live_",
            "sk_test_",
            "sk_org_live_",
            "sk_org_test_",
            "rk_live_",
            "rk_test_",
            "xoxb-",
            "xoxp-",
            "xapp-",
            "xoxe-",
            "sk-ant-",
        ] {
            for before in ["", " ", "key=", "\"", "xoxe."] {
                let value = format!("{before}{start}FAKE");
                assert!(may_hold_secret("X", &value), "{value}");
            }
        }
        for harmless in [
            r"C:\disk_test_images",
            "risk_live_feed",
            "network_test_host",
            "task-ant-colony",
            // No match in it starts a word.
            "disk_live_and_disk_test_only",
        ] {
            assert!(!may_hold_secret("X", harmless), "{harmless}");
        }
        assert!(may_hold_secret("X", "disk_test_, then sk_test_FAKE"));
    }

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
    fn a_token_is_flagged_whatever_its_name() {
        let starts = [
            "ghp_",
            "gho_",
            "ghs_",
            "ghu_",
            "ghr_",
            "github_pat_",
            "glpat-",
        ];
        for start in starts {
            assert!(may_hold_secret("X", &format!("{start}x")), "{start}");
        }
        assert!(!may_hold_secret(
            "PATH",
            r"C:\Tools;C:\Program Files\Microsoft Visual Basic 6"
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

    fn variable(value: ComponentValue, sensitive: bool) -> EnvironmentComponent {
        EnvironmentComponent {
            kind: ComponentKind::EnvironmentVariable,
            key: "fixture_token".to_owned(),
            name: "FIXTURE_TOKEN".to_owned(),
            version: None,
            value: Some(value),
            sensitive,
            freshness: Freshness::Current,
        }
    }

    #[test]
    fn value_never_appears_in_debug_output() {
        let secret = "fixture-secret-value";
        let values = [
            ComponentValue::Text(secret.to_owned()),
            ComponentValue::Expandable(secret.to_owned()),
            ComponentValue::Raw {
                native_type: 3,
                bytes: secret.as_bytes().to_vec(),
            },
        ];
        for value in values {
            for sensitive in [true, false] {
                let text = format!("{:?}", variable(value.clone(), sensitive));
                assert!(!text.contains(secret), "{text}");
                // The bytes as derived `Debug` would print them: `[102, 105, ...`.
                assert!(!text.contains("102, 105"), "{text}");
                assert!(text.contains("<masked>"), "{text}");
            }
        }
        assert_eq!(
            format!(
                "{:?}",
                ComponentValue::Raw {
                    native_type: 3,
                    bytes: vec![1]
                }
            ),
            "ComponentValue::Raw { native_type: 3, <masked> }"
        );
    }

    #[test]
    fn sensitive_value_is_not_displayed() {
        let tools = || ComponentValue::Text(r"C:\Tools".to_owned());
        assert_eq!(variable(tools(), false).display_value(), Some(r"C:\Tools"));
        let secret = || ComponentValue::Text("fixture-secret-value".to_owned());
        assert_eq!(variable(secret(), true).display_value(), None);
        assert_eq!(
            variable(secret(), true)
                .value
                .as_ref()
                .and_then(ComponentValue::text),
            Some("fixture-secret-value")
        );
    }

    #[test]
    fn only_text_values_have_text() {
        let path = ComponentValue::Expandable(r"%USERPROFILE%\bin".to_owned());
        assert_eq!(path.text(), Some(r"%USERPROFILE%\bin"));
        assert_eq!(
            variable(path, false).display_value(),
            Some(r"%USERPROFILE%\bin")
        );
        let raw = ComponentValue::Raw {
            native_type: 4,
            bytes: vec![1, 0, 0, 0],
        };
        assert_eq!(raw.text(), None);
        assert_eq!(variable(raw, false).display_value(), None);
    }
}
