//! The devices MigrateX knows about (`SPEC.md` §5, Devices mockup).
//!
//! The list is persisted with [`DeviceStore`](crate::application::services::device_store::DeviceStore);
//! pairing and discovery still wait for their roadmap slices. Trust comes only from
//! pairing, so no method here makes a device trusted: a loaded device keeps the
//! trust its file records, which pairing wrote. A manually added device starts
//! untrusted and offline (`SECURITY.md` §5.2: never trust a device because it was
//! found or entered); the Devices mockup adds it trusted and online, and
//! `SECURITY.md` wins.

use std::fmt;
use std::net::Ipv4Addr;

use crate::domain::entities::device::{ConnectionStatus, Device, DeviceId, DeviceRole, TrustState};
use crate::domain::entities::device_capabilities::DeviceCapabilities;

/// How a device is reached (Add device dialog in the Devices mockup).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionKind {
    Lan,
    WiFi,
    Direct,
    NetworkDrive,
}

/// A device and what MigrateX knows about reaching and describing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisteredDevice {
    pub device: Device,
    /// `None` for the local device.
    pub address: Option<Ipv4Addr>,
    pub connection: Option<ConnectionKind>,
    /// `None` until diagnostics have run on the device.
    pub capabilities: Option<DeviceCapabilities>,
}

/// A device the user enters by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualDevice {
    pub name: String,
    /// IPv4 address as typed, such as `192.168.1.24`.
    pub address: String,
    pub connection: ConnectionKind,
    pub role: DeviceRole,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceRegistryError {
    BlankName,
    InvalidAddress,
    /// The dialog offers Source and Destination only; storage locations are added
    /// with packages.
    UnsupportedRole(DeviceRole),
    DuplicateAddress(Ipv4Addr),
    NotFound(DeviceId),
    /// This computer is always registered and cannot be removed.
    LocalDevice,
    /// Loading a stored file: the same id appears more than once.
    DuplicateId(DeviceId),
    /// Loading a stored file: a `local` entry is another machine's identity; this
    /// computer is rebuilt at every start and never loaded.
    StoredLocalId,
}

impl fmt::Display for DeviceRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankName => f.write_str("enter a device name"),
            Self::InvalidAddress => f.write_str("enter a valid IPv4 address"),
            Self::UnsupportedRole(role) => write!(f, "a device cannot be added as {role:?}"),
            Self::DuplicateAddress(address) => write!(f, "{address} is already registered"),
            Self::NotFound(id) => write!(f, "no device {}", id.as_str()),
            Self::LocalDevice => f.write_str("this computer cannot be removed"),
            Self::DuplicateId(id) => write!(f, "{} appears more than once", id.as_str()),
            Self::StoredLocalId => f.write_str("this computer is never loaded from the file"),
        }
    }
}

impl std::error::Error for DeviceRegistryError {}

/// The IPv4 address of a device entered by hand, or `InvalidAddress`. Addresses that
/// cannot be another device are refused: loopback is this computer under a second id,
/// which would slip past the plan's same-device check and make the source a restore
/// target. Link-local stays allowed: direct cables use it.
pub fn parse_manual_address(text: &str) -> Result<Ipv4Addr, DeviceRegistryError> {
    let address: Ipv4Addr = text
        .trim()
        .parse()
        .map_err(|_| DeviceRegistryError::InvalidAddress)?;
    if address.is_loopback()
        || address.is_unspecified()
        || address.is_broadcast()
        || address.is_multicast()
    {
        return Err(DeviceRegistryError::InvalidAddress);
    }
    Ok(address)
}

const LOCAL_ID: &str = "local";

/// Registered devices. This computer is always the first entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRegistry {
    devices: Vec<RegisteredDevice>,
    next_manual: u64,
}

