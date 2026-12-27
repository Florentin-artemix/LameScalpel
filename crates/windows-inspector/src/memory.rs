//! Read-only physical and OS-usable memory collector plus SMBIOS Type 16/17 parser.

use lame_scalpel_domain::{MeasurementProvenance, MemoryInfo, MemorySlotInfo};
use windows_sys::Win32::System::SystemInformation::{
    GetPhysicallyInstalledSystemMemory, GetSystemFirmwareTable, GlobalMemoryStatusEx,
    MEMORYSTATUSEX, RSMB,
};

/// Collects installed RAM, Windows-usable/available RAM, and SMBIOS Type 16/17 slots.
pub fn collect_memory_info() -> MemoryInfo {
    let mut notes = Vec::new();

    let mut installed_kb: u64 = 0;
    let installed_ok = unsafe { GetPhysicallyInstalledSystemMemory(&mut installed_kb) };
    let installed_bytes = if installed_ok != 0 && installed_kb > 0 {
        Some(installed_kb.saturating_mul(1024))
    } else {
        notes.push("RAM physique installée non confirmée par SMBIOS.".to_string());
        None
    };

    let mut mem_status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let status_ok = unsafe { GlobalMemoryStatusEx(&mut mem_status) };
    let (usable_bytes, available_bytes, memory_load_percent) = if status_ok != 0 {
        (
            Some(mem_status.ullTotalPhys),
            Some(mem_status.ullAvailPhys),
            Some(mem_status.dwMemoryLoad),
        )
    } else {
        notes.push("État mémoire Windows (GlobalMemoryStatusEx) indisponible.".to_string());
        (None, None, None)
    };

    let smbios = read_smbios_memory_details();
    let fallback_total_slots = if smbios.slots.is_empty() {
        None
    } else {
        Some(smbios.slots.len() as u32)
    };
    let total_slots_declared = smbios.total_slots.or(fallback_total_slots);
    let occupied_slots = if smbios.slots.is_empty() {
        None
    } else {
        Some(smbios.slots.iter().filter(|s| s.populated).count() as u32)
    };
    let free_slots_declared = total_slots_declared
        .zip(occupied_slots)
        .map(|(tot, occ)| tot.saturating_sub(occ));

    let provenance = match (installed_bytes, usable_bytes) {
        (Some(_), Some(_)) => MeasurementProvenance::Measured,
        (Some(_), None) => MeasurementProvenance::FirmwareDeclared,
        (None, Some(_)) => MeasurementProvenance::Measured,
        (None, None) => MeasurementProvenance::Unavailable,
    };

    MemoryInfo {
        installed_bytes,
        usable_bytes,
        available_bytes,
        memory_load_percent,
        total_slots_declared,
        occupied_slots,
        free_slots_declared,
        max_capacity_firmware_bytes: smbios.max_capacity_bytes,
        slots: smbios.slots,
        provenance,
        notes,
    }
}

#[derive(Default)]
struct SmbiosMemoryParsed {
    total_slots: Option<u32>,
    max_capacity_bytes: Option<u64>,
    slots: Vec<MemorySlotInfo>,
}

