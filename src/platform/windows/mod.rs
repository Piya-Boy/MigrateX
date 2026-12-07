//! Windows adapter. The only place for Windows APIs.

mod applications;
mod diagnostics;
mod environment;
mod registry;
mod system;

use crate::platform::abstraction::{PlatformCapability, PlatformError};

use registry::RegistryError;

/// The message carries only the error code: no key names or values (`SECURITY.md` §15).
fn platform_error(capability: PlatformCapability, error: RegistryError) -> PlatformError {
    /// `ERROR_ACCESS_DENIED` (winerror.h).
    const ACCESS_DENIED: u32 = 5;
    let message = match error {
        RegistryError::Win32(ACCESS_DENIED) => {
            return PlatformError::ElevationRequired(capability);
        }
        RegistryError::Win32(code) => format!("registry read failed with Windows error {code}"),
        RegistryError::TooLarge => "a registry name or value is too large".to_owned(),
        RegistryError::InvalidName => "a registry name cannot be read as written".to_owned(),
    };
    PlatformError::Failed {
        capability,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
