//! System diagnostics for the local Windows device (`SPEC.md` §5, §6).
//!
//! Detected: physical memory and fixed drives. Not yet detected, so left `None`: the
//! OS build, CPU, and GPU (their documented user-mode sources are a follow-up).
//! The disk kind stays `Unknown`.

use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use super::system;

/// Drive letters in a `GetLogicalDrives` mask: bit 0 is `A`, bit 25 is `Z`.
pub fn drive_letters(mask: u32) -> Vec<char> {
    ('A'..='Z')
        .zip(0..26)
        .filter(|&(_, bit)| mask & (1 << bit) != 0)
        .map(|(letter, _)| letter)
        .collect()
}

/// A drive as a domain disk. A free size above the capacity, which a consistent
/// volume never reports, counts as nothing used.
pub fn to_disk(letter: char, capacity_bytes: u64, free_bytes: u64) -> Disk {
    Disk {
        name: format!("{letter}:"),
        kind: DiskKind::Unknown,
        capacity_bytes,
        used_bytes: capacity_bytes.saturating_sub(free_bytes),
    }
}

/// Collects what this slice detects. Fixed drives whose size cannot be read, such as
/// locked BitLocker volumes, are left out: they cannot hold migrated data now.
/// Network, removable, and optical drives are not queried, so a slow share cannot
/// stall diagnostics.
pub fn system_diagnostics() -> Result<DeviceCapabilities, PlatformError> {
    let mask = system::logical_drive_mask().ok_or_else(|| PlatformError::Failed {
        capability: PlatformCapability::CollectDiagnostics,
        message: "Windows reported no logical drives".to_owned(),
    })?;
    let disks = drive_letters(mask)
        .into_iter()
        .filter(|&letter| system::is_fixed(letter))
        .filter_map(|letter| {
            system::space(letter).map(|(capacity, free)| to_disk(letter, capacity, free))
        })
        .collect();
    Ok(DeviceCapabilities {
        os: "Windows".to_owned(),
        os_build: None,
        cpu: None,
        memory_bytes: system::total_memory_bytes(),
        gpu: None,
        disks,
        agent_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_bits_map_to_letters() {
        assert_eq!(drive_letters(0), Vec::<char>::new());
        assert_eq!(drive_letters(0b1), ['A']);
        assert_eq!(drive_letters(0b1100), ['C', 'D']);
        assert_eq!(drive_letters(1 << 25), ['Z']);
        // Bits above Z are not drive letters.
        assert_eq!(drive_letters(1 << 26 | 1 << 31), Vec::<char>::new());
    }

    #[test]
    fn disk_used_is_capacity_minus_free() {
        assert_eq!(
            to_disk('C', 1000, 250),
            Disk {
                name: "C:".to_owned(),
                kind: DiskKind::Unknown,
                capacity_bytes: 1000,
                used_bytes: 750,
            }
        );
        assert_eq!(to_disk('D', 100, 500).used_bytes, 0);
    }

    /// Queries the real system, so it never runs by default. Run by hand:
    /// `cargo test host_diagnostics -- --ignored --nocapture`
    #[test]
    #[ignore = "queries the host system"]
    fn host_diagnostics_reports_memory_and_disks() {
        let caps = system_diagnostics().expect("diagnostics");
        assert!(caps.memory_bytes.is_some_and(|m| m > 0));
        assert!(!caps.disks.is_empty());
        assert!(caps.disks.iter().all(|d| d.used_bytes <= d.capacity_bytes));
        eprintln!(
            "memory {:?} bytes; disks {:?}",
            caps.memory_bytes,
            caps.disks
                .iter()
                .map(|d| (&d.name, d.capacity_bytes, d.used_bytes))
                .collect::<Vec<_>>()
        );
    }
}