impl DeviceRegistry {
    /// A registry holding only this computer: a source, online, and trusted, since it
    /// is the machine MigrateX runs on.
    pub fn new(local_name: impl Into<String>, capabilities: Option<DeviceCapabilities>) -> Self {
        let local = RegisteredDevice {
            device: Device {
                id: local_id(),
                name: local_name.into(),
                role: DeviceRole::Source,
                status: ConnectionStatus::Online,
                trust: TrustState::Trusted,
            },
            address: None,
            connection: None,
            capabilities,
        };
        Self {
            devices: vec![local],
            next_manual: 1,
        }
    }

    /// Adds a device entered by hand: untrusted and offline until it is paired and
    /// its connection is confirmed.
    pub fn add_manual(&mut self, entry: ManualDevice) -> Result<DeviceId, DeviceRegistryError> {
        let name = entry.name.trim();
        if name.is_empty() {
            return Err(DeviceRegistryError::BlankName);
        }
        let address = parse_manual_address(&entry.address)?;
        if !matches!(entry.role, DeviceRole::Source | DeviceRole::Destination) {
            return Err(DeviceRegistryError::UnsupportedRole(entry.role));
        }
        if self.devices.iter().any(|d| d.address == Some(address)) {
            return Err(DeviceRegistryError::DuplicateAddress(address));
        }
        let id = DeviceId::new(format!("manual-{}", self.next_manual))
            .ok_or(DeviceRegistryError::BlankName)?;
        self.next_manual += 1;
        self.devices.push(RegisteredDevice {
            device: Device {
                id: id.clone(),
                name: name.to_owned(),
                role: entry.role,
                status: ConnectionStatus::Offline,
                trust: TrustState::Untrusted,
            },
            address: Some(address),
            connection: Some(entry.connection),
            capabilities: None,
        });
        Ok(id)
    }

    /// Records a pairing the human confirmed: `id` is the fingerprint of the peer's
    /// certificate, which later connections are pinned to (`SECURITY.md` §5.2). A
    /// device already stored keeps its role; a new one is offline until it is probed.
    /// The store refuses a whole file over an address that cannot be another device, or
    /// that two devices share. So such an address is not kept; a device entered by hand
    /// at this one becomes the paired device; and any other loses it as out of date.
    pub fn pair(
        &mut self,
        id: DeviceId,
        name: &str,
        address: Option<Ipv4Addr>,
        role: DeviceRole,
    ) -> Result<(), DeviceRegistryError> {
        if id == local_id() {
            return Err(DeviceRegistryError::LocalDevice);
        }
        let address = address.filter(|a| parse_manual_address(&a.to_string()).is_ok());
        if address.is_some() {
            if self.index(&id).is_err()
                && let Some(entered) = self
                    .devices
                    .iter_mut()
                    .find(|d| d.address == address && d.device.trust == TrustState::Untrusted)
            {
                entered.device.id = id.clone();
            }
            for other in &mut self.devices {
                if other.device.id != id && other.address == address {
                    other.address = None;
                }
            }
        }
        if let Ok(index) = self.index(&id) {
            let known = &mut self.devices[index];
            known.device.name = name.to_owned();
            known.device.trust = TrustState::Trusted;
            known.address = address.or(known.address);
        } else {
            self.devices.push(RegisteredDevice {
                device: Device {
                    id,
                    name: name.to_owned(),
                    role,
                    status: ConnectionStatus::Offline,
                    trust: TrustState::Trusted,
                },
                address,
                connection: None,
                capabilities: None,
            });
        }
        Ok(())
    }

    /// Removes a device and its trust ("Remove trust" in the Devices mockup). It must
    /// be paired again to take part in migrations. Packages made from it are not
    /// affected. Devices are only ever removed by this explicit call (`SPEC.md` §5).
    pub fn remove(&mut self, id: &DeviceId) -> Result<RegisteredDevice, DeviceRegistryError> {
        if *id == local_id() {
            return Err(DeviceRegistryError::LocalDevice);
        }
        let index = self.index(id)?;
        Ok(self.devices.remove(index))
    }

