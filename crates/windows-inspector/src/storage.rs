//! Read-only physical disk, SMART/temperature, and logical volume collector.
//!
//! Opens devices with `dwDesiredAccess = 0` (metadata queries only) so standard
//! non-administrator accounts can inspect physical disks without writing or
//! double-counting partitions.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use lame_scalpel_domain::{
    DiskKind, LogicalVolumeInfo, MeasurementProvenance, PhysicalDiskInfo, StorageSmartInfo,
};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    BusTypeAta, BusTypeAtapi, BusTypeFileBackedVirtual, BusTypeMmc, BusTypeNvme, BusTypeRAID,
    BusTypeSas, BusTypeSata, BusTypeScsi, BusTypeSd, BusTypeSpaces, BusTypeUsb, BusTypeVirtual,
    GetDiskFreeSpaceExW, GetLogicalDriveStringsW, GetVolumeInformationW, STORAGE_BUS_TYPE,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, DISK_GEOMETRY_EX, GUID_DEVINTERFACE_DISK,
    IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_STORAGE_GET_DEVICE_NUMBER,
    IOCTL_STORAGE_PREDICT_FAILURE, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER, STORAGE_PREDICT_FAILURE,
    STORAGE_PROPERTY_QUERY, STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceProperty,
    StorageDeviceSeekPenaltyProperty, StorageDeviceTemperatureProperty,
};
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;

use crate::win_helpers::{
    enumerate_device_interface_paths, extract_ascii_at, from_wide_slice, open_device, to_wide_null,
};

/// Enumerates physical disks, read-only SMART/temperature indicators, and mounted volumes.
pub fn collect_storage() -> (Vec<PhysicalDiskInfo>, Vec<LogicalVolumeInfo>, Vec<String>) {
    let mut warnings = Vec::new();
    let system_drive_letter = detect_system_drive_letter();
    let system_disk_number = system_drive_letter.and_then(detect_drive_disk_number);

    let paths = match enumerate_device_interface_paths(&GUID_DEVINTERFACE_DISK) {
        Ok(p) => p,
        Err(err) => {
            warnings.push(format!(
                "Impossible d'énumérer les disques physiques (code SetupAPI {err})."
            ));
            return (Vec::new(), Vec::new(), warnings);
        }
    };

    let mut seen_device_numbers = BTreeSet::new();
    let mut disks = Vec::new();

    for path in paths {
        let Ok(handle) = open_device(&path, 0) else {
            warnings.push(
                "Un support de stockage n'a pas autorisé la lecture de ses propriétés.".to_string(),
            );
            continue;
        };

        let device_number = query_device_number(handle.0);
        if let Some(num) = device_number
            && !seen_device_numbers.insert(num)
        {
            continue;
        }

        let descriptor = query_storage_device_descriptor(handle.0);
        let seek_penalty = query_seek_penalty(handle.0);
        let size_bytes = query_disk_size_bytes(handle.0);

        let (model, bus_code, removable_media) = match descriptor {
            Some(d) => (d.model, d.bus_type, d.removable_media),
            None => ("Disque physique non identifié".to_string(), None, false),
        };

        let bus_type = bus_code.map(bus_type_label);
        let kind = classify_disk_kind(bus_code, seek_penalty, removable_media);
        let is_system_disk = device_number
            .zip(system_disk_number)
            .is_some_and(|(a, b)| a == b);

        let smart = query_smart_and_temperature(handle.0, kind, bus_code);

        let mut note = None;
        if matches!(kind, DiskKind::Unknown) {
            note = Some(
                "Type exact (SSD ou HDD) non confirmé par le contrôleur de stockage.".to_string(),
            );
        } else if matches!(kind, DiskKind::Removable) {
            note = Some("Support amovible ou connecté en USB.".to_string());
        }

        disks.push(PhysicalDiskInfo {
            device_number,
            model,
            bus_type,
            kind,
            size_bytes,
            is_system_disk,
            smart,
            provenance: if size_bytes.is_some() || bus_code.is_some() {
                MeasurementProvenance::Measured
            } else {
                MeasurementProvenance::Unavailable
            },
            note,
        });
    }

    disks.sort_by_key(|d| (!d.is_system_disk, d.device_number.unwrap_or(u32::MAX)));
    let volumes = collect_logical_volumes(system_drive_letter);

    (disks, volumes, warnings)
}

