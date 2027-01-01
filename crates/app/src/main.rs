#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod keyboard;
mod viewmodel;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use keyboard::{KeyboardLayout, KeyboardTracker};
use lame_scalpel_domain::{
    BatteryPresence, ComponentCardSummary, HardwareSnapshot, MachineKind, MeasurementProvenance,
    PurchaseCondition, TestOutcome, VendorClaims, compute_battery_capacity_percent,
    format_capacity_dual, format_machine_name, summarize_battery, summarize_cpu, summarize_disks,
    summarize_display, summarize_gpu, summarize_memory, summarize_peripherals, summarize_system,
};
use lame_scalpel_knowledge_engine::{KnowledgeBase, UpgradeOption};
use lame_scalpel_reports::{
    export_html_report, import_report_json, serialize_report_json, write_text_atomic,
};
use lame_scalpel_windows_inspector::{
    AudioTestChannel, capture_webcam_preview_frame, collect_hardware_snapshot,
    measure_microphone_level, play_audio_test_tone, prompt_open_file, prompt_save_file,
    run_bounded_cpu_check, run_bounded_ram_check, run_bounded_storage_read_check,
    snapshot_usb_and_disk_set,
};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use viewmodel::{
    ACTIVE_CPU_ID, ACTIVE_RAM_ID, ACTIVE_STORAGE_ID, AppSessionState, GuidedStepId,
    parse_claimed_storage_type, parse_optional_u32, parse_optional_u64, parse_price_currency,
};

slint::include_modules!();

struct CliOptions {
    prefer_femtovg: bool,
    start_dark: bool,
    initial_tab: i32,
    dump_snapshot_path: Option<PathBuf>,
}

fn parse_cli_options() -> CliOptions {
    let mut prefer_femtovg = false;
    let mut start_dark = false;
    let mut initial_tab = 0;
    let mut dump_snapshot_path = None;
    let mut args = std::env::args_os().skip(1);

    while let Some(arg) = args.next() {
        if arg == "--femtovg" {
            prefer_femtovg = true;
        } else if arg == "--dark" {
            start_dark = true;
        } else if arg == "--about" {
            initial_tab = 6;
        } else if arg == "--tab"
            && let Some(val) = args.next()
            && let Ok(tab) = val.to_string_lossy().parse::<i32>()
        {
            initial_tab = tab.clamp(0, 6);
        } else if arg == "--dump-snapshot"
            && let Some(path) = args.next()
        {
            dump_snapshot_path = Some(PathBuf::from(path));
        }
    }

    CliOptions {
        prefer_femtovg,
        start_dark,
        initial_tab,
        dump_snapshot_path,
    }
}

fn detect_portable_mode() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(".portable").exists()))
        .unwrap_or(false)
}

fn select_renderer(prefer_femtovg: bool) -> Result<&'static str, slint::PlatformError> {
    if prefer_femtovg {
        slint::BackendSelector::new()
            .renderer_name("femtovg".into())
            .select()?;
        return Ok("Rendu : matériel OpenGL (FemtoVG)");
    }

    // Default to Slint's CPU software renderer on Windows so older/mixed Intel/AMD GPUs
    // never open a blank white OpenGL surface.
    slint::BackendSelector::new()
        .renderer_name("software".into())
        .select()?;
    Ok("Rendu : logiciel (compatible tout GPU)")
}

fn status_kind_int(status: lame_scalpel_domain::InspectionStatus) -> i32 {
    match status {
        lame_scalpel_domain::InspectionStatus::Observed => 0,
        lame_scalpel_domain::InspectionStatus::ToVerify => 1,
        lame_scalpel_domain::InspectionStatus::ProblemObserved => 2,
        lame_scalpel_domain::InspectionStatus::Unavailable => 3,
    }
}

fn placeholder_snapshot() -> HardwareSnapshot {
    HardwareSnapshot {
        system: Default::default(),
        cpu: lame_scalpel_domain::CpuInfo {
            model_name: None,
            vendor: None,
            family_generation: None,
            generation_number: None,
            architecture: None,
            physical_cores: None,
            logical_processors: None,
            nominal_mhz: None,
            max_mhz: None,
            current_mhz: None,
            virtualization_supported: None,
            provenance: MeasurementProvenance::Unavailable,
            notes: vec![],
        },
        memory: lame_scalpel_domain::MemoryInfo {
            installed_bytes: None,
            usable_bytes: None,
            available_bytes: None,
            memory_load_percent: None,
            total_slots_declared: None,
            occupied_slots: None,
            free_slots_declared: None,
            max_capacity_firmware_bytes: None,
            slots: vec![],
            provenance: MeasurementProvenance::Unavailable,
            notes: vec![],
        },
        disks: vec![],
        volumes: vec![],
        gpus: vec![],
        display: lame_scalpel_domain::DisplayInfo {
            adapter_name: None,
            width_px: None,
            height_px: None,
            refresh_hz: None,
            dpi: None,
            scale_percent: None,
            monitor_count: 0,
            provenance: MeasurementProvenance::Unavailable,
        },
        peripherals: Default::default(),
        battery: lame_scalpel_domain::BatteryInfo {
            presence: BatteryPresence::Indeterminate,
            device_name: None,
            ac_connected: None,
            charge_percent: None,
            state_label_fr: "En attente".to_string(),
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
            provenance: MeasurementProvenance::Unavailable,
            notes: vec![],
        },
        passive_diag: Default::default(),
        collected_at_local: String::new(),
        collection_duration_ms: 0,
        warnings: vec![],
    }
}

