//! What diagnostics detect about a device (`SPEC.md` §5 capability detection, §6 system
//! capabilities and available storage). Fields follow the Devices mockup fixtures.

/// Storage medium of a disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiskKind {
    Ssd,
    Hdd,
    Unknown,
}

/// A disk or volume, such as `C:`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub name: String,
    pub kind: DiskKind,
    pub capacity_bytes: u64,
    pub used_bytes: u64,
    /// Whether the operating system is installed on it.
    pub system: bool,
}

impl Disk {
    /// Free space. Zero if the reported usage exceeds the capacity.
    pub fn free_bytes(&self) -> u64 {
        self.capacity_bytes.saturating_sub(self.used_bytes)
    }

    /// Whether `bytes` fit in the free space.
    pub fn can_hold(&self, bytes: u64) -> bool {
        bytes <= self.free_bytes()
    }
}

/// Detected capabilities of a device. `None` fields were not detected; they are not
/// guessed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCapabilities {
    /// Such as "Windows 11 Pro 23H2".
    pub os: String,
    pub os_build: Option<String>,
    pub cpu: Option<String>,
    pub memory_bytes: Option<u64>,
    /// Display adapter names, primary first. A GPU that drives no display may be
    /// missing.
    pub gpu: Option<String>,
    pub disks: Vec<Disk>,
    /// Version of the MigrateX agent, if one runs on the device.
    pub agent_version: Option<String>,
}

impl DeviceCapabilities {
    /// The disk with this name, compared without letter case (`c:` is `C:`).
    pub fn disk(&self, name: &str) -> Option<&Disk> {
        self.disks
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn disk(name: &str, capacity: u64, used: u64) -> Disk {
        Disk {
            name: name.to_owned(),
            kind: DiskKind::Ssd,
            capacity_bytes: capacity,
            used_bytes: used,
            system: false,
        }
    }

    #[test]
    fn free_space_and_fit() {
        let d = disk("C:", 512 * GIB, 318 * GIB);
        assert_eq!(d.free_bytes(), 194 * GIB);
        assert!(d.can_hold(194 * GIB));
        assert!(!d.can_hold(194 * GIB + 1));
    }

    #[test]
    fn inconsistent_usage_means_no_free_space() {
        let d = disk("D:", 10, 11);
        assert_eq!(d.free_bytes(), 0);
        assert!(d.can_hold(0));
        assert!(!d.can_hold(1));
    }

    #[test]
    fn disk_lookup_ignores_case() {
        let caps = DeviceCapabilities {
            os: "Fixture OS".to_owned(),
            os_build: None,
            cpu: None,
            memory_bytes: None,
            gpu: None,
            disks: vec![disk("C:", 1, 0), disk("D:", 2, 0)],
            agent_version: None,
        };
        assert_eq!(caps.disk("d:").map(|d| d.capacity_bytes), Some(2));
        assert_eq!(caps.disk("E:"), None);
    }
}
