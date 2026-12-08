//! Access to the Windows registry through `windows-sys`.
//!
//! One of the two files allowed to contain `unsafe` code (ADR 0003). [`Key`] is opened
//! with query and enumerate rights only, so it cannot change the registry
//! (`SPEC.md` §6). [`WriteKey`] adds the right to set values, and is used only by the
//! restore engine on the destination (ADR 0005); it deletes values only to roll a
//! restore back, and cannot create or delete keys. Registry data is untrusted input
//! (`SECURITY.md` §17): sizes are capped, string data is not assumed to be
//! terminated, and a value of an unexpected type is reported as absent rather than
//! reinterpreted, or returned with its type code as raw bytes.
#![expect(
    unsafe_code,
    reason = "Win32 registry calls through windows-sys (ADR 0003)"
)]

use std::ptr;
#[cfg(test)]
use std::{os::windows::ffi::OsStrExt, path::Path};

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, FILETIME,
    WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE,
    KEY_SET_VALUE, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_DWORD, REG_EXPAND_SZ, REG_ROUTINE_FLAGS,
    REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_ANY, RRF_RT_REG_DWORD,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW, RegEnumKeyExW,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetValueExW,
};
#[cfg(test)]
use windows_sys::Win32::System::Registry::{REG_PROCESS_APPKEY, RegLoadAppKeyW};

/// Largest value read or written, of any type, in bytes. A larger value is refused,
/// never truncated.
const MAX_VALUE_BYTES: u32 = 64 * 1024;
/// Largest subkey name read, in UTF-16 units. Windows documents 255 characters.
const MAX_NAME_UNITS: usize = 4096;
/// Longest value name Windows allows (16,383 characters) plus the terminator.
const MAX_VALUE_NAME_UNITS: usize = 16_384;
/// Reads of a value that keeps growing between calls before giving up.
const MAX_ATTEMPTS: usize = 4;

/// Why a registry read failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// A Windows system error code.
    Win32(WIN32_ERROR),
    /// A name or value is larger than this module reads.
    TooLarge,
    /// A name contains NUL, so the API would read a different name.
    InvalidName,
}

#[derive(Clone, Copy, Debug)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// Registry view for 32-bit and 64-bit applications. Shared keys, such as
/// `HKEY_CURRENT_USER\Software`, ignore it.
#[derive(Clone, Copy, Debug)]
pub enum View {
    Bits64,
    Bits32,
}

/// What [`Key::stamp`] reports about a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyStamp {
    /// How many values the key has.
    pub values: u32,
    /// The low and high parts of the FILETIME when the key or any of its value entries
    /// was last modified.
    pub written: (u32, u32),
}

/// An open registry key. Closed on drop.
///
/// Invariant: `handle` came from a successful `RegOpenKeyExW` (or, in tests,
/// `RegLoadAppKeyW`) and is closed only by `drop`. `Key` is neither `Clone` nor `Send`, so the handle has one owner and stays
/// on the thread that opened it.
pub struct Key {
    handle: HKEY,
    view: REG_SAM_FLAGS,
}

impl Key {
    /// Opens `path` under `hive` for reading. `Ok(None)` when the key does not exist.
    pub fn open(hive: Hive, path: &str, view: View) -> Result<Option<Self>, RegistryError> {
        let root = match hive {
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::CurrentUser => HKEY_CURRENT_USER,
        };
        let view = match view {
            View::Bits64 => KEY_WOW64_64KEY,
            View::Bits32 => KEY_WOW64_32KEY,
        };
        open(root, &wide(path)?, view)
    }

    /// Opens a subkey by a name from [`Key::subkey_names`], in the same view.
    pub fn open_subkey(&self, name: &[u16]) -> Result<Option<Self>, RegistryError> {
        open(self.handle, &terminated(name)?, self.view)
    }