fn card_to_ui(card: &ComponentCardSummary) -> HardwareCardRow {
    HardwareCardRow {
        title: card.title_fr.into(),
        status_symbol: card.status.symbol().into(),
        status_label: card.status.label_fr().into(),
        status_kind: status_kind_int(card.status),
        headline: card.headline_fr.as_str().into(),
        details_text: card.details_fr.join("\n").into(),
        plain_note: card.plain_note_fr.as_str().into(),
        provenance: card.provenance_fr.as_str().into(),
    }
}

fn build_technical_details_text(snapshot: &HardwareSnapshot) -> String {
    let mut lines = Vec::new();

    if snapshot.memory.slots.is_empty() {
        lines.push("• Emplacements RAM SMBIOS : non exposés par le firmware.".to_string());
    } else {
        for slot in &snapshot.memory.slots {
            let cap = slot
                .size_bytes
                .map(format_capacity_dual)
                .unwrap_or_else(|| "vide".to_string());
            let kind = slot.memory_type.as_deref().unwrap_or("");
            let form = slot.form_factor.as_deref().unwrap_or("");
            let speed = slot
                .configured_speed_mts
                .map(|s| format!("{s} MT/s"))
                .unwrap_or_default();
            let soldered = if slot.is_soldered_hint {
                " [soudée ou format carte]"
            } else {
                ""
            };
            lines.push(format!(
                "• Emplacement {} : {cap} {kind} {form} {speed}{soldered}",
                slot.locator
            ));
        }
    }

    if !snapshot.volumes.is_empty() {
        lines.push("• Partitions / volumes logiques montés :".to_string());
        for vol in &snapshot.volumes {
            let fs = vol.filesystem.as_deref().unwrap_or("FS inconnu");
            let sys = if vol.is_system_volume {
                " [Système]"
            } else {
                ""
            };
            lines.push(format!(
                "  - {} ({fs}{sys}) : libre {} / total {}",
                vol.drive_letter,
                format_capacity_dual(vol.free_bytes),
                format_capacity_dual(vol.total_bytes),
            ));
        }
    }

    for disk in &snapshot.disks {
        if let Some(smart) = &disk.smart {
            let temp = smart
                .temperature_celsius
                .map(|t| format!(" · {t} °C"))
                .unwrap_or_default();
            lines.push(format!(
                "• SMART {} : {}{temp} ({})",
                disk.model, smart.status_label_fr, smart.detail_note_fr
            ));
        }
    }

    if snapshot.peripherals.pnp_error_devices.is_empty() {
        lines.push(
            "• Gestionnaire de périphériques PnP : aucune erreur de pilote détectée.".to_string(),
        );
    } else {
        lines.push(format!(
            "• Périphériques PnP en erreur ({}) : {}",
            snapshot.peripherals.pnp_error_devices.len(),
            snapshot.peripherals.pnp_error_devices.join(" ; ")
        ));
    }

    if !snapshot.warnings.is_empty() {
        lines.push(format!(
            "• Avertissements collecte : {}",
            snapshot.warnings.join(" | ")
        ));
    }

    lines.join("\n")
}

fn build_passive_diag_text(snapshot: &HardwareSnapshot) -> String {
    let p = &snapshot.passive_diag;
    let whea = p
        .whea_events_30d
        .map(|n| n.to_string())
        .unwrap_or_else(|| "indisponible".to_string());
    let kp41 = p
        .kernel_power_unexpected_30d
        .map(|n| n.to_string())
        .unwrap_or_else(|| "indisponible".to_string());
    let disk_err = p
        .disk_errors_30d
        .map(|n| n.to_string())
        .unwrap_or_else(|| "indisponible".to_string());
    let temp = p
        .thermal_zone_celsius
        .map(|c| format!("{c} °C"))
        .unwrap_or_else(|| p.thermal_note_fr.clone());
    let w11 = match p.windows11_eligible_estimate {
        Some(true) => {
            "Critères de base apparemment réunis (sous réserve liste officielle Microsoft CPU)"
        }
        Some(false) => "Au moins un prérequis matériel Windows 11 manque",
        None => "Estimation partielle",
    };

    format!(
        "• Événements 30 j : Erreurs matérielles WHEA = {whea} · Arrêts brutaux Kernel-Power 41 = {kp41} · Erreurs disque = {disk_err}\n  {}\n• Capteur thermique Windows : {temp}\n• Éligibilité Windows 11 estimée : {w11}\n  {}",
        p.event_log_note_fr,
        p.windows11_notes_fr.join(" · ")
    )
}

fn build_charger_summary_text(snapshot: &HardwareSnapshot) -> String {
    let b = &snapshot.battery;
    match b.presence {
        BatteryPresence::Present => {
            let ac = match b.ac_connected {
                Some(true) => "Secteur branché",
                Some(false) => "Sur batterie (chargeur non détecté)",
                None => "État secteur inconnu",
            };
            let wear =
                compute_battery_capacity_percent(b.design_capacity_mwh, b.full_charge_capacity_mwh)
                    .map(|p| format!("{p} % de la capacité d'origine"))
                    .unwrap_or_else(|| "capacité non lue".to_string());
            let pct = b
                .charge_percent
                .map(|p| format!("{p} %"))
                .unwrap_or_else(|| "—".to_string());
            format!(
                "{ac} · Charge actuelle : {pct} ({}) · Santé : {wear}",
                b.state_label_fr
            )
        }
        BatteryPresence::Absent => {
            "Aucune batterie détectée (PC de bureau ou batterie retirée).".to_string()
        }
        BatteryPresence::Indeterminate => "État batterie non lu.".to_string(),
    }
}

