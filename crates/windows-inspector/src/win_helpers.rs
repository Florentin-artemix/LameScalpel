//! Safe RAII wrappers and Win32 string/registry/SetupAPI/dialog helpers.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_Status, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, DN_HAS_PROBLEM, HDEVINFO,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SPDRP_DEVICEDESC,
    SPDRP_FRIENDLYNAME, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    SetupDiGetDeviceRegistryPropertyW,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::core::GUID;

/// RAII guard for a Win32 `HANDLE`.
pub(crate) struct OwnedHandle(pub HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// RAII guard for a Win32 Registry `HKEY`.
pub(crate) struct OwnedRegKey(pub HKEY);

impl Drop for OwnedRegKey {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
}

/// RAII guard for a SetupAPI `HDEVINFO`.
pub(crate) struct OwnedDevInfo(pub HDEVINFO);

impl Drop for OwnedDevInfo {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != INVALID_HANDLE_VALUE as isize {
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
}

/// Encodes a Rust string as a null-terminated UTF-16 vector for Win32 calls.
pub(crate) fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Converts a null-terminated or bounded UTF-16 slice to a trimmed `String`.
pub(crate) fn from_wide_slice(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}

/// Reads a string value (`REG_SZ` or `REG_EXPAND_SZ`) from `HKEY_LOCAL_MACHINE`.
pub(crate) fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide_null(subkey);
    let value_w = to_wide_null(value_name);

    let mut hkey: HKEY = null_mut();
    let open_rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_rc != 0 {
        return None;
    }
    let _guard = OwnedRegKey(hkey);

    let mut reg_type: REG_VALUE_TYPE = 0;
    let mut byte_len: u32 = 0;
    let query_len_rc = unsafe {
        RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            null(),
            &mut reg_type,
            null_mut(),
            &mut byte_len,
        )
    };
    if query_len_rc != 0 || byte_len == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
        return None;
    }

    if byte_len > 64 * 1024 {
        return None;
    }

    let u16_len = (byte_len as usize).div_ceil(2);
    let mut buf = vec![0u16; u16_len];
    let mut actual_bytes = (u16_len * 2) as u32;

    let query_rc = unsafe {
        RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            null(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut actual_bytes,
        )
    };
    if query_rc != 0 {
        return None;
    }

    let read_u16_len = ((actual_bytes as usize) / 2).min(buf.len());
    let text = from_wide_slice(&buf[..read_u16_len]);
    if text.is_empty() { None } else { Some(text) }
}

/// Reads a `REG_DWORD` value from `HKEY_LOCAL_MACHINE`.
pub(crate) fn read_hklm_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = to_wide_null(subkey);
    let value_w = to_wide_null(value_name);

    let mut hkey: HKEY = null_mut();
    let open_rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_rc != 0 {
        return None;
    }
    let _guard = OwnedRegKey(hkey);

    let mut reg_type: REG_VALUE_TYPE = 0;
    let mut value: u32 = 0;
    let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;

    let query_rc = unsafe {
        RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            null(),
            &mut reg_type,
            (&mut value as *mut u32).cast::<u8>(),
            &mut byte_len,
        )
    };
    if query_rc == 0 && reg_type == REG_DWORD && byte_len == 4 {
        Some(value)
    } else {
        None
    }
}

/// Enumerates direct child subkey names under `HKEY_LOCAL_MACHINE`.
pub(crate) fn list_hklm_subkeys(subkey: &str) -> Vec<String> {
    let subkey_w = to_wide_null(subkey);
    let mut hkey: HKEY = null_mut();
    let open_rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_rc != 0 {
        return Vec::new();
    }
    let _guard = OwnedRegKey(hkey);

    let mut names = Vec::new();
    let mut index = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        let name = from_wide_slice(&name_buf[..(name_len as usize).min(name_buf.len())]);
        if !name.is_empty() {
            names.push(name);
        }
        index += 1;
    }
    names
}

/// Enumerates all present Win32 device interface paths for a given interface GUID.
pub(crate) fn enumerate_device_interface_paths(interface_guid: &GUID) -> Result<Vec<String>, u32> {
    let hdev = unsafe {
        SetupDiGetClassDevsW(
            interface_guid,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if hdev == 0 || hdev == INVALID_HANDLE_VALUE as isize {
        return Err(unsafe { GetLastError() });
    }
    let _guard = OwnedDevInfo(hdev);

    let mut paths = Vec::new();
    let mut index = 0u32;

    loop {
        let mut iface_data = SP_DEVICE_INTERFACE_DATA {
            cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };

        let ok = unsafe {
            SetupDiEnumDeviceInterfaces(hdev, null(), interface_guid, index, &mut iface_data)
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            return Err(err);
        }

        let mut required_size = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface_data,
                null_mut(),
                0,
                &mut required_size,
                null_mut(),
            );
        }
        let err = unsafe { GetLastError() };
        if err != ERROR_INSUFFICIENT_BUFFER || !(8..=32 * 1024).contains(&required_size) {
            index += 1;
            continue;
        }

        let word_count = (required_size as usize).div_ceil(std::mem::size_of::<u32>());
        let mut raw = vec![0u32; word_count];
        let detail_ptr = raw.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        unsafe {
            (*detail_ptr).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        }

        let detail_ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface_data,
                detail_ptr,
                required_size,
                null_mut(),
                null_mut(),
            )
        };
        if detail_ok != 0 {
            let header_offset = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
            let total_bytes = (required_size as usize).min(word_count * 4);
            if total_bytes > header_offset {
                let u16_count = (total_bytes - header_offset) / 2;
                let path_ptr =
                    unsafe { std::ptr::addr_of!((*detail_ptr).DevicePath).cast::<u16>() };
                let path_slice = unsafe { std::slice::from_raw_parts(path_ptr, u16_count) };
                let path = from_wide_slice(path_slice);
                if !path.is_empty() {
                    paths.push(path);
                }
            }
        }

        index += 1;
    }

    Ok(paths)
}

