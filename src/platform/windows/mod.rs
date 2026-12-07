//! Windows adapter. The only place for Windows APIs.

mod applications;
mod diagnostics;
mod environment;
mod registry;
mod system;

use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent};
use crate::domain::entities::scan_snapshot::Findings;
use crate::platform::abstraction::{PlatformAdapter, PlatformCapability, PlatformError};

use registry::RegistryError;

/// The platform adapter for the local Windows device (`ARCHITECTURE.md` §4). Every
/// operation only reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsAdapter;

impl PlatformAdapter for WindowsAdapter {
    /// All three are supported. Diagnostics that cannot detect a field leave it `None`
    /// (`DeviceCapabilities`), which is not the same as unsupported.
    fn supports(&self, capability: PlatformCapability) -> bool {
        match capability {
            PlatformCapability::DiscoverApplications
            | PlatformCapability::InspectEnvironment
            | PlatformCapability::CollectDiagnostics => true,
        }
    }

    fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
        applications::installed_applications()
    }

    fn inspect_environment(&self) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
        environment::user_environment()
    }

    fn collect_system_diagnostics(&self) -> Result<Findings<DeviceCapabilities>, PlatformError> {
        diagnostics::system_diagnostics()
    }
}

/// `ERROR_ACCESS_DENIED` (winerror.h).
const ACCESS_DENIED: u32 = 5;

/// An operation-level failure. The message carries only the error code: no key names
/// or values (`SECURITY.md` §15).
fn platform_error(capability: PlatformCapability, error: RegistryError) -> PlatformError {
    if error == RegistryError::Win32(ACCESS_DENIED) {
        return PlatformError::ElevationRequired(capability);
    }
    PlatformError::Failed {
        capability,
        message: describe(error),
    }
}

/// An entry-level problem: `what` could not be read, and why, without names or values.
fn entry_problem(what: &str, error: RegistryError) -> String {
    format!("{what} could not be read: {}", describe(error))
}

fn describe(error: RegistryError) -> String {
    match error {
        RegistryError::Win32(ACCESS_DENIED) => "access denied".to_owned(),
        RegistryError::Win32(code) => format!("registry read failed with Windows error {code}"),
        RegistryError::TooLarge => "a registry name or value is too large".to_owned(),
        RegistryError::InvalidName => "a registry name cannot be read as written".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_supports_every_operation_and_crosses_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<WindowsAdapter>();
        let adapter: Box<dyn PlatformAdapter> = Box::new(WindowsAdapter);
        for capability in [
            PlatformCapability::DiscoverApplications,
            PlatformCapability::InspectEnvironment,
            PlatformCapability::CollectDiagnostics,
        ] {
            assert!(adapter.supports(capability), "{capability:?}");
        }
    }

    #[test]
    fn errors_map_without_registry_contents() {
        let c = PlatformCapability::InspectEnvironment;
        assert_eq!(
            platform_error(c, RegistryError::Win32(5)),
            PlatformError::ElevationRequired(c)
        );
        assert_eq!(
            platform_error(c, RegistryError::Win32(1015)).to_string(),
            "InspectEnvironment failed: registry read failed with Windows error 1015"
        );
        assert_eq!(
            entry_problem("an uninstall entry", RegistryError::Win32(5)),
            "an uninstall entry could not be read: access denied"
        );
        assert_eq!(
            entry_problem("a user variable", RegistryError::TooLarge),
            "a user variable could not be read: a registry name or value is too large"
        );
    }
}