fn sync_keyboard_ui(app: &AppWindow, tracker: &KeyboardTracker) {
    let mut rows: [Vec<KeyboardKeyUi>; 5] = Default::default();
    for key in &tracker.keys {
        if key.row < 5 {
            rows[key.row].push(KeyboardKeyUi {
                label: key.label.as_str().into(),
                width_tenths: key.width_tenths,
                tested: key.tested,
            });
        }
    }
    app.set_kbd_row_0(ModelRc::new(VecModel::from(std::mem::take(&mut rows[0]))));
    app.set_kbd_row_1(ModelRc::new(VecModel::from(std::mem::take(&mut rows[1]))));
    app.set_kbd_row_2(ModelRc::new(VecModel::from(std::mem::take(&mut rows[2]))));
    app.set_kbd_row_3(ModelRc::new(VecModel::from(std::mem::take(&mut rows[3]))));
    app.set_kbd_row_4(ModelRc::new(VecModel::from(std::mem::take(&mut rows[4]))));
    app.set_keyboard_qwerty(matches!(tracker.layout, KeyboardLayout::Qwerty));
    app.set_keyboard_tested_count(tracker.tested_count() as i32);
    app.set_keyboard_total_count(tracker.total_count() as i32);
}

fn sync_state_to_ui(app: &AppWindow, state: &AppSessionState) {
    let snap = &state.snapshot;
    let machine = format_machine_name(
        snap.system.manufacturer.as_deref(),
        snap.system.model.as_deref(),
        " ",
        "PC Windows détecté",
    );
    app.set_machine_banner(machine.into());
    app.set_os_banner(snap.system.os_name.as_deref().unwrap_or("").into());
    app.set_kb_version(state.kb.manifest.kb_version.as_str().into());
    app.set_collection_status(
        if snap.collected_at_local.is_empty() {
            "Lecture matérielle en cours...".to_string()
        } else {
            format!(
                "Relevé du {} ({} ms) — lecture seule",
                snap.collected_at_local, snap.collection_duration_ms
            )
        }
        .into(),
    );

    let cards = vec![
        card_to_ui(&summarize_system(&snap.system)),
        card_to_ui(&summarize_cpu(&snap.cpu)),
        card_to_ui(&summarize_memory(&snap.memory)),
        card_to_ui(&summarize_disks(&snap.disks)),
        card_to_ui(&summarize_gpu(&snap.gpus)),
        card_to_ui(&summarize_display(&snap.display)),
        card_to_ui(&summarize_peripherals(&snap.peripherals)),
        card_to_ui(&summarize_battery(&snap.battery)),
    ];
    let (mut observed, mut to_verify, mut problem, mut unavailable) = (0, 0, 0, 0);
    for c in &cards {
        match c.status_kind {
            0 => observed += 1,
            1 => to_verify += 1,
            2 => problem += 1,
            _ => unavailable += 1,
        }
    }
    app.set_summary_observed_count(observed);
    app.set_summary_verify_count(to_verify);
    app.set_summary_problem_count(problem);
    app.set_summary_unavailable_count(unavailable);
    app.set_hardware_cards(ModelRc::new(VecModel::from(cards)));
    app.set_mon_pc_technical_details(build_technical_details_text(snap).into());
    app.set_passive_diagnostics_text(build_passive_diag_text(snap).into());
    app.set_physical_charger_summary(build_charger_summary_text(snap).into());

    let guided: Vec<GuidedStepSummaryUi> = state
        .guided_results
        .iter()
        .enumerate()
        .map(|(i, rec)| GuidedStepSummaryUi {
            step_index: i as i32,
            title: rec.title_fr.as_str().into(),
            category: rec.category_fr.as_str().into(),
            status_symbol: rec.outcome.symbol().into(),
            status_label: rec.outcome.label_fr().into(),
            status_kind: status_kind_int(rec.outcome.status_kind()),
            summary: rec.summary_fr.as_str().into(),
            evidence: rec.evidence_fr.as_str().into(),
        })
        .collect();
    app.set_guided_steps(ModelRc::new(VecModel::from(guided)));

    let active: Vec<ActiveCheckUi> = state
        .active_results
        .iter()
        .map(|rec| ActiveCheckUi {
            test_id: rec.id.as_str().into(),
            title: rec.title_fr.as_str().into(),
            status_symbol: rec.outcome.symbol().into(),
            status_label: rec.outcome.label_fr().into(),
            status_kind: status_kind_int(rec.outcome.status_kind()),
            summary: rec.summary_fr.as_str().into(),
            evidence: rec.evidence_fr.as_str().into(),
        })
        .collect();
    app.set_active_checks(ModelRc::new(VecModel::from(active)));

    let advice: Vec<AdviceCardUi> = state
        .advice_cards
        .iter()
        .map(|a| AdviceCardUi {
            severity_kind: status_kind_int(a.severity),
            severity_symbol: a.severity.symbol().into(),
            severity_label: a.severity.label_fr().into(),
            title: a.title_fr.as_str().into(),
            happening: a.happening_fr.as_str().into(),
            means: a.means_fr.as_str().into(),
            free_action: a.free_action_fr.as_str().into(),
            upgrade_option: a.upgrade_option_fr.as_str().into(),
            check_before_spending: a.check_before_spending_fr.as_str().into(),
            source_label: a.source_label.as_str().into(),
        })
        .collect();
    app.set_advice_cards(ModelRc::new(VecModel::from(advice)));

    let model_lc = snap
        .system
        .model
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let oems: Vec<OemGuideUi> = state
        .kb
        .oem_families
        .iter()
        .filter(|oem| model_lc.is_empty() || oem.keywords.iter().any(|k| model_lc.contains(k)))
        .map(|oem| OemGuideUi {
            family_name: oem.family_name.as_str().into(),
            summary: oem.summary_fr.as_str().into(),
            check_before_buying: oem.check_before_buying_fr.as_str().into(),
            source_label: state.kb.source_title(&oem.source_id).into(),
        })
        .collect();
    app.set_oem_guides(ModelRc::new(VecModel::from(oems)));

    let usages: Vec<UsageRowUi> = state
        .usage_assessments
        .iter()
        .map(|u| UsageRowUi {
            title: u.title_fr.as_str().into(),
            verdict_symbol: u.verdict.symbol().into(),
            verdict_label: u.verdict.label_fr().into(),
            verdict_kind: status_kind_int(u.verdict.status_kind()),
            explanation: u.explanation_fr.as_str().into(),
            examples: u.examples_fr.as_str().into(),
            alternatives: u.lighter_alternatives_fr.as_str().into(),
            internet_note: u.requires_internet_note_fr.as_str().into(),
            source_label: u.source_label.as_str().into(),
        })
        .collect();
    app.set_usage_rows(ModelRc::new(VecModel::from(usages)));

    let filter_labels: Vec<SharedString> = state
        .kb
        .usages
        .iter()
        .map(|u| SharedString::from(u.title_fr.as_str()))
        .collect();
    app.set_usage_filter_labels(ModelRc::new(VecModel::from(filter_labels)));

    app.set_sim_feasibility(state.upgrade_sim.feasibility_fr.as_str().into());
    app.set_sim_before(state.upgrade_sim.before_summary_fr.as_str().into());
    app.set_sim_after(state.upgrade_sim.after_summary_fr.as_str().into());
    app.set_sim_improves(state.upgrade_sim.what_improves_fr.as_str().into());
    app.set_sim_unchanged(state.upgrade_sim.what_does_not_change_fr.as_str().into());
    app.set_sim_checks(state.upgrade_sim.checks_required_fr.as_str().into());

    let comparisons: Vec<ClaimComparisonUi> = state
        .claim_comparisons
        .iter()
        .map(|c| ClaimComparisonUi {
            field: c.field_fr.as_str().into(),
            claimed: c.claimed_fr.as_str().into(),
            detected: c.detected_fr.as_str().into(),
            source: c.source_fr.as_str().into(),
            status_symbol: c.status.symbol().into(),
            status_label: c.status.label_fr().into(),
            status_kind: status_kind_int(c.status.inspection_status()),
            explanation: c.explanation_fr.as_str().into(),
        })
        .collect();
    app.set_claim_comparisons(ModelRc::new(VecModel::from(comparisons)));

    let pcs: Vec<ComparedPcUi> = state
        .multi_pc_comparison()
        .into_iter()
        .map(|pc| ComparedPcUi {
            label: pc.label.into(),
            date: pc.date.into(),
            price_display: pc.price_display.into(),
            cpu_summary: pc.cpu_summary.into(),
            ram_summary: pc.ram_summary.into(),
            storage_summary: pc.storage_summary.into(),
            battery_summary: pc.battery_summary.into(),
            gpu_summary: pc.gpu_summary.into(),
            tests_done_summary: pc.tests_done_summary.into(),
            focus_usage_summary: pc.focus_usage_summary.into(),
            alerts_count: pc.alerts_count as i32,
        })
        .collect();
    app.set_multi_pc_rows(ModelRc::new(VecModel::from(pcs)));

    let tested_done = state
        .all_recorded_tests()
        .iter()
        .filter(|t| !matches!(t.outcome, TestOutcome::NotStarted))
        .count();
    let preview = format!(
        "Machine : {}\nContexte : {} · {}\nÉléments matériels : 8 rubriques relevées le {}\nAnnonce vendeur : {} champ(s) comparé(s)\nTests complétés / marqués : {} / {}\nConseils générés : {} piste(s)\nFormat d'export : fichier HTML autonome (adapté mobile / WhatsApp, logo officiel LAME intégré, aucun script) ou JSON structuré v1.0.",
        app.get_machine_banner(),
        state.purchase_condition.label_fr(),
        state.machine_kind.label_fr(),
        snap.collected_at_local,
        state.claim_comparisons.len(),
        tested_done,
        state.all_recorded_tests().len(),
        state.advice_cards.len(),
    );
    app.set_report_preview_text(preview.into());
}