    /// Names of the direct subkeys, as UTF-16 without a terminator. Names are kept
    /// raw so that a name that is not valid Unicode still opens the right key.
    pub fn subkey_names(&self) -> Result<Vec<Vec<u16>>, RegistryError> {
        let mut names = Vec::new();
        let mut buffer = vec![0u16; 256];
        let mut index: u32 = 0;
        loop {
            let mut len = u32::try_from(buffer.len()).map_err(|_| RegistryError::TooLarge)?;
            // SAFETY: `self.handle` is open (type invariant). `buffer` is valid for `len`
            // u16 writes and `len` is a live u32. Reserved, class, and time pointers are
            // null, which the API allows.
            let status = unsafe {
                RegEnumKeyExW(
                    self.handle,
                    index,
                    buffer.as_mut_ptr(),
                    &mut len,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            match status {
                ERROR_SUCCESS => {
                    let len = (len as usize).min(buffer.len());
                    names.push(buffer[..len].to_vec());
                    index = index.checked_add(1).ok_or(RegistryError::TooLarge)?;
                }
                ERROR_NO_MORE_ITEMS => return Ok(names),
                ERROR_MORE_DATA if buffer.len() < MAX_NAME_UNITS => {
                    buffer.resize(buffer.len() * 2, 0);
                }
                ERROR_MORE_DATA => return Err(RegistryError::TooLarge),
                code => return Err(RegistryError::Win32(code)),
            }
        }
    }

    /// Names of the values in this key, as UTF-16 without a terminator, kept raw like
    /// [`Key::subkey_names`]. The unnamed default value appears as an empty name.
    pub fn value_names(&self) -> Result<Vec<Vec<u16>>, RegistryError> {
        let mut names = Vec::new();
        // Room for the longest value name Windows allows, plus the terminator.
        let mut buffer = vec![0u16; MAX_VALUE_NAME_UNITS];
        let mut index: u32 = 0;
        loop {
            let mut len = u32::try_from(buffer.len()).map_err(|_| RegistryError::TooLarge)?;
            // SAFETY: `self.handle` is open (type invariant). `buffer` is valid for `len`
            // u16 writes and `len` is a live u32. Reserved, type, data, and data-size
            // pointers are null: the API allows a null data size when data is null.
            let status = unsafe {
                RegEnumValueW(
                    self.handle,
                    index,
                    buffer.as_mut_ptr(),
                    &mut len,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            match status {
                ERROR_SUCCESS => {
                    let len = (len as usize).min(buffer.len());
                    names.push(buffer[..len].to_vec());
                    index = index.checked_add(1).ok_or(RegistryError::TooLarge)?;
                }
                ERROR_NO_MORE_ITEMS => return Ok(names),
                code => return Err(RegistryError::Win32(code)),
            }
        }
    }

    /// A `REG_SZ` or `REG_EXPAND_SZ` value, unexpanded. `Ok(None)` when the value is
    /// missing or of another type. Invalid UTF-16 is replaced with U+FFFD.
    pub fn string(&self, name: &str) -> Result<Option<String>, RegistryError> {
        let name = wide(name)?;
        let Some((kind, size)) = self.value_info(&name)? else {
            return Ok(None);
        };
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Ok(None);
        }
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        Ok(self
            .read_bytes(&name, flags, size)?
            .map(|(_, bytes)| decode(&bytes)))
    }

    /// A value of any type, as stored: its type code and data. `REG_EXPAND_SZ` is not
    /// expanded. `Ok(None)` when the value is missing. `name` is a raw name from
    /// [`Key::value_names`].
    pub fn value_named(
        &self,
        name: &[u16],
    ) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, RegistryError> {
        let name = terminated(name)?;
        let Some((_, size)) = self.value_info(&name)? else {
            return Ok(None);
        };
        self.read_bytes(&name, RRF_RT_ANY | RRF_NOEXPAND, size)
    }

    /// Reads a value's data, starting from `size` bytes and growing if the value grows.
    /// The type comes from this read, so it always matches the data. `Ok(None)` when
    /// the value is gone. `name` is NUL-terminated.
    fn read_bytes(
        &self,
        name: &[u16],
        flags: REG_ROUTINE_FLAGS,
        mut size: u32,
    ) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, RegistryError> {
        for _ in 0..MAX_ATTEMPTS {
            if size > MAX_VALUE_BYTES {
                return Err(RegistryError::TooLarge);
            }
            // Two spare bytes for the terminator Windows adds to a string stored without one.
            let mut buffer = vec![0u8; size as usize + 2];
            let mut written = u32::try_from(buffer.len()).map_err(|_| RegistryError::TooLarge)?;
            let mut kind: REG_VALUE_TYPE = 0;
            // SAFETY: `self.handle` is open (type invariant). `name` is NUL-terminated
            // and outlives the call. `buffer` is valid for `written` bytes of writes;
            // `written` and `kind` are live out pointers.
            let status = unsafe {
                RegGetValueW(
                    self.handle,
                    ptr::null(),
                    name.as_ptr(),
                    flags,
                    &mut kind,
                    buffer.as_mut_ptr().cast(),
                    &mut written,
                )
            };
            match status {
                ERROR_SUCCESS => return Ok(Some((kind, received(buffer, written)))),
                // The value grew between calls; `written` now holds the needed size.
                ERROR_MORE_DATA => size = written,
                ERROR_FILE_NOT_FOUND => return Ok(None),
                code => return Err(RegistryError::Win32(code)),
            }
        }
        Err(RegistryError::Win32(ERROR_MORE_DATA))
    }

    /// A `REG_DWORD` value. `Ok(None)` when the value is missing, of another type, or
    /// not 4 bytes long (the registry does not enforce the length of a `REG_DWORD`).
    pub fn dword(&self, name: &str) -> Result<Option<u32>, RegistryError> {
        let name = wide(name)?;
        match self.value_info(&name)? {
            Some((REG_DWORD, size)) if size as usize == size_of::<u32>() => {}
            _ => return Ok(None),
        }
        let mut value: u32 = 0;
        let mut size = u32::try_from(size_of::<u32>()).map_err(|_| RegistryError::TooLarge)?;
        // SAFETY: `self.handle` is open (type invariant). `name` is NUL-terminated and
        // outlives the call. The data pointer is `value`, valid for `size` (4) bytes, and
        // `size` is a live u32. The type pointer is null, which the API allows.
        let status = unsafe {
            RegGetValueW(
                self.handle,
                ptr::null(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                ptr::null_mut(),
                (&raw mut value).cast(),
                &mut size,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(Some(value)),
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(RegistryError::Win32(code)),
        }
    }

    /// The key's value count and when the key or any of its value entries was last
    /// modified (`RegQueryInfoKeyW`). Only compared, never interpreted.
    pub fn stamp(&self) -> Result<KeyStamp, RegistryError> {
        let mut values: u32 = 0;
        let mut time = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        // SAFETY: `self.handle` is open with KEY_QUERY_VALUE (type invariant), the
        // right the API requires. `lpReserved` is null, as required. `values` and
        // `time` are live out pointers; every other out pointer is null, which the API
        // allows.
        let status = unsafe {
            RegQueryInfoKeyW(
                self.handle,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut values,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut time,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(KeyStamp {
                values,
                written: (time.dwLowDateTime, time.dwHighDateTime),
            }),
            code => Err(RegistryError::Win32(code)),
        }
    }

    /// The type and size in bytes of a value, without reading it. `Ok(None)` when the
    /// value does not exist. Checking the type first means the code does not rely on
    /// the error Windows returns for a type mismatch, which is not documented.
    fn value_info(&self, name: &[u16]) -> Result<Option<(REG_VALUE_TYPE, u32)>, RegistryError> {
        let mut kind: REG_VALUE_TYPE = 0;
        let mut size: u32 = 0;
        let flags: REG_ROUTINE_FLAGS = RRF_RT_ANY | RRF_NOEXPAND;
        // SAFETY: `self.handle` is open (type invariant). `name` is NUL-terminated and
        // outlives the call. A null data pointer with a live `size` asks for the size
        // only; `kind` is a live out pointer.
        let status = unsafe {
            RegGetValueW(
                self.handle,
                ptr::null(),
                name.as_ptr(),
                flags,
                &mut kind,
                ptr::null_mut(),
                &mut size,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(Some((kind, size))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(RegistryError::Win32(code)),
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: `self.handle` came from a successful `RegOpenKeyExW` and is closed only
        // here, once (type invariant). A close failure leaves nothing to recover.
        unsafe {
            RegCloseKey(self.handle);
        }
    }
}

/// A registry key opened with the rights to read, set and delete its values, for
/// restoring values on the destination and rolling them back (ADR 0005). Closed on
/// drop, through its inner [`Key`].
///
/// Invariant: the inner key's handle was opened with `KEY_QUERY_VALUE | KEY_SET_VALUE`.
/// Only the test-only `load_hive` breaks it, on purpose, to reach Windows errors.
pub struct WriteKey(Key);

impl WriteKey {
    /// Opens the existing key `path` under `HKEY_CURRENT_USER` to read and set values.
    /// `Ok(None)` when the key does not exist; it is never created.
    pub fn open_current_user(path: &str) -> Result<Option<Self>, RegistryError> {
        let rights = KEY_QUERY_VALUE | KEY_SET_VALUE;
        Ok(open_with(HKEY_CURRENT_USER, &wide(path)?, KEY_WOW64_64KEY, rights)?.map(Self))
    }

    /// The root key of a private hive in the file `file`, which Windows creates empty
    /// if it does not exist (`RegLoadAppKeyW`). Tests use it instead of the user's
    /// registry; the hive is unloaded when the key is dropped.
    #[cfg(test)]
    pub fn private_hive(file: &Path) -> Result<Self, RegistryError> {
        Self::load_hive(file, KEY_QUERY_VALUE | KEY_SET_VALUE)
    }

    /// Loads `file` with `rights` only. Tests use it to reach the errors a key without
    /// KEY_SET_VALUE gets; it breaks the type invariant on purpose.
    #[cfg(test)]
    fn load_hive(file: &Path, rights: REG_SAM_FLAGS) -> Result<Self, RegistryError> {
        let path: Vec<u16> = file.as_os_str().encode_wide().collect();
        let path = terminated(&path)?;
        let mut handle: HKEY = ptr::null_mut();
        // SAFETY: `path` is NUL-terminated and outlives the call. `handle` is a live out
        // pointer. REG_PROCESS_APPKEY and a zero reserved argument are documented values.
        let status =
            unsafe { RegLoadAppKeyW(path.as_ptr(), &mut handle, rights, REG_PROCESS_APPKEY, 0) };
        match status {
            ERROR_SUCCESS => Ok(Self(Key {
                handle,
                view: KEY_WOW64_64KEY,
            })),
            code => Err(RegistryError::Win32(code)),
        }
    }

    /// A value of any type, as stored, like [`Key::value_named`]. `name` must not
    /// contain NUL.
    pub fn value(&self, name: &str) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, RegistryError> {
        let name: Vec<u16> = name.encode_utf16().collect();
        self.0.value_named(&name)
    }

    /// Sets the value `name` to `data` of type `kind`, creating the value if needed.
    /// Strings must already end with their terminator: `RegSetValueExW` stores `data`
    /// as given. Data over [`MAX_VALUE_BYTES`] is refused.
    pub fn set(&self, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<(), RegistryError> {
        let name = wide(name)?;
        let size = u32::try_from(data.len()).map_err(|_| RegistryError::TooLarge)?;
        if size > MAX_VALUE_BYTES {
            return Err(RegistryError::TooLarge);
        }
        // SAFETY: the handle is open with KEY_SET_VALUE (type invariant), the right the
        // API requires. `name` is NUL-terminated and outlives the call. `data` is valid
        // for `size` bytes of reads, and `size` is its exact length. Reserved is zero.
        let status =
            unsafe { RegSetValueExW(self.0.handle, name.as_ptr(), 0, kind, data.as_ptr(), size) };
        match status {
            ERROR_SUCCESS => Ok(()),
            code => Err(RegistryError::Win32(code)),
        }
    }
}

impl WriteKey {
    /// Deletes the value `name`, to roll a restore back. A value that does not exist is
    /// not an error. An empty name is refused: Windows would delete the key's default
    /// value (`RegDeleteValueW`).
    pub fn delete(&self, name: &str) -> Result<(), RegistryError> {
        if name.is_empty() {
            return Err(RegistryError::InvalidName);
        }
        let name = wide(name)?;
        // SAFETY: the handle is live: the inner `Key` owns it, closes it only on drop, and
        // `&self` borrows it for the call. `name` is NUL-terminated, not empty, and
        // outlives the call. (Correctness, not safety: the API needs KEY_SET_VALUE, which
        // the type invariant gives; without it Windows returns an error.)
        let status = unsafe { RegDeleteValueW(self.0.handle, name.as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(RegistryError::Win32(code)),
        }
    }
}

/// Opens `path` (NUL-terminated) under `parent` with read-only rights.
fn open(parent: HKEY, path: &[u16], view: REG_SAM_FLAGS) -> Result<Option<Key>, RegistryError> {
    open_with(parent, path, view, KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS)
}

/// Opens `path` (NUL-terminated) under `parent` with `rights`.
fn open_with(
    parent: HKEY,
    path: &[u16],
    view: REG_SAM_FLAGS,
    rights: REG_SAM_FLAGS,
) -> Result<Option<Key>, RegistryError> {
    let mut handle: HKEY = ptr::null_mut();
    // SAFETY: `parent` is a predefined root key or the handle of an open `Key`, which
    // outlives the call. `path` is NUL-terminated and outlives the call. `handle` is a
    // live out pointer.
    let status = unsafe { RegOpenKeyExW(parent, path.as_ptr(), 0, rights | view, &mut handle) };
    match status {
        ERROR_SUCCESS => Ok(Some(Key { handle, view })),
        ERROR_FILE_NOT_FOUND => Ok(None),
        code => Err(RegistryError::Win32(code)),
    }
}

/// A raw name with a terminator added. A name that already contains NUL is refused:
/// the API would stop reading it there.
fn terminated(name: &[u16]) -> Result<Vec<u16>, RegistryError> {
    if name.contains(&0) {
        return Err(RegistryError::InvalidName);
    }
    let mut name = name.to_vec();
    name.push(0);
    Ok(name)
}

/// `text` as NUL-terminated UTF-16.
fn wide(text: &str) -> Result<Vec<u16>, RegistryError> {
    if text.contains('\0') {
        return Err(RegistryError::InvalidName);
    }
    Ok(text.encode_utf16().chain(std::iter::once(0)).collect())
}

/// The bytes of `buffer` that Windows reported writing. The count is not trusted: a
/// count past the buffer keeps the whole buffer.
fn received(mut buffer: Vec<u8>, written: u32) -> Vec<u8> {
    buffer.truncate(written as usize);
    buffer
}

/// The string in UTF-16LE `bytes`, for display. An odd trailing byte is dropped, the
/// text ends at the first NUL whether or not one was stored, and invalid UTF-16 is
/// replaced.
fn decode(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;

    #[test]
    fn delete_reports_windows_errors() {
        let dir = tempfile::tempdir().expect("temp dir");
        let key = WriteKey::load_hive(&dir.path().join("read-only.hive"), KEY_QUERY_VALUE)
            .expect("hive loads");
        assert_eq!(
            key.delete("X"),
            Err(RegistryError::Win32(ERROR_ACCESS_DENIED))
        );
        assert_eq!(key.delete(""), Err(RegistryError::InvalidName));
        drop(key);
    }

    fn bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn decode_does_not_trust_termination_or_length() {
        let mut terminated = bytes("Editor");
        terminated.extend([0, 0]);
        assert_eq!(decode(&terminated), "Editor");
        // No terminator stored.
        assert_eq!(decode(&bytes("Editor")), "Editor");
        // Odd byte count: the trailing half unit is dropped.
        assert_eq!(decode(&bytes("Editor")[..11]), "Edito");
        // Text ends at the first NUL.
        let mut embedded = bytes("Edit");
        embedded.extend([0, 0]);
        embedded.extend(bytes("hidden"));
        assert_eq!(decode(&embedded), "Edit");
        // Invalid UTF-16 is replaced, not dropped.
        assert_eq!(decode(&[0x00, 0xD8, 0x41, 0x00]), "\u{FFFD}A");
    }

    #[test]
    fn received_keeps_only_what_was_written() {
        assert_eq!(received(vec![1, 2, 3, 4], 2), [1, 2]);
        // A count past the buffer is clamped.
        assert_eq!(received(vec![1, 2], 4096), [1, 2]);
        assert_eq!(received(vec![1, 2], 0), [0u8; 0]);
    }

    #[test]
    fn names_with_nul_are_refused() {
        assert_eq!(wide("a\0b"), Err(RegistryError::InvalidName));
        assert_eq!(wide("ab"), Ok(vec![0x61, 0x62, 0]));
        assert_eq!(
            terminated(&[0x61, 0, 0x62]),
            Err(RegistryError::InvalidName)
        );
        assert_eq!(terminated(&[0x61, 0x62]), Ok(vec![0x61, 0x62, 0]));
    }
}
