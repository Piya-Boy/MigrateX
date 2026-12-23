//! Test adapters shared by the use case tests.

use std::sync::Mutex;

use crate::application::use_cases::scan_device::capability;
use crate::domain::entities::device_capabilities::DeviceCapabilities;
use crate::domain::entities::inventory::{ApplicationInfo, EnvironmentComponent, Freshness};
use crate::domain::entities::scan_snapshot::{Findings, Fingerprint, ScanArea};
use crate::platform::abstraction::{
    PlatformAdapter, PlatformCapability, PlatformError, UserProfile,
};

pub(crate) fn app(name: &str) -> ApplicationInfo {
    ApplicationInfo {
        key: name.to_owned(),
        name: name.to_owned(),
        version: None,
        publisher: None,
        install_location: None,
        size_bytes: None,
        freshness: Freshness::Current,
    }
}

/// A device whose state the test changes between scans. It counts scan calls,
/// which is the only proof that unchanged areas are not rescanned. Diagnostics are
/// unsupported, so only applications and the environment are scanned.
#[derive(Default)]
pub(crate) struct Device {
    /// `None`: no fingerprint. `Some(Err(()))`: reading it fails.
    pub(crate) apps_fingerprint: Option<Result<Vec<u8>, ()>>,
    pub(crate) env_fingerprint: Option<Result<Vec<u8>, ()>>,
    pub(crate) apps: Vec<ApplicationInfo>,
    pub(crate) apps_unreadable: Vec<String>,
    pub(crate) apps_fail: bool,
    /// The applications fingerprint once they have been scanned: a change made
    /// while scanning.
    pub(crate) apps_fingerprint_after_scan: Option<Vec<u8>>,
    pub(crate) app_scans: usize,
    pub(crate) env_scans: usize,
}

pub(crate) struct Tracked(Mutex<Device>);

impl Tracked {
    pub(crate) fn new(device: Device) -> Self {
        Self(Mutex::new(device))
    }

    pub(crate) fn with(&self, f: impl FnOnce(&mut Device)) {
        f(&mut self.0.lock().expect("lock"));
    }

    pub(crate) fn scans(&self) -> (usize, usize) {
        let device = self.0.lock().expect("lock");
        (device.app_scans, device.env_scans)
    }
}

impl PlatformAdapter for Tracked {
    fn supports(&self, capability: PlatformCapability) -> bool {
        match capability {
            PlatformCapability::DiscoverApplications | PlatformCapability::InspectEnvironment => {
                true
            }
            PlatformCapability::CollectDiagnostics
            | PlatformCapability::MeasureFreeSpace
            | PlatformCapability::LocateDocumentsFolder
            | PlatformCapability::LocalTime
            | PlatformCapability::LocateProfileFolder
            | PlatformCapability::LocateDataFolder
            | PlatformCapability::ChooseFolder => false,
        }
    }

    fn area_fingerprint(&self, area: ScanArea) -> Result<Option<Fingerprint>, PlatformError> {
        let device = self.0.lock().expect("lock");
        let stored = match area {
            ScanArea::Applications => &device.apps_fingerprint,
            ScanArea::Environment => &device.env_fingerprint,
            ScanArea::SystemCapabilities | ScanArea::Configuration => &None,
        };
        match stored {
            None => Ok(None),
            Some(Ok(bytes)) => Ok(Some(Fingerprint::new(bytes.clone()))),
            Some(Err(())) => Err(PlatformError::Failed {
                capability: capability(area),
                message: "fingerprint".to_owned(),
            }),
        }
    }

    fn user_profile(&self) -> Result<UserProfile, PlatformError> {
        Err(PlatformError::Unsupported(
            PlatformCapability::LocateProfileFolder,
        ))
    }

    fn discover_applications(&self) -> Result<Findings<Vec<ApplicationInfo>>, PlatformError> {
        let mut device = self.0.lock().expect("lock");
        device.app_scans += 1;
        if let Some(after) = device.apps_fingerprint_after_scan.take() {
            device.apps_fingerprint = Some(Ok(after));
        }
        if device.apps_fail {
            return Err(PlatformError::Failed {
                capability: PlatformCapability::DiscoverApplications,
                message: "x".to_owned(),
            });
        }
        Ok(Findings {
            found: device.apps.clone(),
            unreadable: device.apps_unreadable.clone(),
        })
    }

    fn inspect_environment(&self) -> Result<Findings<Vec<EnvironmentComponent>>, PlatformError> {
        self.0.lock().expect("lock").env_scans += 1;
        Ok(Findings::complete(Vec::new()))
    }

    fn collect_system_diagnostics(&self) -> Result<Findings<DeviceCapabilities>, PlatformError> {
        Err(PlatformError::Unsupported(
            PlatformCapability::CollectDiagnostics,
        ))
    }
}

pub(crate) fn device() -> Device {
    Device {
        apps_fingerprint: Some(Ok(b"apps-1".to_vec())),
        env_fingerprint: Some(Ok(b"env-1".to_vec())),
        apps: vec![app("Editor")],
        ..Device::default()
    }
}