fn read_claims_from_ui(app: &AppWindow) -> VendorClaims {
    VendorClaims {
        machine_label: app.get_claim_machine().to_string(),
        cpu_claim: app.get_claim_cpu().to_string(),
        ram_gb: parse_optional_u32(&app.get_claim_ram_gb()),
        storage_gb: parse_optional_u32(&app.get_claim_storage_gb()),
        storage_type: parse_claimed_storage_type(app.get_claim_storage_type_idx()),
        gpu_claim: app.get_claim_gpu().to_string(),
        screen_claim: String::new(),
        battery_claimed_new: match app.get_claim_battery_new_idx() {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        },
        battery_hours_claimed: None,
        price_amount: parse_optional_u64(&app.get_claim_price_amount()),
        price_currency: parse_price_currency(app.get_claim_price_currency_idx()),
    }
}

fn trigger_async_refresh(app: &AppWindow, state: &Arc<Mutex<AppSessionState>>) {
    app.set_is_loading_snapshot(true);
    app.set_collection_status("Lecture matérielle Windows en cours...".into());
    let weak = app.as_weak();
    let state_arc = Arc::clone(state);

    thread::spawn(move || {
        let snapshot = collect_hardware_snapshot();
        if let Ok(mut guard) = state_arc.lock() {
            guard.update_snapshot(snapshot);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(handle) = weak.upgrade()
                && let Ok(guard) = state_arc.lock()
            {
                sync_state_to_ui(&handle, &guard);
                handle.set_is_loading_snapshot(false);
            }
        });
    });
}

