//! Read-only GPU adapter collector via DXGI separating dedicated VRAM from shared system RAM.

use std::collections::HashMap;

use lame_scalpel_domain::{GpuAdapterInfo, MeasurementProvenance};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

use crate::win_helpers::{from_wide_slice, list_hklm_subkeys, read_hklm_string};

const DISPLAY_CLASS_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// Enumerates hardware GPU adapters via DXGI without fragile assumptions.
pub fn collect_gpus() -> Vec<GpuAdapterInfo> {
    let driver_versions = read_display_driver_versions();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };

    let mut gpus = Vec::new();
    let mut idx = 0u32;

    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };

        // Ignore Microsoft Basic Render Driver (software adapter)
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
            continue;
        }

        let name = from_wide_slice(&desc.Description);
        if name.is_empty() {
            continue;
        }

        let vendor = match desc.VendorId {
            0x8086 => Some("Intel".to_string()),
            0x10DE => Some("NVIDIA".to_string()),
            0x1002 | 0x1022 => Some("AMD".to_string()),
            0x1414 => Some("Microsoft".to_string()),
            _ => None,
        };

        let dedicated = desc.DedicatedVideoMemory as u64;
        let shared = desc.SharedSystemMemory as u64;

        let is_integrated_hint = match desc.VendorId {
            0x8086 => Some(dedicated <= 512 * 1024 * 1024),
            0x10DE => Some(false),
            0x1002 => Some(dedicated <= 1024 * 1024 * 1024),
            _ => None,
        };

        let driver_version = find_matching_driver_version(&driver_versions, &name);

        gpus.push(GpuAdapterInfo {
            name,
            vendor,
            is_integrated_hint,
            dedicated_vram_bytes: Some(dedicated),
            shared_system_bytes: Some(shared),
            driver_version,
            provenance: MeasurementProvenance::Measured,
        });
    }

    gpus
}

fn read_display_driver_versions() -> HashMap<String, String> {
    let mut map = HashMap::new();
    for sub in list_hklm_subkeys(DISPLAY_CLASS_KEY) {
        if !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let path = format!(r"{DISPLAY_CLASS_KEY}\{sub}");
        if let (Some(desc), Some(ver)) = (
            read_hklm_string(&path, "DriverDesc"),
            read_hklm_string(&path, "DriverVersion"),
        ) {
            map.insert(desc.to_ascii_lowercase(), ver);
        }
    }
    map
}

fn find_matching_driver_version(map: &HashMap<String, String>, gpu_name: &str) -> Option<String> {
    let lower = gpu_name.to_ascii_lowercase();
    if let Some(exact) = map.get(&lower) {
        return Some(exact.clone());
    }
    map.iter()
        .find(|(k, _)| lower.contains(k.as_str()) || k.contains(lower.as_str()))
        .map(|(_, v)| v.clone())
}