fn query_smart_and_temperature(
    handle: HANDLE,
    kind: DiskKind,
    bus_code: Option<STORAGE_BUS_TYPE>,
) -> Option<StorageSmartInfo> {
    if matches!(kind, DiskKind::Virtual) {
        return None;
    }

    let predict_failure = query_predict_failure(handle);
    let (temp_c, warn_temp_c) = query_storage_temperature(handle);

    match (predict_failure, temp_c) {
        (Some(true), _) => Some(StorageSmartInfo {
            predict_failure: Some(true),
            temperature_celsius: temp_c,
            warning_temperature_celsius: warn_temp_c,
            status_label_fr: "Alerte prédictive SMART signalée par le disque".to_string(),
            detail_note_fr: "Windows indique PredictFailure=1 : risque matériel possible, sauvegardez avant toute opération.".to_string(),
            provenance: MeasurementProvenance::Measured,
        }),
        (Some(false), _) => Some(StorageSmartInfo {
            predict_failure: Some(false),
            temperature_celsius: temp_c,
            warning_temperature_celsius: warn_temp_c,
            status_label_fr: "Aucune alerte SMART prédictive signalée".to_string(),
            detail_note_fr: "Indicateur Windows de base ; ne remplace pas la lecture complète des secteurs/usure et ne garantit pas contre une panne.".to_string(),
            provenance: MeasurementProvenance::Measured,
        }),
        (None, Some(t)) => Some(StorageSmartInfo {
            predict_failure: None,
            temperature_celsius: Some(t),
            warning_temperature_celsius: warn_temp_c,
            status_label_fr: "Température lue · statut SMART complet non exposé".to_string(),
            detail_note_fr: "Le contrôleur ou le niveau d'accès standard ne fournit pas PredictFailure.".to_string(),
            provenance: MeasurementProvenance::Measured,
        }),
        (None, None) => {
            let reason = if bus_code == Some(BusTypeUsb) || matches!(kind, DiskKind::Removable) {
                "Les ponts USB masquent souvent les données SMART."
            } else {
                "Non exposé par le pilote ou restreint en compte standard."
            };
            Some(StorageSmartInfo {
                predict_failure: None,
                temperature_celsius: None,
                warning_temperature_celsius: None,
                status_label_fr: "SMART indisponible".to_string(),
                detail_note_fr: reason.to_string(),
                provenance: MeasurementProvenance::Unavailable,
            })
        }
    }
}

fn query_predict_failure(handle: HANDLE) -> Option<bool> {
    let mut out = STORAGE_PREDICT_FAILURE::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_PREDICT_FAILURE,
            null(),
            0,
            (&mut out as *mut STORAGE_PREDICT_FAILURE).cast::<c_void>(),
            std::mem::size_of::<STORAGE_PREDICT_FAILURE>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && bytes_returned >= 4 {
        Some(out.PredictFailure != 0)
    } else {
        None
    }
}

fn query_storage_temperature(handle: HANDLE) -> (Option<i16>, Option<i16>) {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceTemperatureProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut buf = [0u8; 256];
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast::<c_void>(),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok == 0
        || (bytes_returned as usize) < std::mem::size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>()
    {
        return (None, None);
    }

    let desc = unsafe {
        buf.as_ptr()
            .cast::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>()
            .read_unaligned()
    };
    let valid_temp = |t: i16| -> Option<i16> { (-20..=120).contains(&t).then_some(t) };

    let current = if desc.InfoCount > 0 {
        valid_temp(desc.TemperatureInfo[0].Temperature)
    } else {
        None
    };
    let warning = valid_temp(desc.WarningTemperature);
    (current, warning)
}

