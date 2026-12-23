//! System information through `windows-sys`: physical memory, fixed drives, display
//! adapters, the documents folder, and local time. One of the files allowed to contain `unsafe` code (ADR 0003,
//! amended). Every call here only queries (`SPEC.md` §6), except the one broadcast
//! that tells running programs the environment changed after a restore (ADR 0005),
//! and the folder dialog, which asks the user.
#![expect(
    unsafe_code,
    reason = "Win32 system information calls through windows-sys (ADR 0003)"
)]

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::SystemInformation::{
    ComputerNamePhysicalDnsHostname, GetComputerNameExW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

use crate::platform::abstraction::LocalTime;
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, FOLDERID_Documents, GPFIDL_DEFAULT,
    SHBrowseForFolderW, SHGetKnownFolderPath, SHGetPathFromIDListEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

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

/// The longest path Windows allows, in UTF-16 units with the NUL.
const LONG_PATH: usize = 32_768;

/// The system's folder dialog, on the calling thread, which waits for the user. `None`
/// when the user cancels, or picks something that is not a folder on a drive or share.
/// `SHBrowseForFolderW` rather than `IFileDialog`: the latter is a COM interface, which
/// `windows-sys` does not offer.
pub fn choose_folder(title: &str) -> Result<Option<PathBuf>, String> {
    // SAFETY: no reserved pointer. The new dialog style needs a single-threaded
    // apartment, so this fails on a thread that joined the multithreaded one.
    let started = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    if started < 0 {
        return Err(format!("the folder dialog cannot start ({started:#010x})"));
    }
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let mut name = [0u16; 260];
    let ask = BROWSEINFOW {
        // The window the user just used, so the dialog does not open behind it.
        // SAFETY: the call has no preconditions.
        hwndOwner: unsafe { GetForegroundWindow() },
        pszDisplayName: name.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
        ..BROWSEINFOW::default()
    };
    // SAFETY: `ask` points at buffers that outlive the call; `name` holds MAX_PATH
    // units, as the API assumes.
    let picked = unsafe { SHBrowseForFolderW(&ask) };
    let folder = (!picked.is_null())
        .then(|| {
            let mut path = vec![0u16; LONG_PATH];
            // SAFETY: `picked` came from the dialog; the buffer and its length match.
            let ok = unsafe {
                SHGetPathFromIDListEx(picked, path.as_mut_ptr(), LONG_PATH as u32, GPFIDL_DEFAULT)
            };
            // SAFETY: the dialog allocated the list and says to free it this way.
            unsafe { CoTaskMemFree(picked.cast()) };
            let length = path.iter().position(|&c| c == 0)?;
            (ok != 0 && length > 0).then(|| OsString::from_wide(&path[..length]).into())
        })
        .flatten();
    // SAFETY: pairs the successful CoInitializeEx above.
    unsafe { CoUninitialize() };
    Ok(folder)
}

/// The current user's documents folder (`SHGetKnownFolderPath`), which may be
/// redirected, for example to OneDrive. `None` if Windows does not name one.
pub fn documents_folder() -> Option<PathBuf> {
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: the id is a constant, a null token means the current user, and `text` is
    // writable.
    let result =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Documents, 0, ptr::null_mut(), &mut text) };
    let folder = (result >= 0 && !text.is_null()).then(|| {
        // SAFETY: on success `text` is a NUL-terminated string.
        let length = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
        // SAFETY: the `length` units before the NUL were just read.
        let units = unsafe { std::slice::from_raw_parts(text, length) };
        PathBuf::from(OsString::from_wide(units))
    });
    // SAFETY: the API says to free `text` whether or not it succeeded; null is allowed.
    unsafe { CoTaskMemFree(text.cast()) };
    folder
}

