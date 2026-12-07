//! Read-only system information through `windows-sys`: physical memory and fixed
//! drives. One of the files allowed to contain `unsafe` code (ADR 0003, amended).
//! Every call here only queries; none changes the system (`SPEC.md` §6).
#![expect(
    unsafe_code,
    reason = "Win32 system information calls through windows-sys (ADR 0003)"
)]

use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

/// Installed physical memory in bytes (`MEMORYSTATUSEX::ullTotalPhys`). `None` if the
/// query fails.
pub fn total_memory_bytes() -> Option<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: `status` is a live, writable MEMORYSTATUSEX whose `dwLength` is set to
    // its size, as the API requires.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    (ok != 0).then_some(status.ullTotalPhys)
}

/// The bitmask of available drive letters (`GetLogicalDrives`). `None` if the call
/// fails, which it reports as 0.
pub fn logical_drive_mask() -> Option<u32> {
    // SAFETY: takes no arguments and only returns a value.
    let mask = unsafe { GetLogicalDrives() };
    (mask != 0).then_some(mask)
}

/// Whether the drive has fixed media (`DRIVE_FIXED`).
pub fn is_fixed(letter: char) -> bool {
    let root = root_path(letter);
    // SAFETY: `root` is a NUL-terminated root path with the required trailing backslash
    // and outlives the call.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    kind == DRIVE_FIXED
}

/// `(capacity, free)` in bytes as available to the current user, so both respect
/// per-user quotas. `None` if the query fails, for example on a locked volume.
pub fn space(letter: char) -> Option<(u64, u64)> {
    let root = root_path(letter);
    let mut free_to_caller: u64 = 0;
    let mut total_to_caller: u64 = 0;
    // SAFETY: `root` is a NUL-terminated path that outlives the call. The two out
    // pointers are live u64s; the third is null, which the API allows.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            root.as_ptr(),
            &mut free_to_caller,
            &mut total_to_caller,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some((total_to_caller, free_to_caller))
}

/// `C:\` as NUL-terminated UTF-16.
fn root_path(letter: char) -> Vec<u16> {
    format!("{letter}:\\")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_path_has_trailing_backslash_and_terminator() {
        assert_eq!(root_path('C'), [0x43, 0x3A, 0x5C, 0]);
    }
}