    /// Records a connection change from status monitoring.
    pub fn set_status(
        &mut self,
        id: &DeviceId,
        status: ConnectionStatus,
    ) -> Result<(), DeviceRegistryError> {
        let index = self.index(id)?;
        self.devices[index].device.status = status;
        Ok(())
    }

    /// Records the result of diagnostics on a device.
    pub fn record_capabilities(
        &mut self,
        id: &DeviceId,
        capabilities: DeviceCapabilities,
    ) -> Result<(), DeviceRegistryError> {
        let index = self.index(id)?;
        self.devices[index].capabilities = Some(capabilities);
        Ok(())
    }

    pub fn get(&self, id: &DeviceId) -> Option<&RegisteredDevice> {
        self.devices.iter().find(|d| &d.device.id == id)
    }

    pub fn devices(&self) -> &[RegisteredDevice] {
        &self.devices
    }

    /// Devices that can be chosen as a destination now: online, trusted destinations.
    pub fn available_destinations(&self) -> impl Iterator<Item = &RegisteredDevice> {
        self.devices
            .iter()
            .filter(|d| d.device.is_available_destination())
    }

    /// Loads the stored devices in place of the registry's remote ones and takes
    /// over the manual-id counter, so an id is never reused across a restart. This
    /// computer is not part of the load. Callers pass the file's contents only after
    /// the store has validated them (`DeviceStoreError::Corrupt` never reaches here);
    /// the checks left are the registry's own rules.
    pub fn load_stored(
        &mut self,
        devices: Vec<RegisteredDevice>,
        next_manual: u64,
    ) -> Result<(), DeviceRegistryError> {
        // Everything is checked before anything changes, so a refused file leaves
        // the registry untouched.
        for device in &devices {
            if device.device.id.as_str() == LOCAL_ID {
                return Err(DeviceRegistryError::StoredLocalId);
            }
            if self.devices.iter().any(|d| d.device.id == device.device.id) {
                return Err(DeviceRegistryError::DuplicateId(device.device.id.clone()));
            }
        }
        for (index, device) in devices.iter().enumerate() {
            if devices[..index]
                .iter()
                .any(|other| other.device.id == device.device.id)
            {
                return Err(DeviceRegistryError::DuplicateId(device.device.id.clone()));
            }
        }
        self.devices.truncate(1);
        // A stored status is history: only a probe makes a device Online
        // (`connection_monitor`).
        self.devices.extend(devices.into_iter().map(|mut d| {
            d.device.status = ConnectionStatus::Offline;
            d
        }));
        self.next_manual = next_manual;
        Ok(())
    }

    /// The counter the next manual id is taken from, as stored by the device store.
    pub fn next_manual(&self) -> u64 {
        self.next_manual
    }

    fn index(&self, id: &DeviceId) -> Result<usize, DeviceRegistryError> {
        self.devices
            .iter()
            .position(|d| &d.device.id == id)
            .ok_or_else(|| DeviceRegistryError::NotFound(id.clone()))
    }
}