pub(crate) struct ClassDeviceEntry {
    pub name: String,
    pub has_pnp_problem: bool,
    pub problem_code: u32,
}

/// Enumerates present PnP devices for a SetupAPI device class GUID (read-only, no serials).
pub(crate) fn enumerate_class_devices(class_guid: &GUID) -> Vec<ClassDeviceEntry> {
    let hdev = unsafe { SetupDiGetClassDevsW(class_guid, null(), null_mut(), DIGCF_PRESENT) };
    if hdev == 0 || hdev == INVALID_HANDLE_VALUE as isize {
        return Vec::new();
    }
    let _guard = OwnedDevInfo(hdev);

    let mut entries = Vec::new();
    let mut index = 0u32;

    loop {
        let mut dev_info = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let ok = unsafe { SetupDiEnumDeviceInfo(hdev, index, &mut dev_info) };
        if ok == 0 {
            break;
        }

        let name = read_dev_registry_string(hdev, &dev_info, SPDRP_FRIENDLYNAME)
            .or_else(|| read_dev_registry_string(hdev, &dev_info, SPDRP_DEVICEDESC))
            .unwrap_or_else(|| "Périphérique".to_string());

        let mut status: u32 = 0;
        let mut problem: u32 = 0;
        let cm_ok =
            unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, dev_info.DevInst, 0) };
        let has_pnp_problem = cm_ok == 0 && (status & DN_HAS_PROBLEM) != 0;

        entries.push(ClassDeviceEntry {
            name,
            has_pnp_problem,
            problem_code: problem,
        });
        index += 1;
    }

    entries
}

fn read_dev_registry_string(
    hdev: HDEVINFO,
    dev_info: &SP_DEVINFO_DATA,
    property: u32,
) -> Option<String> {
    let mut reg_type = 0u32;
    let mut buf = [0u16; 256];
    let mut required = 0u32;
    let ok = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            hdev,
            dev_info,
            property,
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            (buf.len() * 2) as u32,
            &mut required,
        )
    };
    if ok == 0 {
        return None;
    }
    let text = from_wide_slice(&buf);
    if text.is_empty() { None } else { Some(text) }
}

/// Opens a device path read-only with the requested `desired_access` (often `0` for metadata).
pub(crate) fn open_device(path: &str, desired_access: u32) -> Result<OwnedHandle, u32> {
    let path_w = to_wide_null(path);
    let handle = unsafe {
        CreateFileW(
            path_w.as_ptr(),
            desired_access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        Err(unsafe { GetLastError() })
    } else {
        Ok(OwnedHandle(handle))
    }
}

/// Extracts a bounds-checked ASCII string from a descriptor buffer at `offset`.
pub(crate) fn extract_ascii_at(buf: &[u8], offset: u32) -> Option<String> {
    let start = usize::try_from(offset).ok()?;
    if start == 0 || start >= buf.len() {
        return None;
    }
    let slice = &buf[start..];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let text = String::from_utf8_lossy(&slice[..end]).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

/// Native Windows Save File dialog (zero extra dependencies, respects OFN_NOCHANGEDIR).
pub fn prompt_save_file(
    title: &str,
    default_filename: &str,
    filter_pairs: &[(&str, &str)],
    default_ext: &str,
) -> Option<PathBuf> {
    let mut filter_w = Vec::new();
    for (desc, pattern) in filter_pairs {
        filter_w.extend(OsStr::new(desc).encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new(pattern).encode_wide());
        filter_w.push(0);
    }
    filter_w.push(0);

    let title_w = to_wide_null(title);
    let ext_w = to_wide_null(default_ext);

    let mut file_buf = vec![0u16; 1024];
    let def_w: Vec<u16> = OsStr::new(default_filename).encode_wide().collect();
    let copy_len = def_w.len().min(file_buf.len() - 1);
    file_buf[..copy_len].copy_from_slice(&def_w[..copy_len]);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter_w.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: file_buf.as_mut_ptr(),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: title_w.as_ptr(),
        Flags: OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        lpstrDefExt: ext_w.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };

    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok != 0 {
        let path_str = from_wide_slice(&file_buf);
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    } else {
        None
    }
}

/// Native Windows Open File dialog for importing JSON inspection reports.
pub fn prompt_open_file(title: &str, filter_pairs: &[(&str, &str)]) -> Option<PathBuf> {
    let mut filter_w = Vec::new();
    for (desc, pattern) in filter_pairs {
        filter_w.extend(OsStr::new(desc).encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new(pattern).encode_wide());
        filter_w.push(0);
    }
    filter_w.push(0);

    let title_w = to_wide_null(title);
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter_w.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: file_buf.as_mut_ptr(),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: title_w.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..unsafe { std::mem::zeroed() }
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok != 0 {
        let path_str = from_wide_slice(&file_buf);
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    } else {
        None
    }
}