fn read_smbios_memory_details() -> SmbiosMemoryParsed {
    let needed = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    if needed == 0 || needed > 2 * 1024 * 1024 {
        return SmbiosMemoryParsed::default();
    }
    let mut raw = vec![0u8; needed as usize];
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, raw.as_mut_ptr(), needed) };
    if written < 8 || (written as usize) > raw.len() {
        return SmbiosMemoryParsed::default();
    }

    // RawSMBIOSData header is 8 bytes: Used20CallingMethod(1), Major(1), Minor(1), DmiRev(1), Length(4)
    let table_len = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    let table_end = (8 + table_len).min(written as usize);
    let table = &raw[8..table_end];

    let mut parsed = SmbiosMemoryParsed::default();
    let mut pos = 0usize;

    while pos + 4 <= table.len() {
        let rec_type = table[pos];
        let rec_len = table[pos + 1] as usize;
        if rec_len < 4 || pos + rec_len > table.len() {
            break;
        }
        let formatted = &table[pos..pos + rec_len];

        // Locate end of double-null-terminated string-set
        let mut str_pos = pos + rec_len;
        while str_pos + 1 < table.len() {
            if table[str_pos] == 0 && table[str_pos + 1] == 0 {
                str_pos += 2;
                break;
            }
            str_pos += 1;
        }
        if str_pos <= pos + rec_len {
            break;
        }
        let strings_slice = &table[pos + rec_len..str_pos.min(table.len())];

        match rec_type {
            // Type 16: Physical Memory Array (Location == 0x03 System board)
            16 if rec_len >= 15 => {
                let location = formatted[4];
                if location == 0x03 {
                    let max_kb = u32::from_le_bytes([
                        formatted[7],
                        formatted[8],
                        formatted[9],
                        formatted[10],
                    ]);
                    if max_kb != 0x8000_0000 && max_kb > 0 {
                        parsed.max_capacity_bytes = Some(u64::from(max_kb).saturating_mul(1024));
                    } else if rec_len >= 23 {
                        let ext_bytes = u64::from_le_bytes([
                            formatted[15],
                            formatted[16],
                            formatted[17],
                            formatted[18],
                            formatted[19],
                            formatted[20],
                            formatted[21],
                            formatted[22],
                        ]);
                        if ext_bytes > 0 {
                            parsed.max_capacity_bytes = Some(ext_bytes);
                        }
                    }
                    let num_devices = u16::from_le_bytes([formatted[13], formatted[14]]);
                    if num_devices > 0 && num_devices <= 64 {
                        parsed.total_slots = Some(u32::from(num_devices));
                    }
                }
            }
            // Type 17: Memory Device
            17 if rec_len >= 21 => {
                let size_raw = u16::from_le_bytes([formatted[12], formatted[13]]);
                let size_bytes = if size_raw == 0 || size_raw == 0xFFFF {
                    None
                } else if size_raw == 0x7FFF && rec_len >= 32 {
                    let ext_mb = u32::from_le_bytes([
                        formatted[28],
                        formatted[29],
                        formatted[30],
                        formatted[31],
                    ]) & 0x7FFF_FFFF;
                    (ext_mb > 0).then_some(u64::from(ext_mb) * 1024 * 1024)
                } else if (size_raw & 0x8000) != 0 {
                    // Size in KiB
                    let kb = u64::from(size_raw & 0x7FFF);
                    Some(kb * 1024)
                } else {
                    // Size in MiB
                    Some(u64::from(size_raw) * 1024 * 1024)
                };

                let populated = size_bytes.is_some();
                let form_code = formatted[14];
                let locator_idx = formatted[16];
                let mem_type_code = formatted[18];

                let locator = read_smbios_string(strings_slice, locator_idx)
                    .unwrap_or_else(|| format!("Slot {}", parsed.slots.len() + 1));

                let speed_mts = if rec_len >= 34 {
                    let conf = u16::from_le_bytes([formatted[32], formatted[33]]);
                    if conf > 0 && conf < 0xFFFF {
                        Some(u32::from(conf))
                    } else {
                        let base_spd = u16::from_le_bytes([formatted[21], formatted[22]]);
                        (base_spd > 0 && base_spd < 0xFFFF).then_some(u32::from(base_spd))
                    }
                } else if rec_len >= 23 {
                    let base_spd = u16::from_le_bytes([formatted[21], formatted[22]]);
                    (base_spd > 0 && base_spd < 0xFFFF).then_some(u32::from(base_spd))
                } else {
                    None
                };

                let memory_type = smbios_memory_type(mem_type_code).map(str::to_string);
                let form_factor = smbios_form_factor(form_code).map(str::to_string);
                let is_soldered_hint =
                    form_code == 0x0B || matches!(mem_type_code, 0x1B | 0x1C | 0x1D | 0x1E | 0x23);

                parsed.slots.push(MemorySlotInfo {
                    locator,
                    populated,
                    size_bytes,
                    memory_type,
                    form_factor,
                    configured_speed_mts: speed_mts,
                    is_soldered_hint,
                });
            }
            127 => break, // End-of-table
            _ => {}
        }

        pos = str_pos;
    }

    parsed
}

fn read_smbios_string(strings: &[u8], index: u8) -> Option<String> {
    if index == 0 {
        return None;
    }
    let mut cur = 1u8;
    let mut start = 0usize;
    while start < strings.len() {
        let rel_end = strings[start..].iter().position(|&b| b == 0)?;
        let end = start + rel_end;
        if end == start {
            break;
        }
        if cur == index {
            let text = String::from_utf8_lossy(&strings[start..end])
                .trim()
                .to_string();
            return (!text.is_empty()).then_some(text);
        }
        cur = cur.saturating_add(1);
        start = end + 1;
    }
    None
}

fn smbios_memory_type(code: u8) -> Option<&'static str> {
    match code {
        0x12 => Some("DDR"),
        0x13 => Some("DDR2"),
        0x18 => Some("DDR3"),
        0x1A => Some("DDR4"),
        0x1B => Some("LPDDR"),
        0x1C => Some("LPDDR2"),
        0x1D => Some("LPDDR3"),
        0x1E => Some("LPDDR4"),
        0x22 => Some("DDR5"),
        0x23 => Some("LPDDR5"),
        _ => None,
    }
}

fn smbios_form_factor(code: u8) -> Option<&'static str> {
    match code {
        0x09 => Some("DIMM"),
        0x0B => Some("Mémoire intégrée / soudée"),
        0x0D => Some("SO-DIMM (portable)"),
        _ => None,
    }
}
