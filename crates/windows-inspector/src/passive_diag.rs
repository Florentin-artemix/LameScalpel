//! Read-only passive diagnostics (Lot 2): bounded Windows Event Log counts
//! and dated Windows 11 compatibility evaluation without personal paths or usernames.

use lame_scalpel_domain::{
    CpuInfo, DiskKind, FirmwareMode, MemoryInfo, PassiveDiagnosticsSummary, PhysicalDiskInfo,
    SystemOverview,
};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::EventLog::{EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath};

use crate::win_helpers::to_wide_null;

const WINDOW_30_DAYS_MS: &str = "2592000000";

/// Collects passive Windows Event Log counts (WHEA, Kernel-Power 41, Disk errors)
/// and checks official Windows 11 criteria prudently.
pub fn collect_passive_diagnostics(
    system: &SystemOverview,
    cpu: &CpuInfo,
    memory: &MemoryInfo,
    disks: &[PhysicalDiskInfo],
) -> PassiveDiagnosticsSummary {
    let whea_query = format!(
        "*[System[Provider[@Name='Microsoft-Windows-WHEA-Logger'] and TimeCreated[timediff(@SystemTime) <= {WINDOW_30_DAYS_MS}]]]"
    );
    let kp_query = format!(
        "*[System[Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41 and TimeCreated[timediff(@SystemTime) <= {WINDOW_30_DAYS_MS}]]]"
    );
    let disk_query = format!(
        "*[System[(Provider[@Name='disk'] or Provider[@Name='storahci'] or Provider[@Name='stornvme']) and (Level=1 or Level=2 or Level=3) and TimeCreated[timediff(@SystemTime) <= {WINDOW_30_DAYS_MS}]]]"
    );

    let whea_events_30d = count_system_events(&whea_query);
    let kernel_power_unexpected_30d = count_system_events(&kp_query);
    let disk_errors_30d = count_system_events(&disk_query);

    let event_log_note_fr = match (whea_events_30d, kernel_power_unexpected_30d, disk_errors_30d) {
        (Some(w), Some(k), Some(d)) => format!(
            "Journaux système Windows (30 derniers jours) : {w} alerte(s) matérielle(s) WHEA, {k} arrêt(s) inattendu(s) Kernel-Power 41, {d} erreur(s)/avertissement(s) stockage. Note : un journal vide ne garantit pas l'absence d'incident (Windows peut avoir été réinstallé récemment)."
        ),
        _ => "Lecture partielle ou restreinte des journaux système Windows (compte standard). Ce relevé reste non concluant sans droits complémentaires.".to_string(),
    };

    let (windows11_eligible_estimate, windows11_notes_fr) =
        evaluate_windows11_eligibility(system, cpu, memory, disks);

    PassiveDiagnosticsSummary {
        whea_events_30d,
        kernel_power_unexpected_30d,
        disk_errors_30d,
        event_log_note_fr,
        thermal_zone_celsius: None,
        thermal_note_fr: "Aucun capteur thermique ACPI universel n'est exposé en compte standard sans pilote tiers : observez le bruit de ventilation et la chauffe lors de l'inspection guidée.".to_string(),
        windows11_eligible_estimate,
        windows11_notes_fr,
    }
}

fn count_system_events(xpath: &str) -> Option<u32> {
    let channel_w = to_wide_null("System");
    let query_w = to_wide_null(xpath);

    let handle = unsafe { EvtQuery(0, channel_w.as_ptr(), query_w.as_ptr(), EvtQueryChannelPath) };
    if handle == 0 {
        let _err = unsafe { GetLastError() };
        return None;
    }

    let mut total = 0u32;
    let mut events = [0isize; 32];
    let mut returned = 0u32;

    // Cap read to 500 events to remain strictly fast and bounded
    while total < 500 {
        let ok = unsafe {
            EvtNext(
                handle,
                events.len() as u32,
                events.as_mut_ptr(),
                500,
                0,
                &mut returned,
            )
        };
        if ok == 0 || returned == 0 {
            break;
        }
        let n = (returned as usize).min(events.len());
        for &ev in &events[..n] {
            if ev != 0 {
                unsafe {
                    EvtClose(ev);
                }
            }
        }
        total = total.saturating_add(n as u32);
    }

    unsafe {
        EvtClose(handle);
    }
    Some(total)
}

