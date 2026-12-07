//! A computer or storage location that takes part in a migration (`SPEC.md` §5).

/// Stable identifier of a registered device. Opaque: how it is derived (for example
/// from the pairing certificate) is decided with device pairing (roadmap item 4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DeviceId(String);

impl DeviceId {
    /// Returns `None` for an empty or blank id.
    pub fn new(id: impl Into<String>) -> Option<Self> {
        let id = id.into();
        (!id.trim().is_empty()).then_some(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a device is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceRole {
    /// The computer being migrated from. Never modified.
    Source,
    /// The computer being migrated to.
    Destination,
    /// A place packages are written to, such as a network share or USB drive.
    Storage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionStatus {
    Online,
    Offline,
}

/// Whether the device has been paired and verified. A discovered device is not trusted
/// until the user pairs it (`SECURITY.md` §5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrustState {
    Trusted,
    Untrusted,
}

/// Why a device cannot be used as a migration destination right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DestinationBlocker {
    NotADestination,
    Offline,
    NotTrusted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub role: DeviceRole,
    pub status: ConnectionStatus,
    pub trust: TrustState,
}

impl Device {
    /// Every reason the device cannot be a destination now; empty when it can.
    /// Offline devices are never available destinations (`SPEC.md` §5).
    pub fn destination_blockers(&self) -> Vec<DestinationBlocker> {
        let mut blockers = Vec::new();
        if self.role != DeviceRole::Destination {
            blockers.push(DestinationBlocker::NotADestination);
        }
        if self.status == ConnectionStatus::Offline {
            blockers.push(DestinationBlocker::Offline);
        }
        if self.trust == TrustState::Untrusted {
            blockers.push(DestinationBlocker::NotTrusted);
        }
        blockers
    }

    pub fn is_available_destination(&self) -> bool {
        self.destination_blockers().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(role: DeviceRole, status: ConnectionStatus, trust: TrustState) -> Device {
        Device {
            id: DeviceId::new("fixture-1").expect("valid id"),
            name: "FIXTURE-PC".to_owned(),
            role,
            status,
            trust,
        }
    }

    #[test]
    fn online_trusted_destination_is_available() {
        let d = device(
            DeviceRole::Destination,
            ConnectionStatus::Online,
            TrustState::Trusted,
        );
        assert!(d.is_available_destination());
        assert!(d.destination_blockers().is_empty());
    }

    #[test]
    fn each_blocker_is_reported() {
        let cases = [
            (
                device(
                    DeviceRole::Destination,
                    ConnectionStatus::Offline,
                    TrustState::Trusted,
                ),
                vec![DestinationBlocker::Offline],
            ),
            (
                device(
                    DeviceRole::Destination,
                    ConnectionStatus::Online,
                    TrustState::Untrusted,
                ),
                vec![DestinationBlocker::NotTrusted],
            ),
            (
                device(
                    DeviceRole::Source,
                    ConnectionStatus::Online,
                    TrustState::Trusted,
                ),
                vec![DestinationBlocker::NotADestination],
            ),
            (
                device(
                    DeviceRole::Storage,
                    ConnectionStatus::Offline,
                    TrustState::Untrusted,
                ),
                vec![
                    DestinationBlocker::NotADestination,
                    DestinationBlocker::Offline,
                    DestinationBlocker::NotTrusted,
                ],
            ),
        ];
        for (d, expected) in cases {
            assert_eq!(d.destination_blockers(), expected, "{d:?}");
            assert!(!d.is_available_destination());
        }
    }

    #[test]
    fn blank_device_id_is_rejected() {
        assert!(DeviceId::new("").is_none());
        assert!(DeviceId::new("  ").is_none());
        assert_eq!(
            DeviceId::new("d1").map(|id| id.as_str().to_owned()),
            Some("d1".to_owned())
        );
    }
}
