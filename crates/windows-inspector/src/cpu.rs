//! Read-only processor inventory using Windows Registry, SysInfo, Threading, and Power APIs.

use std::ffi::c_void;
use std::ptr::null;

use lame_scalpel_domain::{CpuInfo, MeasurementProvenance};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows_sys::Win32::System::Power::{
    CallNtPowerInformation, PROCESSOR_POWER_INFORMATION, ProcessorInformation,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64,
    PROCESSOR_ARCHITECTURE_ARM64, PROCESSOR_ARCHITECTURE_INTEL, RelationProcessorCore, SYSTEM_INFO,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows_sys::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};

use crate::win_helpers::{read_hklm_dword, read_hklm_string};

const CPU0_KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";

/// Reads CPU model, family/generation, physical/logical cores, frequencies, and virtualization.
pub fn collect_cpu_info() -> CpuInfo {
    let model_name = read_hklm_string(CPU0_KEY, "ProcessorNameString");
    let vendor = read_hklm_string(CPU0_KEY, "VendorIdentifier");
    let reg_mhz = read_hklm_dword(CPU0_KEY, "~MHz");

    let (family_generation, generation_number) = model_name
        .as_deref()
        .map(parse_cpu_generation)
        .unwrap_or((None, None));

    let mut sys_info = SYSTEM_INFO::default();
    unsafe {
        GetNativeSystemInfo(&mut sys_info);
    }
    let arch_code = unsafe { sys_info.Anonymous.Anonymous.wProcessorArchitecture };
    let architecture = Some(match arch_code {
        PROCESSOR_ARCHITECTURE_AMD64 => "x86_64 (64 bits)".to_string(),
        PROCESSOR_ARCHITECTURE_ARM64 => "ARM64 (64 bits)".to_string(),
        PROCESSOR_ARCHITECTURE_INTEL => "x86 (32 bits)".to_string(),
        other => format!("Code {other}"),
    });

    let mut notes = Vec::new();
    let (physical_cores, logical_from_topology) = match read_core_topology() {
        Ok((phys, log)) => (Some(phys), Some(log)),
        Err(err) => {
            notes.push(format!("Topologie cœurs partielle (code API {err})."));
            (None, None)
        }
    };

    let fallback_logical =
        (sys_info.dwNumberOfProcessors > 0).then_some(sys_info.dwNumberOfProcessors);
    let logical_processors = logical_from_topology.or(fallback_logical);

    let (power_max_mhz, power_current_mhz) = match logical_processors {
        Some(n) => read_power_frequencies(n as usize),
        None => (None, None),
    };

    let nominal_mhz = reg_mhz.or(power_max_mhz);
    let max_mhz = power_max_mhz;
    let current_mhz = power_current_mhz;

    let virt_enabled = unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) != 0 };
    let virtualization_supported = Some(virt_enabled);

    let provenance = if model_name.is_some() && physical_cores.is_some() {
        MeasurementProvenance::Measured
    } else if model_name.is_some() {
        MeasurementProvenance::FirmwareDeclared
    } else {
        MeasurementProvenance::Unavailable
    };

    CpuInfo {
        model_name,
        vendor,
        family_generation,
        generation_number,
        architecture,
        physical_cores,
        logical_processors,
        nominal_mhz,
        max_mhz,
        current_mhz,
        virtualization_supported,
        provenance,
        notes,
    }
}

