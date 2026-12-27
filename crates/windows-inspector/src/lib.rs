//! Windows read-only hardware acquisition and bounded interactive test helpers.
//!
//! Uses only native Windows APIs (Registry, SysInfo, Power, SetupAPI, Storage IOCTLs,
//! DXGI, Media Foundation, WinMM audio, Event Log) with zero internet access, zero
//! system modification, and standard-user compatibility.

pub mod battery;
pub mod cpu;
pub mod display;
pub mod gpu;
pub mod interactive_tests;
pub mod memory;
pub mod passive_diag;
pub mod peripherals;
pub mod storage;
pub mod system;
pub mod win_helpers;

use std::time::Instant;

use lame_scalpel_domain::HardwareSnapshot;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

pub use interactive_tests::{
    AudioTestChannel, BoundedActiveCheckReport, WebcamFrameRgba, capture_webcam_preview_frame,
    measure_microphone_level, play_audio_test_tone, run_bounded_cpu_check, run_bounded_ram_check,
    run_bounded_storage_read_check, snapshot_usb_and_disk_set,
};
pub use win_helpers::{prompt_open_file, prompt_save_file};

/// Abstraction over hardware inspection so tests can inject offline fixtures.
pub trait HardwareSnapshotProvider {
    fn collect(&self) -> HardwareSnapshot;
}

/// Live Windows read-only hardware snapshot provider.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsHardwareProvider;

impl HardwareSnapshotProvider for WindowsHardwareProvider {
    fn collect(&self) -> HardwareSnapshot {
        collect_hardware_snapshot()
    }
}

/// Collects full read-only hardware, firmware, display, GPU, peripherals, and passive log snapshot.
pub fn collect_hardware_snapshot() -> HardwareSnapshot {
    let started = Instant::now();

    let system = system::collect_system_overview();
    let cpu = cpu::collect_cpu_info();
    let memory = memory::collect_memory_info();
    let (disks, volumes, mut warnings) = storage::collect_storage();
    let gpus = gpu::collect_gpus();
    let display = display::collect_display_info();
    let peripherals = peripherals::collect_peripherals();
    let battery = battery::collect_battery_info();
    let passive_diag = passive_diag::collect_passive_diagnostics(&system, &cpu, &memory, &disks);

    if system.is_virtual_machine_hint == Some(true) {
        warnings.push(
            "Environnement virtuel détecté : une VM ne valide ni la batterie physique ni le matériel réel."
                .to_string(),
        );
    }

    let collected_at_local = format_local_datetime();
    let collection_duration_ms = started.elapsed().as_millis() as u64;

    HardwareSnapshot {
        system,
        cpu,
        memory,
        disks,
        volumes,
        gpus,
        display,
        peripherals,
        battery,
        passive_diag,
        collected_at_local,
        collection_duration_ms,
        warnings,
    }
}

fn format_local_datetime() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:02}/{:02}/{:04} à {:02}:{:02}:{:02}",
        st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute, st.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lame_scalpel_domain::{
        summarize_battery, summarize_cpu, summarize_disks, summarize_display, summarize_gpu,
        summarize_memory, summarize_peripherals, summarize_system,
    };

    #[test]
    fn live_windows_snapshot_reads_extended_inventory_without_panic() {
        let snapshot = collect_hardware_snapshot();

        assert!(snapshot.cpu.model_name.is_some());
        assert!(snapshot.cpu.physical_cores.is_some_and(|c| c >= 1));
        assert!(snapshot.cpu.logical_processors.is_some_and(|l| l >= 1));
        assert!(snapshot.memory.usable_bytes.is_some_and(|b| b > 0));
        assert!(!snapshot.disks.is_empty());
        assert!(!snapshot.volumes.is_empty());
        assert!(!snapshot.gpus.is_empty());
        assert!(snapshot.display.width_px.is_some());

        assert!(!summarize_system(&snapshot.system).headline_fr.is_empty());
        assert!(!summarize_cpu(&snapshot.cpu).headline_fr.is_empty());
        assert!(!summarize_memory(&snapshot.memory).headline_fr.is_empty());
        assert!(!summarize_disks(&snapshot.disks).headline_fr.is_empty());
        assert!(!summarize_gpu(&snapshot.gpus).headline_fr.is_empty());
        assert!(!summarize_display(&snapshot.display).headline_fr.is_empty());
        assert!(
            !summarize_peripherals(&snapshot.peripherals)
                .headline_fr
                .is_empty()
        );
        assert!(!summarize_battery(&snapshot.battery).headline_fr.is_empty());
    }

    #[test]
    fn cpu_generation_parser_identifies_intel_and_ryzen() {
        assert_eq!(
            cpu::parse_cpu_generation("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz"),
            (Some("Intel Core 8e génération".to_string()), Some(8))
        );
        assert_eq!(
            cpu::parse_cpu_generation("Intel(R) Core(TM) i7-4700MQ CPU @ 2.40GHz"),
            (Some("Intel Core 4e génération".to_string()), Some(4))
        );
        assert_eq!(
            cpu::parse_cpu_generation("AMD Ryzen 5 5500U with Radeon Graphics"),
            (Some("AMD Ryzen série 5000".to_string()), Some(5))
        );
        assert_eq!(
            cpu::parse_cpu_generation("Processeur générique inconnu"),
            (None, None)
        );
    }
}
