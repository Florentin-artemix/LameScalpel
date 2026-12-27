//! Read-only battery collector combining GetSystemPowerStatus and SetupAPI Battery IOCTLs.

use std::ffi::c_void;
use std::ptr::null_mut;

use lame_scalpel_domain::{BatteryInfo, BatteryPresence, MeasurementProvenance};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Power::{
    BATTERY_CHARGING, BATTERY_DISCHARGING, BATTERY_INFORMATION, BATTERY_POWER_ON_LINE,
    BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_TAG_INVALID, BATTERY_UNKNOWN_CAPACITY,
    BATTERY_WAIT_STATUS, BatteryDeviceName, BatteryInformation, GUID_DEVICE_BATTERY,
    GetSystemPowerStatus, IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS,
    IOCTL_BATTERY_QUERY_TAG, SYSTEM_POWER_STATUS,
};

use crate::win_helpers::{enumerate_device_interface_paths, from_wide_slice, open_device};

const BATTERY_FLAG_CHARGING: u8 = 8;
const BATTERY_FLAG_NO_SYSTEM_BATTERY: u8 = 128;

/// Collects battery presence, charge, design vs full capacity, and cycle count.
pub fn collect_battery_info() -> BatteryInfo {
    let mut notes = Vec::new();

    let mut sys_power = SYSTEM_POWER_STATUS::default();
    let power_ok = unsafe { GetSystemPowerStatus(&mut sys_power) } != 0;

    let ac_connected = if power_ok {
        match sys_power.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    } else {
        None
    };

    let charge_from_sys = if power_ok && sys_power.BatteryLifePercent <= 100 {
        Some(sys_power.BatteryLifePercent)
    } else {
        None
    };

    let no_sys_battery = power_ok && (sys_power.BatteryFlag & BATTERY_FLAG_NO_SYSTEM_BATTERY) != 0;

    let paths = match enumerate_device_interface_paths(&GUID_DEVICE_BATTERY) {
        Ok(p) => p,
        Err(err) => {
            notes.push(format!("Énumération batterie impossible (code {err})."));
            if no_sys_battery {
                return BatteryInfo {
                    presence: BatteryPresence::Absent,
                    device_name: None,
                    ac_connected,
                    charge_percent: None,
                    state_label_fr: "Aucune batterie détectée par Windows".to_string(),
                    design_capacity_mwh: None,
                    full_charge_capacity_mwh: None,
                    cycle_count: None,
                    provenance: MeasurementProvenance::Measured,
                    notes,
                };
            }
            return BatteryInfo {
                presence: BatteryPresence::Indeterminate,
                device_name: None,
                ac_connected,
                charge_percent: charge_from_sys,
                state_label_fr: "Accès détaillé batterie indisponible".to_string(),
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                provenance: if charge_from_sys.is_some() {
                    MeasurementProvenance::Measured
                } else {
                    MeasurementProvenance::Unavailable
                },
                notes,
            };
        }
    };

    if paths.is_empty() {
        let presence = if no_sys_battery || power_ok {
            BatteryPresence::Absent
        } else {
            BatteryPresence::Indeterminate
        };
        return BatteryInfo {
            presence,
            device_name: None,
            ac_connected,
            charge_percent: None,
            state_label_fr: if matches!(presence, BatteryPresence::Absent) {
                "Aucune batterie système détectée (absente, retirée ou PC fixe)".to_string()
            } else {
                "État batterie non lisible".to_string()
            },
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
            provenance: if power_ok {
                MeasurementProvenance::Measured
            } else {
                MeasurementProvenance::Unavailable
            },
            notes,
        };
    }

    // Aggregate across detected batteries (typically 1; dual-battery ThinkPads exist on Bukavu market).
    let mut total_design: u64 = 0;
    let mut total_full: u64 = 0;
    let mut have_design = false;
    let mut have_full = false;
    let mut max_cycles: Option<u32> = None;
    let mut names: Vec<String> = Vec::new();
    let mut any_charging = power_ok && (sys_power.BatteryFlag & BATTERY_FLAG_CHARGING) != 0;
    let mut any_discharging = false;
    let mut any_ac = ac_connected.unwrap_or(false);
    let mut detail_access_denied = false;

    for path in &paths {
        let handle = match open_device(path, GENERIC_READ | GENERIC_WRITE) {
            Ok(h) => h,
            Err(err) => {
                if err == ERROR_ACCESS_DENIED {
                    detail_access_denied = true;
                }
                match open_device(path, GENERIC_READ) {
                    Ok(h) => h,
                    Err(_) => continue,
                }
            }
        };

        let Some(tag) = query_battery_tag(handle.0) else {
            continue;
        };

        if let Some(name) = query_battery_name(handle.0, tag) {
            names.push(name);
        }

        if let Some(info) = query_battery_information(handle.0, tag) {
            if info.DesignedCapacity != 0 && info.DesignedCapacity != BATTERY_UNKNOWN_CAPACITY {
                total_design = total_design.saturating_add(u64::from(info.DesignedCapacity));
                have_design = true;
            }
            if info.FullChargedCapacity != 0 && info.FullChargedCapacity != BATTERY_UNKNOWN_CAPACITY
            {
                total_full = total_full.saturating_add(u64::from(info.FullChargedCapacity));
                have_full = true;
            }
            if info.CycleCount > 0 {
                max_cycles = Some(max_cycles.map_or(info.CycleCount, |c| c.max(info.CycleCount)));
            }
        }

        if let Some(status) = query_battery_status(handle.0, tag) {
            if (status.PowerState & BATTERY_CHARGING) != 0 {
                any_charging = true;
            }
            if (status.PowerState & BATTERY_DISCHARGING) != 0 {
                any_discharging = true;
            }
            if (status.PowerState & BATTERY_POWER_ON_LINE) != 0 {
                any_ac = true;
            }
        }
    }

    if detail_access_denied && !have_design {
        notes.push(
            "Le pilote batterie a limité l'accès détaillé (capacité d'usure indisponible sans droits complémentaires)."
                .to_string(),
        );
    }
    if paths.len() > 1 {
        notes.push(format!(
            "{} batteries détectées (capacités cumulées).",
            paths.len()
        ));
    }

    let state_label_fr = if no_sys_battery && !have_design && charge_from_sys.is_none() {
        "Interface batterie détectée sans cellule active (batterie retirée ou vide)".to_string()
    } else if any_charging {
        "En charge sur secteur".to_string()
    } else if any_discharging {
        "Décharge sur batterie".to_string()
    } else if any_ac {
        "Branché sur secteur (stable)".to_string()
    } else {
        "État d'alimentation non précisé".to_string()
    };

    let presence = if no_sys_battery && !have_design && charge_from_sys.is_none() {
        BatteryPresence::Absent
    } else {
        BatteryPresence::Present
    };

    BatteryInfo {
        presence,
        device_name: if names.is_empty() {
            None
        } else {
            Some(names.join(" + "))
        },
        ac_connected: ac_connected.or(Some(any_ac)),
        charge_percent: charge_from_sys,
        state_label_fr,
        design_capacity_mwh: if have_design {
            Some(total_design)
        } else {
            None
        },
        full_charge_capacity_mwh: if have_full { Some(total_full) } else { None },
        cycle_count: max_cycles,
        provenance: if have_design || charge_from_sys.is_some() {
            MeasurementProvenance::Measured
        } else {
            MeasurementProvenance::Unavailable
        },
        notes,
    }
}

