//! The device registry's file (`ROADMAP.md` item 4, Device persistence): the devices
//! MigrateX knows about survive a restart.
//!
//! The file holds only remote devices and the manual-id counter. This computer is
//! rebuilt at every start (`DeviceRegistry::new`); a stored `local` entry would be
//! another machine's identity and is refused. A stored device keeps its recorded
//! trust and status verbatim: persistence records what was known, it never grants
//! trust (`SECURITY.md` §5.2), only pairing does. The status is history, though: the
//! registry starts every loaded device Offline, and only a probe sets it Online
//! (`connection_monitor`).
//!
//! The file is read strictly: a missing field, a wrong type, an unknown label, a
//! duplicate id or address, an unusable address, or a counter behind a stored id is
//! a [`DeviceStoreError::Corrupt`] for the whole file. Nothing is defaulted or
//! skipped: a half-loaded device list would look complete. A failed load leaves the
//! file in place; replacing it is an explicit step for the wiring, after the error
//! is reported, so a broken file never silently destroys the user's device list.
//! The first run has no file and loads nothing ([`DeviceStore::load`] returns
//! `Ok(None)`).

use std::fmt;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::application::services::device_registry::{
    ConnectionKind, DeviceRegistry, RegisteredDevice,
};
use crate::domain::entities::device::{ConnectionStatus, Device, DeviceId, DeviceRole, TrustState};
use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
use crate::infrastructure::persistence::write_atomic;

const FILE_NAME: &str = "devices.json";
const VERSION: u64 = 1;
const LOCAL_ID: &str = "local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceStoreError {
    /// Reading or writing the file failed; the source error is kept.
    Io(String),
    /// The file is not valid JSON.
    NotJson,
    /// The file is JSON but not a version this build reads, or not an object.
    /// A higher version means the file was written by a newer build.
    UnknownVersion(Option<Value>),
    /// The file breaks one of the rules in the module comment. Nothing was loaded.
    Corrupt(String),
}

impl fmt::Display for DeviceStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the device file cannot be used: {e}"),
            Self::NotJson => f.write_str("the device file is not valid JSON"),
            Self::UnknownVersion(version) => write!(
                f,
                "the device file is not a version this build reads: {version:?}"
            ),
            Self::Corrupt(why) => write!(f, "the device file is not usable: {why}"),
        }
    }
}

impl std::error::Error for DeviceStoreError {}

impl From<std::io::Error> for DeviceStoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// The stored parts of a registry, loaded from [`DeviceStore::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDevices {
    pub devices: Vec<RegisteredDevice>,
    /// The counter `DeviceRegistry::add_manual` continues from.
    pub next_manual: u64,
}

/// Reads and writes the registry's file in `folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceStore {
    path: PathBuf,
}

impl DeviceStore {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            path: folder.into().join(FILE_NAME),
        }
    }

    /// The file's path, for error messages and the wiring.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes every remote device and the manual-id counter. This computer is not
    /// stored (see the module comment).
    pub fn save(&self, registry: &DeviceRegistry) -> Result<(), DeviceStoreError> {
        let devices: Vec<Value> = registry
            .devices()
            .iter()
            .filter(|d| d.device.id.as_str() != LOCAL_ID)
            .map(encode_device)
            .collect();
        let file = serde_json::json!({
            "version": VERSION,
            "next_manual": registry.next_manual(),
            "devices": devices,
        });
        write_atomic(&self.path, file.to_string().as_bytes())?;
        Ok(())
    }

    /// Reads the file: `Ok(None)` on the first run, when it does not exist. A corrupt
    /// file is an error and stays in place (see the module comment).
    pub fn load(&self) -> Result<Option<StoredDevices>, DeviceStoreError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            // The first run has no file; anything else is a real read error.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        decode(&text).map(Some)
    }
}

