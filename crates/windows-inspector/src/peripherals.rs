//! Read-only peripherals, audio endpoints, cameras, and PnP error collector (no MAC/SSID/serials).

use lame_scalpel_domain::PeripheralsSummary;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    GUID_DEVCLASS_BLUETOOTH, GUID_DEVCLASS_CAMERA, GUID_DEVCLASS_DISPLAY, GUID_DEVCLASS_NET,
    GUID_DEVCLASS_USB,
};
use windows_sys::Win32::Media::Audio::{
    WAVEINCAPSW, WAVEOUTCAPSW, waveInGetDevCapsW, waveInGetNumDevs, waveOutGetDevCapsW,
    waveOutGetNumDevs,
};

use crate::win_helpers::{enumerate_class_devices, from_wide_slice};

/// Collects present network/Bluetooth/camera/audio/USB peripherals and any PnP problem flags.
pub fn collect_peripherals() -> PeripheralsSummary {
    let mut pnp_error_devices = Vec::new();

    // Network adapters (excluding virtual/tunnel/miniport adapters, never MAC/SSID)
    let mut network_adapters = Vec::new();
    let mut wifi_present = false;
    let mut ethernet_present = false;
    for dev in enumerate_class_devices(&GUID_DEVCLASS_NET) {
        let lower = dev.name.to_ascii_lowercase();
        if lower.contains("wan miniport")
            || lower.contains("kernel debug")
            || lower.contains("virtualbox")
            || lower.contains("vmware")
            || lower.contains("hyper-v")
            || lower.contains("tap-")
            || lower.contains("tap ")
            || lower.contains("tun ")
            || lower.contains("expressvpn")
            || lower.contains("openvpn")
            || lower.contains("wireguard")
            || lower.contains("tailscale")
            || lower.contains("wi-fi direct virtual")
        {
            continue;
        }
        // PnP problem_code 22 = CM_PROB_DISABLED (intentionally disabled by user/profile)
        if dev.has_pnp_problem && dev.problem_code != 22 {
            pnp_error_devices.push(format!("{} (code PnP {})", dev.name, dev.problem_code));
        }
        if lower.contains("wi-fi")
            || lower.contains("wifi")
            || lower.contains("wireless")
            || lower.contains("wlan")
            || lower.contains("802.11")
        {
            wifi_present = true;
        } else if lower.contains("ethernet")
            || lower.contains("gbe")
            || lower.contains("gigabit")
            || lower.contains("lan")
            || lower.contains("pcie")
        {
            ethernet_present = true;
        }
        network_adapters.push(dev.name);
    }

    let mut bluetooth_adapters = Vec::new();
    for dev in enumerate_class_devices(&GUID_DEVCLASS_BLUETOOTH) {
        let lower = dev.name.to_ascii_lowercase();
        if lower.contains("enumerator") || lower.contains("transport") {
            continue;
        }
        if dev.has_pnp_problem {
            pnp_error_devices.push(format!("{} (code PnP {})", dev.name, dev.problem_code));
        }
        bluetooth_adapters.push(dev.name);
    }

    let mut cameras = Vec::new();
    for dev in enumerate_class_devices(&GUID_DEVCLASS_CAMERA) {
        if dev.has_pnp_problem {
            pnp_error_devices.push(format!("{} (code PnP {})", dev.name, dev.problem_code));
        }
        cameras.push(dev.name);
    }

    for dev in enumerate_class_devices(&GUID_DEVCLASS_DISPLAY) {
        if dev.has_pnp_problem {
            pnp_error_devices.push(format!("{} (code PnP {})", dev.name, dev.problem_code));
        }
    }

    let usb_devs = enumerate_class_devices(&GUID_DEVCLASS_USB);
    let mut usb_controllers_count = 0u32;
    for dev in usb_devs {
        let lower = dev.name.to_ascii_lowercase();
        if lower.contains("host controller") || lower.contains("contrôleur hôte") {
            usb_controllers_count += 1;
        }
        if dev.has_pnp_problem {
            pnp_error_devices.push(format!("{} (code PnP {})", dev.name, dev.problem_code));
        }
    }

    let audio_outputs = collect_wave_out_names();
    let audio_inputs = collect_wave_in_names();

    PeripheralsSummary {
        wifi_present: Some(wifi_present),
        ethernet_present: Some(ethernet_present),
        network_adapters,
        bluetooth_adapters,
        audio_outputs,
        audio_inputs,
        cameras,
        usb_controllers_count,
        pnp_error_devices,
    }
}

fn collect_wave_out_names() -> Vec<String> {
    let count = unsafe { waveOutGetNumDevs() };
    let mut names = Vec::new();
    for i in 0..count {
        let mut caps: WAVEOUTCAPSW = unsafe { std::mem::zeroed() };
        if unsafe {
            waveOutGetDevCapsW(
                i as usize,
                &mut caps,
                std::mem::size_of::<WAVEOUTCAPSW>() as u32,
            )
        } == 0
        {
            let sz = caps.szPname;
            let name = from_wide_slice(&sz);
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    names
}

fn collect_wave_in_names() -> Vec<String> {
    let count = unsafe { waveInGetNumDevs() };
    let mut names = Vec::new();
    for i in 0..count {
        let mut caps: WAVEINCAPSW = unsafe { std::mem::zeroed() };
        if unsafe {
            waveInGetDevCapsW(
                i as usize,
                &mut caps,
                std::mem::size_of::<WAVEINCAPSW>() as u32,
            )
        } == 0
        {
            let sz = caps.szPname;
            let name = from_wide_slice(&sz);
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    names
}