fn format_plain_text_snapshot(snapshot: &HardwareSnapshot) -> String {
    let cards = [
        summarize_system(&snapshot.system),
        summarize_cpu(&snapshot.cpu),
        summarize_memory(&snapshot.memory),
        summarize_disks(&snapshot.disks),
        summarize_gpu(&snapshot.gpus),
        summarize_display(&snapshot.display),
        summarize_peripherals(&snapshot.peripherals),
        summarize_battery(&snapshot.battery),
    ];

    let mut out = format!(
        "LAME Scalpel — Relevé technique local (lecture seule)\nCollecté le : {} ({} ms)\n\n",
        snapshot.collected_at_local, snapshot.collection_duration_ms
    );
    for card in &cards {
        out.push_str(&format!(
            "[{} {}] {} : {}\n",
            card.status.symbol(),
            card.status.label_fr(),
            card.title_fr,
            card.headline_fr
        ));
        for d in &card.details_fr {
            out.push_str(&format!("  - {d}\n"));
        }
        out.push_str(&format!("  Note : {}\n\n", card.plain_note_fr));
    }
    out.push_str(&build_passive_diag_text(snapshot));
    out.push('\n');
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let opts = parse_cli_options();
    if let Some(path) = opts.dump_snapshot_path {
        let snapshot = collect_hardware_snapshot();
        std::fs::write(path, format_plain_text_snapshot(&snapshot).as_bytes())?;
        return Ok(());
    }

    let kb = KnowledgeBase::load().map_err(|e| format!("Base de connaissances : {e}"))?;
    let renderer_label = select_renderer(opts.prefer_femtovg)?;
    let portable_mode = detect_portable_mode();

    let app = AppWindow::new()?;
    app.set_app_version(env!("CARGO_PKG_VERSION").into());
    app.set_portable_mode(portable_mode);
    app.set_renderer_label(SharedString::from(renderer_label));
    app.set_dark_mode(opts.start_dark);
    app.set_active_tab(opts.initial_tab);

    let session_state = Arc::new(Mutex::new(AppSessionState::new(
        env!("CARGO_PKG_VERSION").to_string(),
        portable_mode,
        placeholder_snapshot(),
        kb,
    )));
    let keyboard_tracker = Arc::new(Mutex::new(KeyboardTracker::new(KeyboardLayout::Azerty)));
    let usb_stop = Arc::new(AtomicBool::new(true));
    let active_cancel = Arc::new(AtomicBool::new(false));

    if let (Ok(state_guard), Ok(kbd_guard)) = (session_state.lock(), keyboard_tracker.lock()) {
        sync_state_to_ui(&app, &state_guard);
        sync_keyboard_ui(&app, &kbd_guard);
    }

    trigger_async_refresh(&app, &session_state);

    register_session_callbacks(&app, &session_state, &keyboard_tracker);
    register_report_callbacks(&app, &session_state);
    register_inspection_callbacks(
        &app,
        &session_state,
        &keyboard_tracker,
        &usb_stop,
        &active_cancel,
    );

    app.run()?;
    usb_stop.store(true, Ordering::Relaxed);
    active_cancel.store(true, Ordering::Relaxed);
    Ok(())
}