fn encode_device(stored: &RegisteredDevice) -> Value {
    let device = &stored.device;
    serde_json::json!({
        "id": device.id.as_str(),
        "name": device.name,
        "role": match device.role {
            DeviceRole::Source => "source",
            DeviceRole::Destination => "destination",
            DeviceRole::Storage => "storage",
        },
        "status": match device.status {
            ConnectionStatus::Online => "online",
            ConnectionStatus::Offline => "offline",
        },
        "trust": match device.trust {
            TrustState::Trusted => "trusted",
            TrustState::Untrusted => "untrusted",
        },
        "address": stored.address,
        "connection": stored.connection.map(|kind| match kind {
            ConnectionKind::Lan => "lan",
            ConnectionKind::WiFi => "wifi",
            ConnectionKind::Direct => "direct",
            ConnectionKind::NetworkDrive => "network-drive",
        }),
        "capabilities": stored.capabilities.as_ref().map(|c| serde_json::json!({
            "os": c.os,
            "os_build": c.os_build,
            "cpu": c.cpu,
            "memory_bytes": c.memory_bytes,
            "gpu": c.gpu,
            "agent_version": c.agent_version,
            "disks": c.disks.iter().map(|d| serde_json::json!({
                "name": d.name,
                "kind": match d.kind {
                    DiskKind::Ssd => "ssd",
                    DiskKind::Hdd => "hdd",
                    DiskKind::Unknown => "unknown",
                },
                "capacity_bytes": d.capacity_bytes,
                "used_bytes": d.used_bytes,
                "system": d.system,
            })).collect::<Vec<_>>(),
        })),
    })
}

fn decode(text: &str) -> Result<StoredDevices, DeviceStoreError> {
    let value: Value = serde_json::from_str(text).map_err(|_| DeviceStoreError::NotJson)?;
    let object = value
        .as_object()
        .ok_or(DeviceStoreError::UnknownVersion(None))?;
    if object.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(DeviceStoreError::UnknownVersion(
            object.get("version").cloned(),
        ));
    }
    let next_manual = require_u64(object, "next_manual")?;
    let entries = require_array(object, "devices")?;
    let mut devices = Vec::new();
    for entry in entries {
        devices.push(decode_device(entry)?);
    }
    validate(&devices, next_manual)?;
    Ok(StoredDevices {
        devices,
        next_manual,
    })
}

/// The whole-file rules from the module comment, checked before anything is loaded.
fn validate(devices: &[RegisteredDevice], next_manual: u64) -> Result<(), DeviceStoreError> {
    let corrupt = |why: String| Err(DeviceStoreError::Corrupt(why));
    for device in devices {
        let id = &device.device.id;
        if id.as_str() == LOCAL_ID {
            return corrupt(format!(
                "{} is this computer's id, which is never stored",
                id.as_str()
            ));
        }
        if let Some(address) = device.address
            && let Err(why) = usable_address(address)
        {
            return corrupt(format!("{} has an unusable address: {why}", id.as_str()));
        }
        if device.device.name.trim().is_empty() {
            return corrupt(format!("{} has a blank name", id.as_str()));
        }
    }
    for (index, device) in devices.iter().enumerate() {
        if devices[..index]
            .iter()
            .any(|other| other.device.id == device.device.id)
        {
            return corrupt(format!(
                "{} appears more than once",
                device.device.id.as_str()
            ));
        }
    }
    let mut addresses: Vec<Ipv4Addr> = Vec::new();
    for device in devices {
        if let Some(address) = device.address {
            if addresses.contains(&address) {
                return corrupt(format!("{address} is registered more than once"));
            }
            addresses.push(address);
        }
    }
    for device in devices {
        if let Some(counter) = manual_number(device.device.id.as_str())
            && next_manual <= counter
        {
            return corrupt(format!(
                "the id counter ({next_manual}) is behind {}, which would reuse an id",
                device.device.id.as_str()
            ));
        }
    }
    Ok(())
}

/// The address rules a manual entry must pass (`parse_manual_address`), which a
/// stored address must also satisfy: it was entered the same way. Link-local stays
/// allowed for direct cables.
fn usable_address(address: Ipv4Addr) -> Result<(), &'static str> {
    if address.is_loopback() {
        Err("loopback is this computer")
    } else if address.is_unspecified() {
        Err("the unspecified address")
    } else if address.is_broadcast() {
        Err("the broadcast address")
    } else if address.is_multicast() {
        Err("a multicast address")
    } else {
        Ok(())
    }
}

/// The `N` of a stored `manual-N` id, if it is one.
fn manual_number(id: &str) -> Option<u64> {
    id.strip_prefix("manual-")?.parse().ok()
}

