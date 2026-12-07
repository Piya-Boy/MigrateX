//! User environment variables from `HKEY_CURRENT_USER\Environment`
//! (`EnvironmentVariableTarget.User`, Microsoft Learn).
//!
//! Only the user scope, as the Scanner mockup shows ("User scope. Values with secrets
//! are masked"). The persisted variables are read, not MigrateX's own process
//! environment, which also holds whatever the launching shell added.

use crate::domain::entities::inventory::{
    ComponentKind, ComponentValue, EnvironmentComponent, Freshness, may_hold_secret,
};
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use super::platform_error;
use super::registry::{Hive, Key, RegistryError, View};

const USER_ENVIRONMENT: &str = "Environment";

/// One variable as stored. `value` is `None` when the stored value is not a string.
pub fn to_component(name: String, value: Option<String>) -> EnvironmentComponent {
    let sensitive = may_hold_secret(&name, value.as_deref().unwrap_or_default());
    EnvironmentComponent {
        kind: ComponentKind::EnvironmentVariable,
        name,
        version: None,
        value: value.map(ComponentValue::new),
        sensitive,
        freshness: Freshness::Current,
    }
}

/// Reads every user variable, unexpanded (`%USERPROFILE%` stays as written). Any read
/// failure fails the whole read, so a partial list is never reported as complete.
pub fn user_environment() -> Result<Vec<EnvironmentComponent>, PlatformError> {
    let error = |e| platform_error(PlatformCapability::InspectEnvironment, e);
    let Some(key) = Key::open(Hive::CurrentUser, USER_ENVIRONMENT, View::Bits64).map_err(error)?
    else {
        return Ok(Vec::new());
    };
    let mut components = Vec::new();
    for raw in key.value_names().map_err(error)? {
        // The unnamed default value is not a variable.
        if raw.is_empty() {
            continue;
        }
        // A name that is not valid UTF-16 cannot be recreated as written.
        let name = String::from_utf16(&raw).map_err(|_| error(RegistryError::InvalidName))?;
        let value = key.string_named(&raw).map_err(error)?;
        components.push(to_component(name, value));
    }
    Ok(components)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_masked_by_name_or_value() {
        let path = to_component("Path".to_owned(), Some(r"%USERPROFILE%\bin".to_owned()));
        assert!(!path.sensitive);
        assert_eq!(path.display_value(), Some(r"%USERPROFILE%\bin"));
        assert_eq!(path.kind, ComponentKind::EnvironmentVariable);

        let token = to_component("GITHUB_TOKEN".to_owned(), Some("fixture".to_owned()));
        assert!(token.sensitive);
        assert_eq!(token.display_value(), None);

        let url = to_component(
            "DATABASE_URL".to_owned(),
            Some("postgres://u:p@db/app".to_owned()),
        );
        assert!(url.sensitive);
    }

    #[test]
    fn non_string_value_is_kept_without_a_value() {
        let component = to_component("Odd".to_owned(), None);
        assert_eq!(component.name, "Odd");
        assert_eq!(component.value, None);
        assert!(!component.sensitive);
    }

    /// Reads the real registry, so it never runs by default. Run by hand:
    /// `cargo test host_environment -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the host registry"]
    fn host_environment_lists_user_variables() {
        let variables = user_environment().expect("read user environment");
        assert!(variables.iter().all(|v| !v.name.is_empty()));
        eprintln!(
            "{} user variables, {} masked, {} without a string value",
            variables.len(),
            variables.iter().filter(|v| v.sensitive).count(),
            variables.iter().filter(|v| v.value.is_none()).count()
        );
    }
}