fn local_id() -> DeviceId {
    DeviceId::new(LOCAL_ID).unwrap_or_else(|| unreachable!("constant id is not blank"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual(name: &str, address: &str, role: DeviceRole) -> ManualDevice {
        ManualDevice {
            name: name.to_owned(),
            address: address.to_owned(),
            connection: ConnectionKind::Lan,
            role,
        }
    }

    fn registry() -> DeviceRegistry {
        DeviceRegistry::new("FIXTURE-PC", None)
    }

    #[test]
    fn local_device_is_a_trusted_online_source_that_cannot_be_removed() {
        let mut r = registry();
        let local = &r.devices()[0];
        assert_eq!(local.device.role, DeviceRole::Source);
        assert_eq!(local.device.status, ConnectionStatus::Online);
        assert_eq!(local.device.trust, TrustState::Trusted);
        let id = local.device.id.clone();
        assert_eq!(r.remove(&id), Err(DeviceRegistryError::LocalDevice));
        assert_eq!(r.devices().len(), 1);
    }

    #[test]
    fn a_pairing_trusts_the_device_and_keeps_only_a_usable_address() {
        let mut r = registry();
        let id = DeviceId::new("ab12").expect("id");
        let ip = Ipv4Addr::new(192, 168, 1, 30);
        r.pair(id.clone(), "Laptop", Some(ip), DeviceRole::Source)
            .expect("paired");
        let stored = r.get(&id).expect("stored");
        assert_eq!(stored.device.trust, TrustState::Trusted);
        assert_eq!(stored.device.status, ConnectionStatus::Offline);
        assert_eq!(stored.address, Some(ip));

        // Paired again: renamed, the role kept, and the address not lost.
        r.pair(
            id.clone(),
            "Work laptop",
            Some(Ipv4Addr::LOCALHOST),
            DeviceRole::Destination,
        )
        .expect("paired again");
        let stored = r.get(&id).expect("stored");
        assert_eq!(stored.device.name, "Work laptop");
        assert_eq!(stored.device.role, DeviceRole::Source);
        assert_eq!(stored.address, Some(ip));
        assert_eq!(r.devices().len(), 2);

        let this = r.devices()[0].device.id.clone();
        assert_eq!(
            r.pair(this, "Me", None, DeviceRole::Source),
            Err(DeviceRegistryError::LocalDevice)
        );
    }

    /// The store refuses two devices at one address.
    #[test]
    fn a_pairing_never_leaves_two_devices_at_one_address() {
        let mut r = registry();
        let ip = Ipv4Addr::new(192, 168, 1, 30);
        r.add_manual(manual("Old PC", "192.168.1.30", DeviceRole::Destination))
            .expect("added");
        let id = DeviceId::new("ab12").expect("id");
        r.pair(id.clone(), "Laptop", Some(ip), DeviceRole::Source)
            .expect("paired");
        assert_eq!(r.devices().len(), 2, "the entry became the device");
        let stored = r.get(&id).expect("stored");
        assert_eq!(stored.device.trust, TrustState::Trusted);
        assert_eq!(stored.device.role, DeviceRole::Destination);
        assert_eq!(stored.device.name, "Laptop");

        // The address moved to another computer: the older one stays, without it.
        let other = DeviceId::new("cd34").expect("id");
        r.pair(other.clone(), "Desktop", Some(ip), DeviceRole::Source)
            .expect("paired");
        assert_eq!(r.get(&id).expect("kept").address, None);
        assert_eq!(r.get(&other).expect("stored").address, Some(ip));
    }

    #[test]
    fn manual_device_starts_untrusted_and_offline() {
        let mut r = registry();
        let id = r
            .add_manual(manual(
                " NEW-PC ",
                " 192.168.1.40 ",
                DeviceRole::Destination,
            ))
            .expect("valid entry");
        let d = r.get(&id).expect("registered");
        assert_eq!(d.device.name, "NEW-PC");
        assert_eq!(d.address, Some(Ipv4Addr::new(192, 168, 1, 40)));
        assert_eq!(d.device.trust, TrustState::Untrusted);
        assert_eq!(d.device.status, ConnectionStatus::Offline);
        // Coming online does not make it usable: it is still unpaired.
        r.set_status(&id, ConnectionStatus::Online).expect("known");
        assert_eq!(r.available_destinations().count(), 0);
    }

    #[test]
    fn invalid_entries_are_rejected() {
        let mut r = registry();
        assert_eq!(
            r.add_manual(manual(" ", "10.0.0.1", DeviceRole::Source)),
            Err(DeviceRegistryError::BlankName)
        );
        for address in [
            "",
            "10.0.0",
            "10.0.0.256",
            "a.b.c.d",
            "10.0.0.1:80",
            "::1",
            "127.0.0.1",
            "127.8.9.10",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.251",
        ] {
            assert_eq!(
                r.add_manual(manual("X", address, DeviceRole::Source)),
                Err(DeviceRegistryError::InvalidAddress),
                "{address}"
            );
        }
        assert_eq!(
            r.add_manual(manual("X", "10.0.0.1", DeviceRole::Storage)),
            Err(DeviceRegistryError::UnsupportedRole(DeviceRole::Storage))
        );
        r.add_manual(manual("A", "10.0.0.1", DeviceRole::Source))
            .expect("first");
        r.add_manual(manual("Cable", "169.254.10.2", DeviceRole::Destination))
            .expect("link-local is a direct cable");
        assert_eq!(
            r.add_manual(manual("B", "10.0.0.1", DeviceRole::Destination)),
            Err(DeviceRegistryError::DuplicateAddress(Ipv4Addr::new(
                10, 0, 0, 1
            )))
        );
        assert_eq!(r.devices().len(), 3);
    }

    #[test]
    fn ids_are_unique_and_removal_is_explicit() {
        let mut r = registry();
        let a = r
            .add_manual(manual("A", "10.0.0.1", DeviceRole::Source))
            .expect("valid");
        let b = r
            .add_manual(manual("B", "10.0.0.2", DeviceRole::Source))
            .expect("valid");
        assert_ne!(a, b);
        let removed = r.remove(&a).expect("known");
        assert_eq!(removed.device.name, "A");
        assert!(r.get(&a).is_none());
        // A device added after a removal never reuses an id.
        let c = r
            .add_manual(manual("C", "10.0.0.1", DeviceRole::Source))
            .expect("address free again");
        assert_ne!(c, a);
        assert_ne!(c, b);
        assert_eq!(r.remove(&a), Err(DeviceRegistryError::NotFound(a.clone())));
        assert_eq!(
            r.set_status(&a, ConnectionStatus::Online),
            Err(DeviceRegistryError::NotFound(a))
        );
    }

    #[test]
    fn only_online_trusted_destinations_are_available() {
        let mut r = registry();
        // The local device is a source, so it is never a destination.
        assert_eq!(r.available_destinations().count(), 0);
        let mut trusted_destination = r.devices()[0].clone();
        trusted_destination.device.id = DeviceId::new("paired-1").expect("id");
        trusted_destination.device.role = DeviceRole::Destination;
        r.devices.push(trusted_destination);
        assert_eq!(r.available_destinations().count(), 1);
        let id = DeviceId::new("paired-1").expect("id");
        r.set_status(&id, ConnectionStatus::Offline).expect("known");
        assert_eq!(r.available_destinations().count(), 0);
    }

    #[test]
    fn connection_kind_is_kept() {
        let mut r = registry();
        let kinds = [
            ConnectionKind::Lan,
            ConnectionKind::WiFi,
            ConnectionKind::Direct,
            ConnectionKind::NetworkDrive,
        ];
        for (n, kind) in kinds.into_iter().enumerate() {
            let id = r
                .add_manual(ManualDevice {
                    connection: kind,
                    ..manual("X", &format!("10.0.1.{n}"), DeviceRole::Source)
                })
                .expect("valid");
            assert_eq!(r.get(&id).and_then(|d| d.connection), Some(kind));
        }
    }

    #[test]
    fn capabilities_are_recorded_per_device() {
        let mut r = registry();
        let id = r
            .add_manual(manual("A", "10.0.0.1", DeviceRole::Source))
            .expect("valid");
        let caps = DeviceCapabilities {
            os: "Windows".to_owned(),
            os_build: None,
            cpu: None,
            memory_bytes: Some(16),
            gpu: None,
            disks: vec![],
            agent_version: None,
        };
        r.record_capabilities(&id, caps.clone()).expect("known");
        assert_eq!(r.get(&id).and_then(|d| d.capabilities.clone()), Some(caps));
        assert_eq!(r.devices()[0].capabilities, None);
    }
}