fn decode_device(entry: &Value) -> Result<RegisteredDevice, DeviceStoreError> {
    let object = entry.as_object().ok_or_else(corrupt_entry)?;
    let id = require_string(object, "id")?;
    let id_kind = || format!("id {id:?}");
    if id.trim().is_empty() {
        return Err(corrupt_entry());
    }
    let name = require_string(object, "name")?;
    let role = decode_role(&require_string(object, "role")?, id_kind)?;
    let status = decode_status(&require_string(object, "status")?, id_kind)?;
    let trust = decode_trust(&require_string(object, "trust")?, id_kind)?;
    let address = match object.get("address") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => match text.parse() {
            Ok(address) => Some(address),
            Err(_) => {
                return Err(DeviceStoreError::Corrupt(format!(
                    "{id} has an unusable address: {text:?}"
                )));
            }
        },
        Some(_) => {
            return Err(DeviceStoreError::Corrupt(format!(
                "{}: address is not a string",
                id_kind()
            )));
        }
    };
    let connection = match object.get("connection") {
        None | Some(Value::Null) => None,
        Some(kind) => Some(match kind.as_str() {
            Some("lan") => ConnectionKind::Lan,
            Some("wifi") => ConnectionKind::WiFi,
            Some("direct") => ConnectionKind::Direct,
            Some("network-drive") => ConnectionKind::NetworkDrive,
            _ => {
                return Err(DeviceStoreError::Corrupt(format!(
                    "{}: unknown connection",
                    id_kind()
                )));
            }
        }),
    };
    let capabilities = match object.get("capabilities") {
        None | Some(Value::Null) => None,
        Some(value) => Some(decode_capabilities(value, id_kind)?),
    };
    Ok(RegisteredDevice {
        device: Device {
            id: DeviceId::new(&id).ok_or_else(corrupt_entry)?,
            name,
            role,
            status,
            trust,
        },
        address,
        connection,
        capabilities,
    })
}

fn decode_role(label: &str, id_kind: impl Fn() -> String) -> Result<DeviceRole, DeviceStoreError> {
    Ok(match label {
        "source" => DeviceRole::Source,
        "destination" => DeviceRole::Destination,
        "storage" => DeviceRole::Storage,
        _ => {
            return Err(DeviceStoreError::Corrupt(format!(
                "{}: unknown role {label:?}",
                id_kind()
            )));
        }
    })
}

fn decode_status(
    label: &str,
    id_kind: impl Fn() -> String,
) -> Result<ConnectionStatus, DeviceStoreError> {
    Ok(match label {
        "online" => ConnectionStatus::Online,
        "offline" => ConnectionStatus::Offline,
        _ => {
            return Err(DeviceStoreError::Corrupt(format!(
                "{}: unknown status {label:?}",
                id_kind()
            )));
        }
    })
}

fn decode_trust(label: &str, id_kind: impl Fn() -> String) -> Result<TrustState, DeviceStoreError> {
    Ok(match label {
        "trusted" => TrustState::Trusted,
        "untrusted" => TrustState::Untrusted,
        _ => {
            return Err(DeviceStoreError::Corrupt(format!(
                "{}: unknown trust {label:?}",
                id_kind()
            )));
        }
    })
}

fn decode_capabilities(
    value: &Value,
    id_kind: impl Fn() -> String,
) -> Result<DeviceCapabilities, DeviceStoreError> {
    let object = value.as_object().ok_or_else(|| {
        DeviceStoreError::Corrupt(format!("{}: capabilities are not an object", id_kind()))
    })?;
    let disks = require_array(object, "disks")?
        .iter()
        .map(|disk| {
            let disk = disk.as_object().ok_or_else(|| {
                DeviceStoreError::Corrupt(format!("{}: a disk is not an object", id_kind()))
            })?;
            let kind = match require_string(disk, "kind")?.as_str() {
                "ssd" => DiskKind::Ssd,
                "hdd" => DiskKind::Hdd,
                "unknown" => DiskKind::Unknown,
                other => {
                    return Err(DeviceStoreError::Corrupt(format!(
                        "{}: unknown disk kind {other:?}",
                        id_kind()
                    )));
                }
            };
            Ok(Disk {
                name: require_string(disk, "name")?,
                kind,
                capacity_bytes: require_u64(disk, "capacity_bytes")?,
                used_bytes: require_u64(disk, "used_bytes")?,
                system: disk.get("system").and_then(Value::as_bool).ok_or_else(|| {
                    DeviceStoreError::Corrupt("system is not true or false".to_owned())
                })?,
            })
        })
        .collect::<Result<Vec<_>, DeviceStoreError>>()?;
    Ok(DeviceCapabilities {
        os: require_string(object, "os")?,
        os_build: optional_string(object, "os_build")?,
        cpu: optional_string(object, "cpu")?,
        memory_bytes: optional_u64(object, "memory_bytes")?,
        gpu: optional_string(object, "gpu")?,
        agent_version: optional_string(object, "agent_version")?,
        disks,
    })
}