/// `at` as the clock of `zone` shows it; with no zone, this computer's. `None` for a
/// time before 1970 or one Windows cannot convert.
pub fn local_time(at: SystemTime, zone: Option<&TIME_ZONE_INFORMATION>) -> Option<LocalTime> {
    // A FILETIME counts 100 ns intervals from 1601, this many seconds before 1970.
    const BEFORE_UNIX_EPOCH: u64 = 11_644_473_600;
    let since = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let ticks = since
        .checked_add(BEFORE_UNIX_EPOCH)?
        .checked_mul(10_000_000)?;
    let file = FILETIME {
        dwLowDateTime: (ticks & u64::from(u32::MAX)) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    // SAFETY: `file` is readable and `utc` writable.
    if unsafe { FileTimeToSystemTime(&file, &mut utc) } == 0 {
        return None;
    }
    let mut local = SYSTEMTIME::default();
    let zone = zone.map_or(ptr::null(), ptr::from_ref);
    // SAFETY: `zone` is null, meaning the current time zone, or a live structure; `utc`
    // is initialised and `local` writable.
    if unsafe { SystemTimeToTzSpecificLocalTime(zone, &utc, &mut local) } == 0 {
        return None;
    }
    Some(LocalTime {
        year: local.wYear,
        month: u8::try_from(local.wMonth).ok()?,
        day: u8::try_from(local.wDay).ok()?,
        hour: u8::try_from(local.wHour).ok()?,
        minute: u8::try_from(local.wMinute).ok()?,
    })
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
    space_at(&root_path(letter))
}

/// `(capacity, free)` for the volume holding `dir`, as [`space`]. `dir` must end in a
/// NUL and hold no other, as [`root_path`] and [`dir_path`] build it; any other slice
/// gives `None` and never reaches Windows.
pub fn space_at(dir: &[u16]) -> Option<(u64, u64)> {
    if dir.last() != Some(&0) || dir[..dir.len() - 1].contains(&0) {
        return None;
    }
    let mut free_to_caller: u64 = 0;
    let mut total_to_caller: u64 = 0;
    let mut total_free: u64 = 0;
    // SAFETY: `dir` ends in its only NUL, checked above, and outlives the call. All
    // three out pointers are live u64s.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            dir.as_ptr(),
            &mut free_to_caller,
            &mut total_to_caller,
            &mut total_free,
        )
    };
    (ok != 0).then_some((total_to_caller, free_to_caller))
}

/// `dir` as NUL-terminated UTF-16 ending in a backslash, which a UNC share needs.
/// `None` if the path holds a NUL: the call would stop there and measure another folder.
pub fn dir_path(dir: &Path) -> Option<Vec<u16>> {
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return None;
    }
    if !matches!(wide.last(), Some(&c) if c == u16::from(b'\\') || c == u16::from(b'/')) {
        wide.push(u16::from(b'\\'));
    }
    wide.push(0);
    Some(wide)
}

/// `C:\` as NUL-terminated UTF-16.
fn root_path(letter: char) -> Vec<u16> {
    format!("{letter}:\\")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// How long the broadcast waits for each top-level window, in milliseconds. Windows
/// waits for the windows one by one, so the worst case is this times the number of
/// top-level windows; a window that does not respond is skipped at once
/// (`SMTO_ABORTIFHUNG`).
const BROADCAST_TIMEOUT_MS: u32 = 5_000;

/// Tells running programs that the environment changed (`WM_SETTINGCHANGE` with
/// "Environment", sent to all top-level windows), so Explorer starts new programs with
/// the restored values. `true` when the broadcast finished; Windows gives no result per
/// window. Blocks until every window answered or timed out: never call it on the UI
/// thread.
pub fn broadcast_environment_change() -> bool {
    let area: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
    let mut result: usize = 0;
    // SAFETY: `area` is NUL-terminated UTF-16, as the wide API requires for lParam, and
    // outlives the call. `result` is a live, writable out pointer. wParam is 0, as the
    // message requires from a sender; the flag and timeout are plain values.
    let sent = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            BROADCAST_TIMEOUT_MS,
            &mut result,
        )
    };
    sent != 0
}