/// Identifies Intel Core / Core Ultra and AMD Ryzen families/generations without guessing unknown models.
pub fn parse_cpu_generation(model: &str) -> (Option<String>, Option<u32>) {
    let lower = model.to_ascii_lowercase();

    if lower.contains("core(tm) ultra") || lower.contains("core ultra") {
        for tok in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
            if tok.len() == 3
                && tok.chars().all(|c| c.is_ascii_digit())
                && let Some(series) = tok.chars().next().and_then(|c| c.to_digit(10))
            {
                return (
                    Some(format!("Intel Core Ultra (Série {series})")),
                    Some(14 + series),
                );
            }
        }
    }

    if lower.contains("core(tm) i") || lower.contains("core i") {
        // Look for tokens like "i5-8250u", "i7-1165g7", "i5-1345u", or "i7 620m"
        let cleaned = lower.replace(['(', ')', '@'], " ");
        for part in cleaned.split_whitespace() {
            if let Some(after_dash) = part
                .strip_prefix("i3-")
                .or_else(|| part.strip_prefix("i5-"))
                .or_else(|| part.strip_prefix("i7-"))
                .or_else(|| part.strip_prefix("i9-"))
            {
                let digits: String = after_dash
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if digits.len() == 4 {
                    if let Ok(g) = digits[..1].parse::<u32>() {
                        return (Some(format!("Intel Core {g}e génération")), Some(g));
                    }
                } else if digits.len() == 5 {
                    if let Ok(g) = digits[..2].parse::<u32>() {
                        return (Some(format!("Intel Core {g}e génération")), Some(g));
                    }
                } else if digits.len() == 3 {
                    return (Some("Intel Core 1re génération".to_string()), Some(1));
                }
            }
        }
    }

    if lower.contains("ryzen") {
        let cleaned = lower.replace(['(', ')', '-'], " ");
        for tok in cleaned.split_whitespace() {
            let digits_len = tok.bytes().take_while(|b| b.is_ascii_digit()).count();
            let suffix = &tok[digits_len..];
            if digits_len == 4
                && suffix.chars().all(|c| c.is_ascii_alphabetic())
                && let Some(series) = tok.chars().next().and_then(|c| c.to_digit(10))
            {
                return (Some(format!("AMD Ryzen série {series}000")), Some(series));
            }
        }
        return (Some("AMD Ryzen".to_string()), None);
    }

    if lower.contains("celeron") {
        return (Some("Intel Celeron (entrée de gamme)".to_string()), None);
    }
    if lower.contains("pentium") {
        return (Some("Intel Pentium".to_string()), None);
    }
    if lower.contains("xeon") {
        return (Some("Intel Xeon (station / serveur)".to_string()), None);
    }

    (None, None)
}

fn read_core_topology() -> Result<(u32, u32), u32> {
    let mut len: u32 = 0;
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len);
    }
    let err = unsafe { GetLastError() };
    if err != ERROR_INSUFFICIENT_BUFFER || len == 0 || len > 1024 * 1024 {
        return Err(err);
    }

    let mut buffer = vec![0u8; len as usize];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer
                .as_mut_ptr()
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            &mut len,
        )
    };
    if ok == 0 {
        return Err(unsafe { GetLastError() });
    }

    let valid_len = (len as usize).min(buffer.len());
    let mut offset = 0usize;
    let mut physical_cores = 0u32;
    let mut logical_processors = 0u32;

    while offset + std::mem::size_of::<u32>() * 2 <= valid_len {
        let entry_ptr = unsafe {
            buffer
                .as_ptr()
                .add(offset)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
        };
        let relationship =
            unsafe { std::ptr::addr_of!((*entry_ptr).Relationship).read_unaligned() };
        let entry_size = unsafe { std::ptr::addr_of!((*entry_ptr).Size).read_unaligned() } as usize;
        if entry_size == 0 || offset + entry_size > valid_len {
            break;
        }

        if relationship == RelationProcessorCore {
            physical_cores += 1;
            let proc_rel =
                unsafe { std::ptr::addr_of!((*entry_ptr).Anonymous.Processor).read_unaligned() };
            let group_count = proc_rel.GroupCount as usize;
            let groups_base =
                unsafe { std::ptr::addr_of!((*entry_ptr).Anonymous.Processor.GroupMask) }
                    .cast::<u8>();
            let group_size = std::mem::size_of_val(&proc_rel.GroupMask[0]);

            for g in 0..group_count {
                let g_offset = (groups_base as usize - buffer.as_ptr() as usize) + g * group_size;
                if g_offset + group_size <= offset + entry_size {
                    let mask_ptr = unsafe { buffer.as_ptr().add(g_offset).cast::<usize>() };
                    let mask = unsafe { mask_ptr.read_unaligned() };
                    logical_processors += mask.count_ones();
                }
            }
        }

        offset += entry_size;
    }

    if physical_cores == 0 {
        return Err(0);
    }

    Ok((physical_cores, logical_processors))
}

pub(crate) fn read_power_frequencies(logical_count: usize) -> (Option<u32>, Option<u32>) {
    if logical_count == 0 || logical_count > 1024 {
        return (None, None);
    }

    let mut entries = vec![PROCESSOR_POWER_INFORMATION::default(); logical_count];
    let out_bytes = (entries.len() * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            null(),
            0,
            entries.as_mut_ptr().cast::<c_void>(),
            out_bytes,
        )
    };
    if status != 0 {
        return (None, None);
    }

    let max_mhz = entries.iter().map(|e| e.MaxMhz).filter(|&m| m > 0).max();
    let current_mhz = entries
        .iter()
        .map(|e| e.CurrentMhz)
        .filter(|&m| m > 0)
        .max();
    (max_mhz, current_mhz)
}