fn corrupt_entry() -> DeviceStoreError {
    DeviceStoreError::Corrupt("an entry is not the stored form".to_owned())
}

fn require_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<String, DeviceStoreError> {
    match object.get(key) {
        Some(Value::String(text)) => Ok(text.clone()),
        other => Err(DeviceStoreError::Corrupt(format!(
            "{key} is missing or not a string: {other:?}"
        ))),
    }
}

fn optional_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<String>, DeviceStoreError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        other => Err(DeviceStoreError::Corrupt(format!(
            "{key} is not a string or null: {other:?}"
        ))),
    }
}

fn require_u64(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<u64, DeviceStoreError> {
    match object.get(key) {
        Some(value @ Value::Number(_)) => value
            .as_u64()
            .ok_or_else(|| DeviceStoreError::Corrupt(format!("{key} is not a whole number"))),
        other => Err(DeviceStoreError::Corrupt(format!(
            "{key} is missing or not a number: {other:?}"
        ))),
    }
}

fn optional_u64(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<u64>, DeviceStoreError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value @ Value::Number(_)) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| DeviceStoreError::Corrupt(format!("{key} is not a whole number"))),
        other => Err(DeviceStoreError::Corrupt(format!(
            "{key} is not a number or null: {other:?}"
        ))),
    }
}