/// Most display adapter indexes read. The documented end is the first index the call
/// fails for; the cap guards against an answer that never ends.
const MAX_DISPLAY_ADAPTERS: u32 = 64;

/// Display adapters (`EnumDisplayDevicesW` with no device name): each one's name
/// (`DeviceString`) and state flags, in index order. One adapter can appear once per
/// display output. Adapters that drive no display output are not listed.
pub fn display_adapters() -> Vec<(String, u32)> {
    let Ok(size) = u32::try_from(size_of::<DISPLAY_DEVICEW>()) else {
        return Vec::new();
    };
    let mut adapters = Vec::new();
    for index in 0..MAX_DISPLAY_ADAPTERS {
        let mut device = DISPLAY_DEVICEW {
            cb: size,
            ..DISPLAY_DEVICEW::default()
        };
        // SAFETY: a null device name asks for display adapters, as documented. `device`
        // is a live, writable DISPLAY_DEVICEW whose `cb` is set to its size, as the API
        // requires. No flags are passed.
        let ok = unsafe { EnumDisplayDevicesW(ptr::null(), index, &mut device, 0) };
        if ok == 0 {
            break;
        }
        adapters.push((until_nul(&device.DeviceString), device.StateFlags));
    }
    adapters
}

/// The text in a fixed UTF-16 array, up to the first NUL or the end of the array: the
/// API does not document that it terminates the text.
fn until_nul(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// This machine's DNS host name. The NetBIOS name is cut to 15 characters, and on a
/// cluster the plain DNS name is the cluster's rather than this node's.
pub(super) fn computer_name() -> Option<String> {
    // A DNS label is at most 63 characters.
    let mut buffer = [0u16; 256];
    let mut len = buffer.len() as u32;
    // SAFETY: `buffer` is writable for the `len` UTF-16 units named; on success `len`
    // becomes the units written, without the terminating null.
    let read = unsafe {
        GetComputerNameExW(
            ComputerNamePhysicalDnsHostname,
            buffer.as_mut_ptr(),
            &mut len,
        )
    };
    (read != 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
}

#[cfg(test)]
mod tests {
    #[test]
    fn host_has_a_name() {
        let name = super::computer_name().expect("name");
        assert!(!name.is_empty() && !name.contains('\0'), "{name:?}");
    }

    use super::*;

    #[test]
    fn a_stored_time_is_shown_on_the_zones_clock() {
        use std::time::Duration;
        // 5 h 45 min ahead of UTC, as in Nepal, so that using this computer's zone instead
        // shows. A bias is UTC minus local time.
        let kathmandu = TIME_ZONE_INFORMATION {
            Bias: -345,
            ..TIME_ZONE_INFORMATION::default()
        };
        // 2025-12-31 20:00:59 UTC: already next year there.
        let at = UNIX_EPOCH + Duration::from_secs(1_767_211_259);
        assert_eq!(
            local_time(at, Some(&kathmandu)),
            Some(LocalTime {
                year: 2026,
                month: 1,
                day: 1,
                hour: 1,
                minute: 45,
            })
        );
        assert_eq!(local_time(UNIX_EPOCH - Duration::from_secs(1), None), None);
        assert!(local_time(at, None).is_some(), "this computer's zone");
    }

    #[test]
    fn until_nul_does_not_trust_termination() {
        let text: Vec<u16> = "GPU".encode_utf16().collect();
        // A full array with no NUL keeps all of it.
        assert_eq!(until_nul(&text), "GPU");
        // An embedded NUL cuts the text there.
        assert_eq!(until_nul(&[0x47, 0, 0x48]), "G");
        assert_eq!(until_nul(&[0; 128]), "");
    }

    #[test]
    fn root_path_has_trailing_backslash_and_terminator() {
        assert_eq!(root_path('C'), [0x43, 0x3A, 0x5C, 0]);
    }
}
