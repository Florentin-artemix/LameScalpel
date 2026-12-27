//! Read-only system, OS lifecycle, UEFI/Secure Boot, and TPM collector.

use lame_scalpel_domain::{FirmwareMode, OsSupportSummary, SystemOverview};
use windows_sys::Win32::System::SystemInformation::{
    FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType, GetNativeSystemInfo,
    PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64, PROCESSOR_ARCHITECTURE_INTEL,
    SYSTEM_INFO,
};
use windows_sys::Win32::System::TpmBaseServices::{
    TPM_DEVICE_INFO, TPM_VERSION_12, TPM_VERSION_20, Tbsi_GetDeviceInfo,
};

use crate::win_helpers::{read_hklm_dword, read_hklm_string};

const CURRENT_VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const BIOS_KEY: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
const SECURE_BOOT_KEY: &str = r"SYSTEM\CurrentControlSet\Control\SecureBoot\State";

/// Collects non-identifying system manufacturer, model, Windows version/build,
/// UEFI/SecureBoot/TPM state, and honest OS support lifecycle status.
pub fn collect_system_overview() -> SystemOverview {
    let manufacturer = read_hklm_string(BIOS_KEY, "SystemManufacturer");
    let model = read_hklm_string(BIOS_KEY, "SystemProductName");

    let raw_product = read_hklm_string(CURRENT_VERSION_KEY, "ProductName");
    let display_version = read_hklm_string(CURRENT_VERSION_KEY, "DisplayVersion")
        .or_else(|| read_hklm_string(CURRENT_VERSION_KEY, "ReleaseId"));
    let build_str = read_hklm_string(CURRENT_VERSION_KEY, "CurrentBuildNumber");
    let ubr = read_hklm_dword(CURRENT_VERSION_KEY, "UBR");

    let os_build_number = build_str.as_deref().and_then(|s| s.parse::<u32>().ok());

    let os_name = match (&raw_product, os_build_number) {
        (Some(name), Some(b)) if b >= 22000 && name.contains("Windows 10") => {
            let normalized = name.replacen("Windows 10", "Windows 11", 1);
            Some(match &display_version {
                Some(dv) => format!("{normalized} ({dv})"),
                None => normalized,
            })
        }
        (Some(name), _) => Some(match &display_version {
            Some(dv) => format!("{name} ({dv})"),
            None => name.clone(),
        }),
        (None, _) => None,
    };

    let os_build = match (build_str, ubr) {
        (Some(b), Some(u)) => Some(format!("{b}.{u}")),
        (Some(b), None) => Some(b),
        _ => None,
    };

    let mut sys_info = SYSTEM_INFO::default();
    unsafe {
        GetNativeSystemInfo(&mut sys_info);
    }
    let arch = unsafe { sys_info.Anonymous.Anonymous.wProcessorArchitecture };
    let os_architecture = Some(match arch {
        PROCESSOR_ARCHITECTURE_AMD64 => "64 bits (x86_64)".to_string(),
        PROCESSOR_ARCHITECTURE_ARM64 => "64 bits (ARM64)".to_string(),
        PROCESSOR_ARCHITECTURE_INTEL => "32 bits (x86)".to_string(),
        other => format!("Architecture code {other}"),
    });

    let firmware_mode = read_firmware_mode();
    let secure_boot_enabled =
        read_hklm_dword(SECURE_BOOT_KEY, "UEFISecureBootEnabled").map(|v| v == 1);
    let (tpm_present, tpm_version) = read_tpm_info();
    let is_virtual_machine_hint = detect_vm_hint(manufacturer.as_deref(), model.as_deref());
    let os_support = evaluate_os_support(
        os_name.as_deref(),
        display_version.as_deref(),
        os_build_number,
    );

    SystemOverview {
        manufacturer,
        model,
        os_name,
        os_build,
        os_build_number,
        os_architecture,
        firmware_mode: Some(firmware_mode),
        secure_boot_enabled,
        tpm_present,
        tpm_version,
        is_virtual_machine_hint,
        os_support,
    }
}

