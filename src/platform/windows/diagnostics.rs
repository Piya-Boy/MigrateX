//! System diagnostics for the local Windows device (`SPEC.md` §5, §6).
//!
//! Detected: physical memory, fixed drives, the CPU brand string (x86-64 only), and the
//! display adapters. Not yet detected, so left `None`: the OS build, which has no
//! documented user-mode source without an app manifest. The disk kind stays `Unknown`.

use crate::domain::entities::device_capabilities::{DeviceCapabilities, Disk, DiskKind};
use crate::domain::entities::scan_snapshot::Findings;
use crate::platform::abstraction::{PlatformCapability, PlatformError};

use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_MIRRORING_DRIVER, DISPLAY_DEVICE_PRIMARY_DEVICE,
};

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
/// volume never reports, counts as nothing used. `system` is the drive letter Windows
/// is installed on, `None` when it is not known.
pub fn to_disk(letter: char, capacity_bytes: u64, free_bytes: u64, system: Option<char>) -> Disk {
    Disk {
        name: format!("{letter}:"),
        kind: DiskKind::Unknown,
        capacity_bytes,
        used_bytes: capacity_bytes.saturating_sub(free_bytes),
        system: system.is_some_and(|s| s.eq_ignore_ascii_case(&letter)),
    }
}

/// The processor brand string from CPUID leaves `0x8000_0002` to `0x8000_0004`, as the
/// twelve EAX, EBX, ECX, EDX values in order. Each value holds four characters, lowest
/// byte first. The text ends at the first NUL and is trimmed; `None` when empty.
pub fn brand_string(words: &[u32; 12]) -> Option<String> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let brand = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
    (!brand.is_empty()).then_some(brand)
}

/// The processor brand string, when the processor reports one. Only read on x86-64;
/// other architectures leave the CPU undetected.
fn cpu_brand() -> Option<String> {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{__cpuid, __get_cpuid_max};
        const LAST_BRAND_LEAF: u32 = 0x8000_0004;
        let (max_extended_leaf, _) = __get_cpuid_max(0x8000_0000);
        if max_extended_leaf < LAST_BRAND_LEAF {
            return None;
        }
        let mut words = [0u32; 12];
        for (chunk, leaf) in words.chunks_exact_mut(4).zip(0x8000_0002..=LAST_BRAND_LEAF) {
            let result = __cpuid(leaf);
            chunk.copy_from_slice(&[result.eax, result.ebx, result.ecx, result.edx]);
        }
        brand_string(&words)
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        None
    }
}