fn require_array<'a>(
    object: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a Vec<Value>, DeviceStoreError> {
    match object.get(key) {
        Some(Value::Array(entries)) => Ok(entries),
        other => Err(DeviceStoreError::Corrupt(format!(
            "{key} is missing or not a list: {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::device_registry::{DeviceRegistryError, ManualDevice};
    use std::fs;
    use std::net::Ipv4Addr;

    fn fresh_registry() -> DeviceRegistry {
        DeviceRegistry::new("PC1", None)
    }

    fn manual(name: &str, ip: &str, role: DeviceRole) -> ManualDevice {
        ManualDevice {
            name: name.to_owned(),
            address: ip.to_owned(),
            connection: ConnectionKind::Lan,
            role,
        }
    }

    fn capabilities(os: &str) -> DeviceCapabilities {
        DeviceCapabilities {
            os: os.to_owned(),
            os_build: Some("22631.2861".to_owned()),
            cpu: Some("AMD Ryzen 7 5800X".to_owned()),
            memory_bytes: Some(34_359_738_368),
            gpu: Some("NVIDIA GeForce RTX 3070".to_owned()),
            agent_version: Some("0.9.0".to_owned()),
            disks: vec![
                Disk {
                    name: "C:".to_owned(),
                    kind: DiskKind::Ssd,
                    capacity_bytes: 1_000_204_886_016,
                    used_bytes: 619_813_163_008,
                    system: true,
                },
                Disk {
                    name: "D:".to_owned(),
                    kind: DiskKind::Hdd,
                    capacity_bytes: 4_000_786_153_472,
                    used_bytes: 2_912_045_457_408,
                    system: false,
                },
            ],
        }
    }

    fn offline(
        name: &str,
        id: u64,
        address: Ipv4Addr,
        connection: ConnectionKind,
    ) -> RegisteredDevice {
        RegisteredDevice {
            device: Device {
                id: DeviceId::new(format!("manual-{id}")).expect("id"),
                name: name.to_owned(),
                role: DeviceRole::Destination,
                status: ConnectionStatus::Offline,
                trust: TrustState::Untrusted,
            },
            address: Some(address),
            connection: Some(connection),
            capabilities: None,
        }
    }

    #[test]
    fn roundtrips_devices_with_capabilities() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let mut registry = fresh_registry();
        let added = registry
            .add_manual(manual("STUDIO-PC", "192.168.1.60", DeviceRole::Destination))
            .expect("add");
        registry
            .set_status(&added, ConnectionStatus::Online)
            .expect("status");
        registry
            .record_capabilities(&added, capabilities("Windows 10 Pro 22H2"))
            .expect("capabilities");

        store.save(&registry).expect("save");
        let loaded = store.load().expect("load").expect("file exists");

        assert_eq!(loaded.next_manual, 2);
        let mut reloaded = fresh_registry();
        reloaded
            .load_stored(loaded.devices, loaded.next_manual)
            .expect("load");
        // The file keeps the status; a load does not believe it.
        registry
            .set_status(&added, ConnectionStatus::Offline)
            .expect("status");
        assert_eq!(reloaded, registry);
    }

    #[test]
    fn roundtrips_every_connection_kind() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let mut registry = fresh_registry();
        for (name, ip, role, connection) in [
            (
                "LAN-PC",
                "192.168.1.10",
                DeviceRole::Source,
                ConnectionKind::Lan,
            ),
            (
                "WIFI-PC",
                "192.168.1.11",
                DeviceRole::Destination,
                ConnectionKind::WiFi,
            ),
            (
                "CABLE-PC",
                "192.168.1.12",
                DeviceRole::Destination,
                ConnectionKind::Direct,
            ),
            (
                "NAS",
                "192.168.1.13",
                DeviceRole::Destination,
                ConnectionKind::NetworkDrive,
            ),
        ] {
            registry
                .add_manual(ManualDevice {
                    name: name.to_owned(),
                    address: ip.to_owned(),
                    connection,
                    role,
                })
                .expect("add");
        }

        store.save(&registry).expect("save");
        let loaded = store.load().expect("load").expect("file exists");
        let kinds: Vec<_> = loaded.devices.iter().map(|d| d.connection).collect();
        assert_eq!(
            kinds,
            vec![
                Some(ConnectionKind::Lan),
                Some(ConnectionKind::WiFi),
                Some(ConnectionKind::Direct),
                Some(ConnectionKind::NetworkDrive),
            ]
        );
        let mut reloaded = fresh_registry();
        reloaded
            .load_stored(loaded.devices, loaded.next_manual)
            .expect("load");
        assert_eq!(reloaded, registry);
    }

    #[test]
    fn the_first_run_has_no_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        assert_eq!(store.load().expect("load"), None);
    }

    #[test]
    fn this_computer_is_not_stored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let registry = fresh_registry();
        store.save(&registry).expect("save");
        let text = fs::read_to_string(store.path()).expect("read");
        assert!(!text.contains("PC1"), "the local device's name stays out");
        assert_eq!(
            fs::read_dir(store.path().parent().expect("folder"))
                .expect("dir")
                .count(),
            1
        );
    }

    #[test]
    fn a_corrupt_file_is_an_error_and_stays_in_place() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(store.path(), "{\"version\":1,\"next_manual\":1,\"dev").expect("write");
        let error = store.load().expect_err("corrupt");
        assert!(matches!(error, DeviceStoreError::NotJson), "{error}");
        assert_eq!(
            fs::read_to_string(store.path()).expect("file kept"),
            "{\"version\":1,\"next_manual\":1,\"dev"
        );
    }

    #[test]
    fn a_higher_version_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(
            store.path(),
            "{\"version\":2,\"next_manual\":1,\"devices\":[]}",
        )
        .expect("write");
        let error = store.load().expect_err("version");
        assert!(
            matches!(error, DeviceStoreError::UnknownVersion(Some(_))),
            "{error}"
        );
    }

    #[test]
    fn a_stored_local_id_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(
            store.path(),
            "{\"version\":1,\"next_manual\":1,\"devices\":[{\"id\":\"local\",\"name\":\"Other PC\",\"role\":\"source\",\"status\":\"offline\",\"trust\":\"untrusted\",\"address\":null,\"connection\":null,\"capabilities\":null}]}",
        )
        .expect("write");
        let error = store.load().expect_err("local id");
        assert!(error.to_string().contains("never stored"), "{error}");
    }

    #[test]
    fn an_unknown_label_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(
            store.path(),
            "{\"version\":1,\"next_manual\":1,\"devices\":[{\"id\":\"manual-1\",\"name\":\"X\",\"role\":\"mirror\",\"status\":\"offline\",\"trust\":\"untrusted\",\"address\":null,\"connection\":null,\"capabilities\":null}]}",
        )
        .expect("write");
        let error = store.load().expect_err("unknown role");
        assert!(error.to_string().contains("unknown role"), "{error}");
    }

    #[test]
    fn a_duplicate_address_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let device = |id: &str| {
            serde_json::json!({
                "id": id,
                "name": "X",
                "role": "destination",
                "status": "offline",
                "trust": "untrusted",
                "address": "192.168.1.10",
                "connection": null,
                "capabilities": null,
            })
        };
        fs::write(
            store.path(),
            serde_json::json!({"version":1,"next_manual":3,"devices":[device("manual-1"), device("manual-2")]})
                .to_string(),
        )
        .expect("write");
        let error = store.load().expect_err("duplicate address");
        assert!(error.to_string().contains("192.168.1.10"), "{error}");
    }

    #[test]
    fn a_counter_behind_a_stored_id_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(
            store.path(),
            "{\"version\":1,\"next_manual\":1,\"devices\":[{\"id\":\"manual-1\",\"name\":\"X\",\"role\":\"destination\",\"status\":\"offline\",\"trust\":\"untrusted\",\"address\":null,\"connection\":null,\"capabilities\":null}]}",
        )
        .expect("write");
        let error = store.load().expect_err("counter");
        assert!(error.to_string().contains("would reuse"), "{error}");
    }

    #[test]
    fn a_loopback_address_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        fs::write(
            store.path(),
            "{\"version\":1,\"next_manual\":1,\"devices\":[{\"id\":\"manual-1\",\"name\":\"X\",\"role\":\"destination\",\"status\":\"offline\",\"trust\":\"untrusted\",\"address\":\"127.0.0.1\",\"connection\":null,\"capabilities\":null}]}",
        )
        .expect("write");
        let error = store.load().expect_err("loopback");
        assert!(error.to_string().contains("loopback"), "{error}");
    }

    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let registry = fresh_registry();
        store.save(&registry).expect("first save");
        // A directory at the target's path blocks the rename.
        fs::remove_file(store.path()).expect("remove");
        fs::create_dir(store.path()).expect("block");
        assert!(store.save(&registry).is_err());
        assert!(store.path().is_dir(), "the blocked target is untouched");
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
    }

    #[test]
    fn restart_does_not_reuse_a_removed_manual_id() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let mut registry = fresh_registry();
        for (name, ip, role) in [
            ("ONE", "192.168.1.1", DeviceRole::Source),
            ("TWO", "192.168.1.2", DeviceRole::Destination),
            ("THREE", "192.168.1.3", DeviceRole::Destination),
        ] {
            registry.add_manual(manual(name, ip, role)).expect("add");
        }
        let third = registry.devices()[3].device.id.clone();
        registry.remove(&third).expect("remove");
        store.save(&registry).expect("save");

        // The restart: a fresh registry, then the file.
        let loaded = store.load().expect("load").expect("file exists");
        let mut restarted = fresh_registry();
        restarted
            .load_stored(loaded.devices, loaded.next_manual)
            .expect("load");
        let added = restarted
            .add_manual(manual("NEW", "192.168.1.9", DeviceRole::Destination))
            .expect("add");
        assert_eq!(added.as_str(), "manual-4", "the removed id stays retired");
    }

    #[test]
    fn a_refused_load_leaves_the_registry_untouched() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DeviceStore::new(dir.path());
        let mut registry = fresh_registry();
        registry
            .add_manual(manual("KEEP", "192.168.1.1", DeviceRole::Destination))
            .expect("add");
        let before = registry.clone();

        let duplicate = offline(
            "DUP",
            9,
            "192.168.1.5".parse().expect("ip"),
            ConnectionKind::Direct,
        );
        let second = offline(
            "SECOND",
            10,
            "192.168.1.6".parse().expect("ip"),
            ConnectionKind::WiFi,
        );
        let error = registry
            .load_stored(
                vec![
                    duplicate,
                    offline(
                        "DUP",
                        9,
                        "192.168.1.6".parse().expect("ip"),
                        ConnectionKind::WiFi,
                    ),
                    second,
                ],
                11,
            )
            .expect_err("duplicate id in the file");
        assert!(
            matches!(error, DeviceRegistryError::DuplicateId(_)),
            "{error}"
        );
        assert_eq!(registry, before, "the refused file changed nothing");
        assert!(store.save(&registry).is_ok(), "the registry still saves");
    }
}