fn query_battery_tag(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<u32> {
    let wait_ms: u32 = 0;
    let mut tag: u32 = BATTERY_TAG_INVALID;
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_TAG,
            (&wait_ms as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
            (&mut tag as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && tag != BATTERY_TAG_INVALID {
        Some(tag)
    } else {
        None
    }
}

fn query_battery_information(
    handle: windows_sys::Win32::Foundation::HANDLE,
    tag: u32,
) -> Option<BATTERY_INFORMATION> {
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryInformation,
        AtRate: 0,
    };
    let mut info = BATTERY_INFORMATION::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            (&query as *const BATTERY_QUERY_INFORMATION).cast::<c_void>(),
            std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
            (&mut info as *mut BATTERY_INFORMATION).cast::<c_void>(),
            std::mem::size_of::<BATTERY_INFORMATION>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && bytes_returned >= std::mem::size_of::<BATTERY_INFORMATION>() as u32 {
        Some(info)
    } else {
        None
    }
}

fn query_battery_name(handle: windows_sys::Win32::Foundation::HANDLE, tag: u32) -> Option<String> {
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryDeviceName,
        AtRate: 0,
    };
    let mut buf = [0u16; 128];
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            (&query as *const BATTERY_QUERY_INFORMATION).cast::<c_void>(),
            std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
            buf.as_mut_ptr().cast::<c_void>(),
            (buf.len() * 2) as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok == 0 || bytes_returned == 0 {
        return None;
    }
    let u16_count = ((bytes_returned as usize) / 2).min(buf.len());
    let name = from_wide_slice(&buf[..u16_count]);
    if name.is_empty() { None } else { Some(name) }
}

fn query_battery_status(
    handle: windows_sys::Win32::Foundation::HANDLE,
    tag: u32,
) -> Option<BATTERY_STATUS> {
    let wait = BATTERY_WAIT_STATUS {
        BatteryTag: tag,
        Timeout: 0,
        PowerState: 0,
        LowCapacity: 0,
        HighCapacity: 0,
    };
    let mut status = BATTERY_STATUS::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_STATUS,
            (&wait as *const BATTERY_WAIT_STATUS).cast::<c_void>(),
            std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
            (&mut status as *mut BATTERY_STATUS).cast::<c_void>(),
            std::mem::size_of::<BATTERY_STATUS>() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    if ok != 0 && bytes_returned >= std::mem::size_of::<BATTERY_STATUS>() as u32 {
        Some(status)
    } else {
        None
    }
}