fn register_session_callbacks(
    app: &AppWindow,
    session_state: &Arc<Mutex<AppSessionState>>,
    keyboard_tracker: &Arc<Mutex<KeyboardTracker>>,
) {
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_refresh_hardware(move || {
            if let Some(handle) = weak.upgrade() {
                trigger_async_refresh(&handle, &st);
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_context_changed(move || {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                guard.purchase_condition = match handle.get_purchase_condition_index() {
                    1 => PurchaseCondition::New,
                    2 => PurchaseCondition::ExistingOwnPc,
                    _ => PurchaseCondition::Used,
                };
                guard.machine_kind = match handle.get_machine_kind_index() {
                    0 => MachineKind::Laptop,
                    1 => MachineKind::Desktop,
                    _ => MachineKind::Unknown,
                };
                guard.label_optional = handle.get_inspection_label_optional().to_string();
                guard.recompute_derived();
                sync_state_to_ui(&handle, &guard);
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_claims_updated(move || {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                let claims = read_claims_from_ui(&handle);
                guard.update_vendor_claims(claims);
                sync_state_to_ui(&handle, &guard);
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        let kbd = Arc::clone(keyboard_tracker);
        app.on_reset_session(move || {
            if let Some(handle) = weak.upgrade() {
                handle.set_claim_machine("".into());
                handle.set_claim_cpu("".into());
                handle.set_claim_ram_gb("".into());
                handle.set_claim_storage_gb("".into());
                handle.set_claim_storage_type_idx(0);
                handle.set_claim_gpu("".into());
                handle.set_claim_battery_new_idx(0);
                handle.set_claim_price_amount("".into());
                handle.set_inspection_label_optional("".into());
                handle.set_webcam_has_preview(false);
                handle.set_webcam_preview_image(Image::default());
                handle.set_mic_level_percent(0);
                handle.set_report_export_feedback("".into());
                handle.set_status_toast("Données de session effacées en mémoire.".into());

                if let Ok(mut guard) = st.lock() {
                    guard.reset_session_data();
                    sync_state_to_ui(&handle, &guard);
                }
                if let Ok(mut kbd_guard) = kbd.lock() {
                    kbd_guard.reset();
                    sync_keyboard_ui(&handle, &kbd_guard);
                }
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_upgrade_option_changed(move |idx| {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                let opt = match idx {
                    0 => UpgradeOption::FreeActionsOnly,
                    1 => UpgradeOption::UpgradeHddToSsd,
                    2 => UpgradeOption::AddRam4Gb,
                    _ => UpgradeOption::AddRam8Gb,
                };
                guard.set_upgrade_option(opt);
                handle.set_selected_upgrade_idx(idx);
                sync_state_to_ui(&handle, &guard);
            }
        });
    }
}

fn register_report_callbacks(app: &AppWindow, session_state: &Arc<Mutex<AppSessionState>>) {
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_multi_pc_import_json(move || {
            let Some(path) = prompt_open_file(
                "Importer un rapport LAME Scalpel JSON",
                &[("Rapports JSON LAME Scalpel (*.json)", "*.json")],
            ) else {
                return;
            };

            let res = import_report_json(&path);
            if let Some(handle) = weak.upgrade() {
                match res {
                    Ok(report) => {
                        if let Ok(mut guard) = st.lock() {
                            guard.imported_reports.push(report);
                            sync_state_to_ui(&handle, &guard);
                            handle.set_status_toast(
                                format!("Rapport importé : {}", path.display()).into(),
                            );
                        }
                    }
                    Err(err) => {
                        handle.set_status_toast(err.into());
                    }
                }
            }
        });
    }
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_multi_pc_clear(move || {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                guard.imported_reports.clear();
                sync_state_to_ui(&handle, &guard);
                handle.set_status_toast("Rapports importés retirés de la comparaison.".into());
            }
        });
    }
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_multi_pc_focus_changed(move |idx| {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                guard.focus_usage_id = guard.kb.usages.get(idx as usize).map(|u| u.id.clone());
                sync_state_to_ui(&handle, &guard);
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_export_html_report_clicked(move || {
            let Some(path) = prompt_save_file(
                "Enregistrer le rapport HTML LAME Scalpel",
                "LAME-Scalpel-Rapport.html",
                &[("Rapport HTML (*.html)", "*.html")],
                "html",
            ) else {
                return;
            };

            let res = st
                .lock()
                .map_err(|_| "Verrouillage session indisponible".to_string())
                .and_then(|guard| {
                    let report = guard.build_report();
                    let html = export_html_report(&report);
                    write_text_atomic(&path, &html)
                });

            if let Some(handle) = weak.upgrade() {
                match res {
                    Ok(()) => {
                        let msg = format!("Rapport HTML enregistré : {}", path.display());
                        handle.set_report_export_feedback(msg.clone().into());
                        handle.set_status_toast(msg.into());
                    }
                    Err(e) => {
                        handle.set_report_export_feedback(e.clone().into());
                        handle.set_status_toast(e.into());
                    }
                }
            }
        });
    }
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        app.on_export_json_report_clicked(move || {
            let Some(path) = prompt_save_file(
                "Enregistrer le rapport JSON LAME Scalpel",
                "LAME-Scalpel-Rapport.json",
                &[("Rapport JSON (*.json)", "*.json")],
                "json",
            ) else {
                return;
            };

            let res = st
                .lock()
                .map_err(|_| "Verrouillage session indisponible".to_string())
                .and_then(|guard| {
                    let report = guard.build_report();
                    let json = serialize_report_json(&report)?;
                    write_text_atomic(&path, &json)
                });

            if let Some(handle) = weak.upgrade() {
                match res {
                    Ok(()) => {
                        let msg = format!("Rapport JSON enregistré : {}", path.display());
                        handle.set_report_export_feedback(msg.clone().into());
                        handle.set_status_toast(msg.into());
                    }
                    Err(e) => {
                        handle.set_report_export_feedback(e.clone().into());
                        handle.set_status_toast(e.into());
                    }
                }
            }
        });
    }
}

fn register_inspection_callbacks(
    app: &AppWindow,
    session_state: &Arc<Mutex<AppSessionState>>,
    keyboard_tracker: &Arc<Mutex<KeyboardTracker>>,
    usb_stop: &Arc<AtomicBool>,
    active_cancel: &Arc<AtomicBool>,
) {
    {
        let weak = app.as_weak();
        let usb_stop_flag = Arc::clone(usb_stop);
        app.on_guided_step_selected(move |step_idx| {
            if step_idx != 6 {
                usb_stop_flag.store(true, Ordering::Relaxed);
            }
            if let Some(handle) = weak.upgrade() {
                if step_idx != 6 {
                    handle.set_usb_watch_active(false);
                }
                handle.set_guided_step(step_idx.clamp(0, 7));
            }
        });
    }
    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        let usb_stop_flag = Arc::clone(usb_stop);
        app.on_guided_mark_outcome(move |step_idx, outcome_code, note| {
            let Some(step) = GuidedStepId::from_index(step_idx as usize) else {
                return;
            };
            if !matches!(step, GuidedStepId::UsbPorts) {
                usb_stop_flag.store(true, Ordering::Relaxed);
            }
            let outcome = match outcome_code {
                0 => TestOutcome::PassedInConditions,
                1 => TestOutcome::ProblemObserved,
                2 => TestOutcome::Indeterminate,
                _ => TestOutcome::SkippedByUser,
            };
            let note_str = note.to_string();
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = st.lock()
            {
                let ts = guard.snapshot.collected_at_local.clone();
                guard.record_guided_outcome(
                    step,
                    outcome,
                    MeasurementProvenance::ManualConfirmation,
                    note_str.clone(),
                    note_str,
                    ts,
                );
                sync_state_to_ui(&handle, &guard);
                if matches!(
                    outcome,
                    TestOutcome::PassedInConditions | TestOutcome::SkippedByUser
                ) && step_idx < 7
                {
                    handle.set_guided_step(step_idx + 1);
                }
            }
        });
    }

    {
        let weak = app.as_weak();
        let kbd = Arc::clone(keyboard_tracker);
        app.on_kbd_layout_toggled(move |qwerty| {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = kbd.lock()
            {
                guard.set_layout(if qwerty {
                    KeyboardLayout::Qwerty
                } else {
                    KeyboardLayout::Azerty
                });
                handle.set_keyboard_last_key("".into());
                sync_keyboard_ui(&handle, &guard);
            }
        });
    }
    {
        let weak = app.as_weak();
        let kbd = Arc::clone(keyboard_tracker);
        app.on_kbd_key_pressed(move |raw_text| {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = kbd.lock()
            {
                let label = guard.mark_from_slint_key_text(raw_text.as_str());
                if let Some(lbl) = label {
                    handle.set_keyboard_last_key(lbl.into());
                }
                sync_keyboard_ui(&handle, &guard);
            }
        });
    }
    {
        let weak = app.as_weak();
        let kbd = Arc::clone(keyboard_tracker);
        app.on_kbd_reset(move || {
            if let Some(handle) = weak.upgrade()
                && let Ok(mut guard) = kbd.lock()
            {
                guard.reset();
                handle.set_keyboard_last_key("".into());
                sync_keyboard_ui(&handle, &guard);
            }
        });
    }

    {
        let weak = app.as_weak();
        app.on_audio_play_channel(move |ch_idx| {
            let channel = match ch_idx {
                0 => AudioTestChannel::Left,
                1 => AudioTestChannel::Right,
                _ => AudioTestChannel::Both,
            };
            let weak_inner = weak.clone();
            if let Some(handle) = weak.upgrade() {
                handle.set_audio_feedback("Lecture du signal en cours...".into());
            }
            thread::spawn(move || {
                let res = play_audio_test_tone(channel);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(handle) = weak_inner.upgrade() {
                        match res {
                            Ok(msg) => handle.set_audio_feedback(msg.into()),
                            Err(e) => handle.set_audio_feedback(e.into()),
                        }
                    }
                });
            });
        });
    }

    {
        let weak = app.as_weak();
        app.on_mic_measure_clicked(move || {
            let weak_inner = weak.clone();
            if let Some(handle) = weak.upgrade() {
                if !handle.get_mic_consent_given() {
                    return;
                }
                handle.set_mic_feedback(
                    "Écoute locale de 1,4 s en cours... parlez près du micro.".into(),
                );
            }
            thread::spawn(move || {
                let res = measure_microphone_level();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(handle) = weak_inner.upgrade() {
                        match res {
                            Ok(pct) => {
                                handle.set_mic_level_percent(pct as i32);
                                handle.set_mic_feedback(
                                    format!(
                                        "Niveau mesuré en RAM : {pct} % (tampon effacé immédiatement)."
                                    )
                                    .into(),
                                );
                            }
                            Err(e) => handle.set_mic_feedback(e.into()),
                        }
                    }
                });
            });
        });
    }

    {
        let weak = app.as_weak();
        app.on_webcam_capture_clicked(move || {
            let weak_inner = weak.clone();
            if let Some(handle) = weak.upgrade() {
                if !handle.get_webcam_consent_given() {
                    return;
                }
                handle.set_webcam_feedback("Ouverture temporaire de la caméra...".into());
            }
            thread::spawn(move || {
                let res = capture_webcam_preview_frame();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(handle) = weak_inner.upgrade() {
                        match res {
                            Ok(frame) => {
                                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                                    &frame.rgba,
                                    frame.width,
                                    frame.height,
                                );
                                handle.set_webcam_preview_image(Image::from_rgba8(buf));
                                handle.set_webcam_has_preview(true);
                                handle.set_webcam_feedback(
                                    format!(
                                        "Aperçu {}×{} px affiché en mémoire vive ; caméra refermée (zéro fichier).",
                                        frame.width, frame.height
                                    )
                                    .into(),
                                );
                            }
                            Err(e) => {
                                handle.set_webcam_has_preview(false);
                                handle.set_webcam_feedback(e.into());
                            }
                        }
                    }
                });
            });
        });
    }
    {
        let weak = app.as_weak();
        app.on_webcam_clear_clicked(move || {
            if let Some(handle) = weak.upgrade() {
                handle.set_webcam_preview_image(Image::default());
                handle.set_webcam_has_preview(false);
                handle.set_webcam_feedback("Aperçu effacé de l'écran.".into());
            }
        });
    }

    {
        let weak = app.as_weak();
        let stop_flag = Arc::clone(usb_stop);
        app.on_usb_watch_start(move || {
            stop_flag.store(false, Ordering::Relaxed);
            if let Some(handle) = weak.upgrade() {
                handle.set_usb_watch_active(true);
                handle.set_usb_feedback(
                    "Écoute active : branchez une 2e clé ou souris USB dans un port libre..."
                        .into(),
                );
            }
            let stop_inner = Arc::clone(&stop_flag);
            let weak_inner = weak.clone();
            thread::spawn(move || {
                let mut baseline = snapshot_usb_and_disk_set();
                let started = Instant::now();
                let mut detected_events: Vec<String> = Vec::new();
                while !stop_inner.load(Ordering::Relaxed)
                    && started.elapsed() < Duration::from_secs(45)
                {
                    thread::sleep(Duration::from_millis(750));
                    let current = snapshot_usb_and_disk_set();
                    if current != baseline {
                        let added = current.difference(&baseline).count();
                        let removed = baseline.difference(&current).count();
                        if added > 0 || removed > 0 {
                            detected_events.push(format!(
                                "Mouvement USB détecté (+{added} / -{removed} périphérique)."
                            ));
                            baseline = current;
                            let summary = detected_events.join(" ");
                            let w = weak_inner.clone();
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(h) = w.upgrade() {
                                    h.set_usb_feedback(summary.into());
                                }
                            });
                        }
                    }
                }
                stop_inner.store(true, Ordering::Relaxed);
                let w = weak_inner.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(h) = w.upgrade() {
                        h.set_usb_watch_active(false);
                    }
                });
            });
        });
    }
    {
        let weak = app.as_weak();
        let stop_flag = Arc::clone(usb_stop);
        app.on_usb_watch_stop(move || {
            stop_flag.store(true, Ordering::Relaxed);
            if let Some(handle) = weak.upgrade() {
                handle.set_usb_watch_active(false);
            }
        });
    }

    {
        let weak = app.as_weak();
        let st = Arc::clone(session_state);
        let cancel_flag = Arc::clone(active_cancel);
        app.on_active_check_start(move |test_id| {
            let tid = test_id.to_string();
            cancel_flag.store(false, Ordering::Relaxed);
            if let Some(handle) = weak.upgrade() {
                handle.set_active_check_running(true);
                handle.set_active_check_progress(
                    format!("Exécution bornée en cours ({tid}) — annulable à tout moment...")
                        .into(),
                );
            }
            let weak_inner = weak.clone();
            let st_inner = Arc::clone(&st);
            let cancel_inner = Arc::clone(&cancel_flag);
            thread::spawn(move || {
                let report = match tid.as_str() {
                    ACTIVE_CPU_ID => run_bounded_cpu_check(&cancel_inner),
                    ACTIVE_RAM_ID => run_bounded_ram_check(&cancel_inner),
                    ACTIVE_STORAGE_ID => run_bounded_storage_read_check(&cancel_inner),
                    _ => return,
                };
                let outcome = if report.cancelled {
                    TestOutcome::Interrupted
                } else if report.success {
                    TestOutcome::PassedInConditions
                } else {
                    TestOutcome::ProblemObserved
                };
                if let Ok(mut guard) = st_inner.lock() {
                    let ts = guard.snapshot.collected_at_local.clone();
                    guard.record_active_outcome(
                        &tid,
                        outcome,
                        MeasurementProvenance::Measured,
                        report.summary_fr,
                        report.details_fr,
                        ts,
                    );
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(handle) = weak_inner.upgrade()
                        && let Ok(guard) = st_inner.lock()
                    {
                        sync_state_to_ui(&handle, &guard);
                        handle.set_active_check_running(false);
                        handle.set_active_check_progress("".into());
                    }
                });
            });
        });
    }
    {
        let weak = app.as_weak();
        let cancel_flag = Arc::clone(active_cancel);
        app.on_active_check_cancel(move || {
            cancel_flag.store(true, Ordering::Relaxed);
            if let Some(handle) = weak.upgrade() {
                handle.set_active_check_progress("Arrêt demandé...".into());
            }
        });
    }
}