fn evaluate_windows11_eligibility(
    system: &SystemOverview,
    cpu: &CpuInfo,
    memory: &MemoryInfo,
    disks: &[PhysicalDiskInfo],
) -> (Option<bool>, Vec<String>) {
    let mut notes = Vec::new();
    let mut blockers = false;
    let mut uncertain = false;

    match system.firmware_mode {
        Some(FirmwareMode::Uefi) => notes.push("✓ Amorçage UEFI détecté.".to_string()),
        Some(FirmwareMode::LegacyBios) => {
            blockers = true;
            notes.push(
                "✕ Amorçage Legacy BIOS : Windows 11 officiel exige UEFI + Secure Boot."
                    .to_string(),
            );
        }
        _ => {
            uncertain = true;
            notes.push("⚠ Mode UEFI/BIOS non confirmé.".to_string());
        }
    }

    match system.tpm_present {
        Some(true) if system.tpm_version.as_deref() == Some("2.0") => {
            notes.push("✓ TPM 2.0 détecté.".to_string());
        }
        Some(true) => {
            blockers = true;
            notes.push(format!(
                "✕ TPM {} détecté (Windows 11 officiel exige TPM 2.0).",
                system.tpm_version.as_deref().unwrap_or("ancien")
            ));
        }
        Some(false) => {
            blockers = true;
            notes.push("✕ TPM 2.0 absent ou désactivé dans le BIOS.".to_string());
        }
        None => {
            uncertain = true;
            notes.push("⚠ État TPM non lu.".to_string());
        }
    }

    let ram_ok = memory
        .installed_bytes
        .or(memory.usable_bytes)
        .map(|b| b >= 4 * 1024 * 1024 * 1024 - 512 * 1024 * 1024);
    match ram_ok {
        Some(true) => notes.push("✓ RAM >= 4 Go.".to_string()),
        Some(false) => {
            blockers = true;
            notes.push("✕ RAM inférieure au minimum officiel Windows 11 (4 Go).".to_string());
        }
        None => uncertain = true,
    }

    let primary_disk_ok = disks
        .iter()
        .filter(|d| !matches!(d.kind, DiskKind::Removable | DiskKind::Virtual))
        .filter_map(|d| d.size_bytes)
        .max()
        .map(|b| b >= 60_000_000_000);
    match primary_disk_ok {
        Some(true) => notes.push("✓ Stockage >= 64 Go.".to_string()),
        Some(false) => {
            blockers = true;
            notes.push("✕ Stockage inférieur à 64 Go.".to_string());
        }
        None => uncertain = true,
    }

    // Check CPU generation heuristics (Intel >= 8th gen, AMD Ryzen >= 2000/3000)
    let model_lower = cpu
        .model_name
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if model_lower.contains("core(tm) i") || model_lower.contains("core(tm) ultra") {
        if let Some(gen_num) = cpu.generation_number {
            if gen_num >= 8 {
                notes.push(format!("✓ Processeur Intel {gen_num}e génération compatible (vérifier la liste exacte Microsoft)."));
            } else {
                blockers = true;
                notes.push(format!("✕ Processeur Intel {gen_num}e génération : non listé pour Windows 11 officiel (8e gén. minimum en général)."));
            }
        } else {
            uncertain = true;
            notes.push(
                "⚠ Génération CPU à vérifier dans la liste officielle Microsoft.".to_string(),
            );
        }
    } else if model_lower.contains("ryzen") {
        if let Some(series) = cpu.generation_number {
            if series >= 3 {
                notes.push(format!(
                    "✓ Processeur AMD Ryzen série {series}000 généralement pris en charge."
                ));
            } else {
                uncertain = true;
                notes.push(
                    "⚠ Ryzen série 1000/2000 : vérifier le modèle exact dans la liste Microsoft."
                        .to_string(),
                );
            }
        } else {
            uncertain = true;
        }
    } else {
        uncertain = true;
        notes.push("⚠ Compatibilité exacte du processeur à vérifier avec l'outil officiel PC Health Check Microsoft.".to_string());
    }

    let eligible = if blockers {
        Some(false)
    } else if uncertain {
        None
    } else {
        Some(true)
    };
    (eligible, notes)
}