/// The display adapter names, primary first, each once: an adapter is listed once per
/// display output. Mirroring pseudo-devices and empty names are skipped. `None` when
/// no adapter remains.
pub fn gpu_names(adapters: &[(String, u32)]) -> Option<String> {
    let mut real: Vec<&(String, u32)> = adapters
        .iter()
        .filter(|(name, flags)| {
            flags & DISPLAY_DEVICE_MIRRORING_DRIVER == 0 && !name.trim().is_empty()
        })
        .collect();
    // Stable: the primary adapter first, the rest in index order.
    real.sort_by_key(|(_, flags)| flags & DISPLAY_DEVICE_PRIMARY_DEVICE == 0);
    let mut names: Vec<&str> = Vec::new();
    for (name, _) in real {
        let name = name.trim();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

/// Collects what this slice detects. A fixed drive whose size cannot be read, such as a
/// locked BitLocker volume, is left out of the disks and reported as unreadable.
/// Network, removable, and optical drives are not queried, so a slow share cannot
/// stall diagnostics.
pub fn system_diagnostics() -> Result<Findings<DeviceCapabilities>, PlatformError> {
    let mask = system::logical_drive_mask().ok_or_else(|| PlatformError::Failed {
        capability: PlatformCapability::CollectDiagnostics,
        message: "Windows reported no logical drives".to_owned(),
    })?;
    let mut disks = Vec::new();
    // `C:`, as Windows sets it for every process.
    let system_drive = std::env::var("SystemDrive")
        .ok()
        .and_then(|d| d.chars().next());
    let mut unreadable = Vec::new();
    for letter in drive_letters(mask) {
        if !system::is_fixed(letter) {
            continue;
        }
        match system::space(letter) {
            Some((capacity, free)) => disks.push(to_disk(letter, capacity, free, system_drive)),
            None => unreadable.push(format!("the size of drive {letter}: could not be read")),
        }
    }
    let capabilities = DeviceCapabilities {
        os: "Windows".to_owned(),
        os_build: None,
        cpu: cpu_brand(),
        memory_bytes: system::total_memory_bytes(),
        gpu: gpu_names(&system::display_adapters()),
        disks,
        agent_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
    };
    Ok(Findings {
        found: capabilities,
        unreadable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packs `text` into CPUID words, four bytes each, lowest byte first, padded with NUL.
    fn words(text: &str) -> [u32; 12] {
        let mut bytes = [0u8; 48];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        let mut words = [0u32; 12];
        for (word, chunk) in words.iter_mut().zip(bytes.chunks_exact(4)) {
            *word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        words
    }

    #[test]
    fn brand_string_is_trimmed_and_ends_at_nul() {
        assert_eq!(
            brand_string(&words("      Fixture CPU @ 2.00GHz  ")).as_deref(),
            Some("Fixture CPU @ 2.00GHz")
        );
        assert_eq!(
            brand_string(&words("Fixture\0hidden")).as_deref(),
            Some("Fixture")
        );
        assert_eq!(brand_string(&[0; 12]), None);
        assert_eq!(brand_string(&words("    ")), None);
        // All 48 bytes used, no NUL.
        let full = "A".repeat(48);
        assert_eq!(brand_string(&words(&full)), Some(full));
    }

    #[test]
    fn gpu_names_skip_mirrors_and_duplicates_primary_first() {
        let adapter = |name: &str, flags| (name.to_owned(), flags);
        let adapters = [
            adapter("Fixture Discrete GPU", 0),
            adapter("Fixture Integrated GPU", DISPLAY_DEVICE_PRIMARY_DEVICE),
            adapter("Fixture Integrated GPU", 0),
            adapter("Fixture Mirror", DISPLAY_DEVICE_MIRRORING_DRIVER),
            adapter("  ", 0),
        ];
        assert_eq!(
            gpu_names(&adapters).as_deref(),
            Some("Fixture Integrated GPU, Fixture Discrete GPU")
        );
        assert_eq!(gpu_names(&[]), None);
        assert_eq!(
            gpu_names(&[adapter("Fixture Mirror", DISPLAY_DEVICE_MIRRORING_DRIVER)]),
            None
        );
    }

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
            to_disk('C', 1000, 250, Some('c')),
            Disk {
                name: "C:".to_owned(),
                kind: DiskKind::Unknown,
                capacity_bytes: 1000,
                used_bytes: 750,
                system: true,
            }
        );
        let other = to_disk('D', 100, 500, Some('C'));
        assert_eq!((other.used_bytes, other.system), (0, false));
        assert!(!to_disk('C', 100, 50, None).system);
    }

    /// Queries the real system, so it never runs by default. Run by hand:
    /// `cargo test host_diagnostics -- --ignored --nocapture`
    #[test]
    #[ignore = "queries the host system"]
    fn host_diagnostics_reports_memory_and_disks() {
        let findings = system_diagnostics().expect("diagnostics");
        eprintln!("{} unreadable drives", findings.unreadable.len());
        // Model names, not user data: compared by hand with Win32_Processor.Name and
        // Win32_VideoController.Name.
        eprintln!("cpu {:?}; gpu {:?}", findings.found.cpu, findings.found.gpu);
        let caps = findings.found;
        assert!(caps.memory_bytes.is_some_and(|m| m > 0));
        assert!(!caps.disks.is_empty());
        assert_eq!(caps.disks.iter().filter(|d| d.system).count(), 1);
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