fn read_firmware_mode() -> FirmwareMode {
    let mut fw_type = 0;
    let ok = unsafe { GetFirmwareType(&mut fw_type) };
    if ok == 0 {
        return FirmwareMode::Unknown;
    }
    match fw_type {
        x if x == FirmwareTypeUefi => FirmwareMode::Uefi,
        x if x == FirmwareTypeBios => FirmwareMode::LegacyBios,
        _ => FirmwareMode::Unknown,
    }
}

fn read_tpm_info() -> (Option<bool>, Option<String>) {
    let mut info = TPM_DEVICE_INFO {
        structVersion: 1,
        ..Default::default()
    };
    let rc = unsafe {
        Tbsi_GetDeviceInfo(
            std::mem::size_of::<TPM_DEVICE_INFO>() as u32,
            (&mut info as *mut TPM_DEVICE_INFO).cast(),
        )
    };
    if rc != 0 {
        return (Some(false), None);
    }
    let ver = match info.tpmVersion {
        TPM_VERSION_20 => "2.0".to_string(),
        TPM_VERSION_12 => "1.2".to_string(),
        _ => "Version non précisée".to_string(),
    };
    (Some(true), Some(ver))
}

fn evaluate_os_support(
    os_name: Option<&str>,
    display_version: Option<&str>,
    build: Option<u32>,
) -> Option<OsSupportSummary> {
    let b = build?;
    let name_lower = os_name.unwrap_or_default().to_ascii_lowercase();

    if b < 22000 {
        if name_lower.contains("ltsc") || name_lower.contains("ltsb") {
            return Some(OsSupportSummary {
                status_label_fr: "Windows 10 LTSC (cycle long selon édition)".to_string(),
                needs_attention: false,
                explanation_fr: "Les éditions LTSC ont un calendrier spécifique ; vérifiez les mises à jour Windows Update.".to_string(),
            });
        }
        return Some(OsSupportSummary {
            status_label_fr: "Windows 10 standard — fin de support par défaut (oct. 2025)"
                .to_string(),
            needs_attention: true,
            explanation_fr: "Windows 10 standard n'est plus maintenu gratuitement par défaut depuis octobre 2025 (sauf programme ESU éventuel, non garanti ici). Vérifiez si la machine est compatible Windows 11.".to_string(),
        });
    }

    let dv = display_version.unwrap_or_default();
    if b >= 26100 {
        Some(OsSupportSummary {
            status_label_fr: format!("Windows 11 ({dv}) — version actuelle"),
            needs_attention: false,
            explanation_fr: "Version Windows 11 récente. Vérifiez simplement que Windows Update s'exécute sans erreur.".to_string(),
        })
    } else if b >= 22631 {
        Some(OsSupportSummary {
            status_label_fr: format!("Windows 11 ({dv})"),
            needs_attention: false,
            explanation_fr: "Windows 11 maintenu selon édition ; vérifiez les mises à jour de sécurité disponibles.".to_string(),
        })
    } else {
        Some(OsSupportSummary {
            status_label_fr: format!("Windows 11 ancien build ({b})"),
            needs_attention: true,
            explanation_fr: "Cette version initiale de Windows 11 arrive en fin de cycle : une mise à niveau vers 24H2/25H2 peut être nécessaire.".to_string(),
        })
    }
}

fn detect_vm_hint(manufacturer: Option<&str>, model: Option<&str>) -> Option<bool> {
    let combined = format!(
        "{} {}",
        manufacturer.unwrap_or_default(),
        model.unwrap_or_default()
    )
    .to_ascii_lowercase();

    if combined.trim().is_empty() {
        return None;
    }

    let vm_markers = [
        "vmware",
        "virtualbox",
        "vbox",
        "qemu",
        "kvm",
        "virtual machine",
        "xen",
        "parallels",
        "bochs",
    ];
    Some(vm_markers.iter().any(|m| combined.contains(m)))
}