fn collect_logical_volumes(system_drive: Option<char>) -> Vec<LogicalVolumeInfo> {
    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
    if len == 0 || (len as usize) > buf.len() {
        return Vec::new();
    }

    let slice = &buf[..len as usize];
    let mut volumes = Vec::new();
    for part in slice.split(|&c| c == 0) {
        if part.is_empty() {
            continue;
        }
        let root_str = String::from_utf16_lossy(part);
        let Some(letter) = root_str.chars().next().filter(|c| c.is_ascii_alphabetic()) else {
            continue;
        };

        let root_w = to_wide_null(&root_str);
        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let ok_space = unsafe {
            GetDiskFreeSpaceExW(
                root_w.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok_space == 0 || total_bytes == 0 {
            continue;
        }

        let mut fs_buf = [0u16; 64];
        let ok_fs = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        };
        let filesystem = if ok_fs != 0 {
            let s = from_wide_slice(&fs_buf);
            (!s.is_empty()).then_some(s)
        } else {
            None
        };

        let physical_disk_number = detect_drive_disk_number(letter);
        let is_system_volume = system_drive.is_some_and(|s| s.eq_ignore_ascii_case(&letter));

        volumes.push(LogicalVolumeInfo {
            drive_letter: format!("{}:", letter.to_ascii_uppercase()),
            filesystem,
            total_bytes,
            free_bytes: total_free,
            is_system_volume,
            physical_disk_number,
        });
    }

    volumes
}

fn detect_system_drive_letter() -> Option<char> {
    let mut win_dir = [0u16; 260];
    let len = unsafe { GetWindowsDirectoryW(win_dir.as_mut_ptr(), win_dir.len() as u32) };
    if len == 0 || (len as usize) > win_dir.len() {
        return None;
    }
    let dir_str = from_wide_slice(&win_dir[..len as usize]);
    dir_str.chars().next().filter(|c| c.is_ascii_alphabetic())
}

fn detect_drive_disk_number(drive_letter: char) -> Option<u32> {
    let volume_path = format!(r"\\.\{drive_letter}:");
    let handle = open_device(&volume_path, 0).ok()?;
    query_device_number(handle.0)
}

fn query_device_number(handle: HANDLE) -> Option<u32> {
    let mut dev_num = STORAGE_DEVICE_NUMBER::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            null(),
            0,
            (&mut dev_num as *mut STORAGE_DEVICE_NUMBER).cast::<c_void>(),
            std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && bytes_returned >= std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32 {
        Some(dev_num.DeviceNumber)
    } else {
        None
    }
}

struct ParsedDeviceDescriptor {
    model: String,
    bus_type: Option<STORAGE_BUS_TYPE>,
    removable_media: bool,
}

fn query_storage_device_descriptor(handle: HANDLE) -> Option<ParsedDeviceDescriptor> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut out_buf = [0u8; 1024];
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast::<c_void>(),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            out_buf.as_mut_ptr().cast::<c_void>(),
            out_buf.len() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok == 0 || (bytes_returned as usize) < std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return None;
    }

    let valid = &out_buf[..(bytes_returned as usize).min(out_buf.len())];
    let desc = unsafe {
        valid
            .as_ptr()
            .cast::<STORAGE_DEVICE_DESCRIPTOR>()
            .read_unaligned()
    };

    let vendor = extract_ascii_at(valid, desc.VendorIdOffset);
    let product = extract_ascii_at(valid, desc.ProductIdOffset);

    let model = match (vendor, product) {
        (Some(v), Some(p)) if !p.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) => {
            format!("{v} {p}")
        }
        (_, Some(p)) => p,
        (Some(v), None) => v,
        (None, None) => "Disque physique".to_string(),
    };

    Some(ParsedDeviceDescriptor {
        model,
        bus_type: Some(desc.BusType),
        removable_media: desc.RemovableMedia != 0,
    })
}

fn query_seek_penalty(handle: HANDLE) -> Option<bool> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut desc = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast::<c_void>(),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&mut desc as *mut DEVICE_SEEK_PENALTY_DESCRIPTOR).cast::<c_void>(),
            std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && bytes_returned >= std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32 {
        Some(desc.IncursSeekPenalty != 0)
    } else {
        None
    }
}

fn query_disk_size_bytes(handle: HANDLE) -> Option<u64> {
    let mut buf = [0u8; 256];
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            null(),
            0,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && (bytes_returned as usize) >= std::mem::size_of::<DISK_GEOMETRY_EX>() {
        let geom = unsafe { buf.as_ptr().cast::<DISK_GEOMETRY_EX>().read_unaligned() };
        u64::try_from(geom.DiskSize).ok().filter(|&s| s > 0)
    } else {
        None
    }
}

fn classify_disk_kind(
    bus: Option<STORAGE_BUS_TYPE>,
    incurs_seek_penalty: Option<bool>,
    removable_media: bool,
) -> DiskKind {
    if let Some(b) = bus {
        if b == BusTypeVirtual || b == BusTypeFileBackedVirtual || b == BusTypeSpaces {
            return DiskKind::Virtual;
        }
        if removable_media || b == BusTypeUsb || b == BusTypeSd {
            return DiskKind::Removable;
        }
        if b == BusTypeMmc {
            return DiskKind::Emmc;
        }
        if b == BusTypeNvme {
            return DiskKind::SsdNvme;
        }
        if incurs_seek_penalty == Some(true) {
            return DiskKind::Hdd;
        }
        if incurs_seek_penalty == Some(false) {
            if b == BusTypeSata || b == BusTypeAta || b == BusTypeAtapi {
                return DiskKind::SsdSata;
            }
            return DiskKind::SsdOtherBus;
        }
    }

    match incurs_seek_penalty {
        Some(true) => DiskKind::Hdd,
        Some(false) => DiskKind::SsdOtherBus,
        None => DiskKind::Unknown,
    }
}

fn bus_type_label(bus: STORAGE_BUS_TYPE) -> String {
    match bus {
        x if x == BusTypeNvme => "NVMe",
        x if x == BusTypeSata => "SATA",
        x if x == BusTypeAta | BusTypeAtapi => "ATA",
        x if x == BusTypeUsb => "USB",
        x if x == BusTypeMmc => "MMC / eMMC",
        x if x == BusTypeSd => "SD",
        x if x == BusTypeScsi => "SCSI",
        x if x == BusTypeSas => "SAS",
        x if x == BusTypeRAID => "RAID",
        x if x == BusTypeVirtual | BusTypeFileBackedVirtual => "Virtuel",
        x if x == BusTypeSpaces => "Storage Spaces",
        _ => "Autre / inconnu",
    }
    .to_string()
}
