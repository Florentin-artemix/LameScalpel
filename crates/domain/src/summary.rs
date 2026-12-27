//! Plain-French user-facing summaries for hardware inventory cards.
//!
//! No magic score, no purchase verdict, no accusation: only observed facts and
//! honest unknowns.

use crate::format::{compute_battery_capacity_percent, format_capacity_dual, format_mhz};
use crate::types::{
    BatteryInfo, BatteryPresence, CpuInfo, DiskKind, DisplayInfo, GpuAdapterInfo, InspectionStatus,
    MeasurementProvenance, MemoryInfo, PeripheralsSummary, PhysicalDiskInfo, SystemOverview,
};

/// Display-ready card summary for one hardware component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentCardSummary {
    pub title_fr: &'static str,
    pub status: InspectionStatus,
    pub headline_fr: String,
    pub details_fr: Vec<String>,
    pub plain_note_fr: String,
    pub provenance_fr: String,
}

/// Summarizes system, firmware, TPM, and Windows lifecycle status.
pub fn summarize_system(sys: &SystemOverview) -> ComponentCardSummary {
    let machine = match (&sys.manufacturer, &sys.model) {
        (Some(m), Some(p)) => format!("{m} — {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => "Modèle non déclaré par le firmware".to_string(),
    };

    let mut details = Vec::new();
    if let Some(os) = &sys.os_name {
        let build = sys
            .os_build
            .as_deref()
            .map(|b| format!(" (build {b})"))
            .unwrap_or_default();
        details.push(format!("Système : {os}{build}"));
    }
    if let Some(fw) = sys.firmware_mode {
        let sb = match sys.secure_boot_enabled {
            Some(true) => " · Démarrage sécurisé (Secure Boot) activé",
            Some(false) => " · Démarrage sécurisé désactivé",
            None => "",
        };
        details.push(format!("Amorçage : {}{sb}", fw.label_fr()));
    }
    if let Some(tpm) = sys.tpm_present {
        if tpm {
            let ver = sys.tpm_version.as_deref().unwrap_or("présent");
            details.push(format!("Puce de sécurité TPM : {ver}"));
        } else {
            details.push("Puce de sécurité TPM : absente ou désactivée".to_string());
        }
    }
    if let Some(sup) = &sys.os_support {
        details.push(format!("Support Windows : {}", sup.status_label_fr));
    }

    let status = if sys.os_support.as_ref().is_some_and(|s| s.needs_attention)
        || sys.is_virtual_machine_hint == Some(true)
    {
        InspectionStatus::ToVerify
    } else if sys.os_name.is_some() {
        InspectionStatus::Observed
    } else {
        InspectionStatus::Unavailable
    };

    let plain_note = sys
        .os_support
        .as_ref()
        .map(|s| s.explanation_fr.clone())
        .unwrap_or_else(|| {
            "Informations système collectées en lecture seule sans modifier Windows.".to_string()
        });

    ComponentCardSummary {
        title_fr: "Système & Sécurité OS",
        status,
        headline_fr: machine,
        details_fr: details,
        plain_note_fr: plain_note,
        provenance_fr: MeasurementProvenance::FirmwareDeclared
            .label_fr()
            .to_string(),
    }
}

/// Summarizes CPU readings into plain French without reducing power to GHz.
pub fn summarize_cpu(cpu: &CpuInfo) -> ComponentCardSummary {
    let model = cpu
        .model_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Modèle non identifié".to_string());

    let status = if cpu.model_name.is_some()
        && cpu.physical_cores.is_some()
        && cpu.logical_processors.is_some()
    {
        InspectionStatus::Observed
    } else if cpu.model_name.is_some() {
        InspectionStatus::ToVerify
    } else {
        InspectionStatus::Unavailable
    };

    let mut details = Vec::new();
    if let Some(gen_label) = &cpu.family_generation {
        details.push(format!("Famille identifiée : {gen_label}"));
    }
    match (cpu.physical_cores, cpu.logical_processors) {
        (Some(phys), Some(log)) => {
            details.push(format!("Cœurs : {phys} physiques · {log} logiques"));
        }
        (None, Some(log)) => details.push(format!("Processeurs logiques : {log}")),
        _ => details.push("Nombre de cœurs : indisponible".to_string()),
    }

    if let Some(nom) = cpu.nominal_mhz {
        details.push(format!("Fréquence nominale : {}", format_mhz(nom)));
    }
    if let Some(cur) = cpu.current_mhz {
        details.push(format!("Fréquence actuelle mesurée : {}", format_mhz(cur)));
    }
    if let Some(virt) = cpu.virtualization_supported {
        details.push(format!(
            "Virtualisation (VM/Docker) : {}",
            if virt {
                "activée dans le firmware"
            } else {
                "non confirmée ou désactivée"
            }
        ));
    }
    if let Some(arch) = &cpu.architecture {
        details.push(format!("Architecture : {arch}"));
    }
    details.extend(cpu.notes.iter().cloned());

    let plain_note = "Le nom commercial (i5/i7) et les GHz ne suffisent pas seuls : la génération et le nombre de cœurs comptent aussi.".to_string();

    ComponentCardSummary {
        title_fr: "Processeur",
        status,
        headline_fr: model,
        details_fr: details,
        plain_note_fr: plain_note,
        provenance_fr: cpu.provenance.label_fr().to_string(),
    }
}

/// Summarizes installed vs usable memory and SMBIOS slots cleanly.
pub fn summarize_memory(mem: &MemoryInfo) -> ComponentCardSummary {
    let (status, headline) = match (mem.installed_bytes, mem.usable_bytes) {
        (Some(inst), Some(_usable)) => (
            InspectionStatus::Observed,
            format!("{} installés", format_capacity_dual(inst)),
        ),
        (None, Some(usable)) => (
            InspectionStatus::ToVerify,
            format!("{} utilisables par Windows", format_capacity_dual(usable)),
        ),
        (Some(inst), None) => (
            InspectionStatus::ToVerify,
            format!("{} déclarés par le firmware", format_capacity_dual(inst)),
        ),
        (None, None) => (
            InspectionStatus::Unavailable,
            "Capacité mémoire indisponible".to_string(),
        ),
    };

    let mut details = Vec::new();
    if let Some(usable) = mem.usable_bytes {
        details.push(format!(
            "Utilisable par Windows : {}",
            format_capacity_dual(usable)
        ));
    }
    if let Some(avail) = mem.available_bytes {
        details.push(format!(
            "Libre actuellement : {}",
            format_capacity_dual(avail)
        ));
    }
    if let Some(load) = mem.memory_load_percent {
        details.push(format!("Occupation actuelle : {load} %"));
    }
    if let (Some(total), Some(occ), Some(free)) = (
        mem.total_slots_declared,
        mem.occupied_slots,
        mem.free_slots_declared,
    ) {
        details.push(format!(
            "Emplacements SMBIOS déclarés : {occ} occupé(s) sur {total} ({free} libre(s) annoncé(s))"
        ));
    }
    for slot in &mem.slots {
        if slot.populated {
            let sz = slot
                .size_bytes
                .map(format_capacity_dual)
                .unwrap_or_else(|| "taille non lue".to_string());
            let typ = slot.memory_type.as_deref().unwrap_or("DDR");
            let fmt = slot.form_factor.as_deref().unwrap_or("format non précisé");
            let spd = slot
                .configured_speed_mts
                .map(|s| format!(" · {s} MT/s"))
                .unwrap_or_default();
            details.push(format!(
                "Barrette [{}] : {sz} · {typ} ({fmt}){spd}",
                slot.locator
            ));
        } else {
            details.push(format!(
                "Emplacement [{}] : libre selon SMBIOS",
                slot.locator
            ));
        }
    }
    if let Some(max_cap) = mem.max_capacity_firmware_bytes {
        details.push(format!(
            "Maximum indiqué par SMBIOS (conditionnel au modèle OEM) : {}",
            format_capacity_dual(max_cap)
        ));
    }
    details.extend(mem.notes.iter().cloned());

    let plain_note = if matches!(status, InspectionStatus::Observed) {
        "Une petite différence entre RAM installée et RAM utilisable est normale. L'ajout éventuel de RAM dépend du type exact et des emplacements réellement libres.".to_string()
    } else {
        "Certaines informations mémoire n'ont pas pu être confirmées sans accès firmware complet."
            .to_string()
    };

    ComponentCardSummary {
        title_fr: "Mémoire vive (RAM)",
        status,
        headline_fr: headline,
        details_fr: details,
        plain_note_fr: plain_note,
        provenance_fr: mem.provenance.label_fr().to_string(),
    }
}

/// Summarizes physical disks and SMART readings (never double-counting partitions).
pub fn summarize_disks(disks: &[PhysicalDiskInfo]) -> ComponentCardSummary {
    if disks.is_empty() {
        return ComponentCardSummary {
            title_fr: "Stockage (disques physiques)",
            status: InspectionStatus::Unavailable,
            headline_fr: "Aucun disque physique détecté via l'API".to_string(),
            details_fr: vec!["Permissions ou contrôleur de stockage non lisible.".to_string()],
            plain_note_fr:
                "Impossible de lire les disques physiques : ce point reste à vérifier autrement."
                    .to_string(),
            provenance_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
        };
    }

    let primary = disks.iter().find(|d| d.is_system_disk).unwrap_or(&disks[0]);

    let primary_size = primary
        .size_bytes
        .map(format_capacity_dual)
        .unwrap_or_else(|| "capacité inconnue".to_string());
    let headline = format!("{} · {}", primary.kind.label_fr(), primary_size);

    let mut has_unknown = false;
    let mut has_smart_warning = false;
    let mut details = Vec::new();
    for (idx, disk) in disks.iter().enumerate() {
        if matches!(disk.kind, DiskKind::Unknown) || disk.size_bytes.is_none() {
            has_unknown = true;
        }
        let sys_tag = if disk.is_system_disk {
            " [Disque système]"
        } else {
            ""
        };
        let size_str = disk
            .size_bytes
            .map(format_capacity_dual)
            .unwrap_or_else(|| "taille inconnue".to_string());
        let bus_str = disk.bus_type.as_deref().unwrap_or("bus non précisé");
        details.push(format!(
            "Disque {}{} : {} — {} ({}, {})",
            idx + 1,
            sys_tag,
            disk.model,
            disk.kind.label_fr(),
            size_str,
            bus_str
        ));
        if let Some(smart) = &disk.smart {
            if smart.predict_failure == Some(true) {
                has_smart_warning = true;
            }
            let temp = smart
                .temperature_celsius
                .map(|t| format!(" · Température : {t} °C"))
                .unwrap_or_default();
            details.push(format!(
                "  ↳ SMART / Fiabilité : {}{temp} ({})",
                smart.status_label_fr, smart.detail_note_fr
            ));
        }
        if let Some(note) = &disk.note {
            details.push(format!("  ↳ {note}"));
        }
    }

    let status = if has_smart_warning {
        InspectionStatus::ProblemObserved
    } else if has_unknown {
        InspectionStatus::ToVerify
    } else {
        InspectionStatus::Observed
    };

    let plain_note = if has_smart_warning {
        "Le contrôleur signale une alerte de fiabilité disque : sauvegardez vos données et évitez d'acheter sans diagnostic approfondi.".to_string()
    } else {
        match primary.kind {
            DiskKind::Hdd => "Le système démarre sur un disque mécanique (HDD) : Windows et les logiciels s'ouvrent plus lentement qu'avec un SSD.".to_string(),
            DiskKind::SsdNvme | DiskKind::SsdSata | DiskKind::SsdOtherBus => "Le disque principal détecté est un SSD, plus réactif au démarrage et à l'ouverture des logiciels. Un relevé SMART sans alerte ne garantit jamais l'absence de panne.".to_string(),
            _ => "Vérifiez le modèle exact du disque principal (SSD vs HDD) si le vendeur annonce un SSD.".to_string(),
        }
    };

    ComponentCardSummary {
        title_fr: "Stockage (disques physiques)",
        status,
        headline_fr: headline,
        details_fr: details,
        plain_note_fr: plain_note,
        provenance_fr: primary.provenance.label_fr().to_string(),
    }
}

/// Summarizes battery presence, charge, and design-vs-full capacity honestly.
pub fn summarize_battery(bat: &BatteryInfo) -> ComponentCardSummary {
    match bat.presence {
        BatteryPresence::Absent => {
            let mut details = vec![bat.state_label_fr.clone()];
            if let Some(ac) = bat.ac_connected {
                details.push(if ac {
                    "Alimentation secteur : branchée".to_string()
                } else {
                    "Alimentation secteur : non détectée".to_string()
                });
            }
            details.extend(bat.notes.iter().cloned());

            ComponentCardSummary {
                title_fr: "Batterie",
                status: InspectionStatus::ToVerify,
                headline_fr: "Aucune batterie détectée par Windows".to_string(),
                details_fr: details,
                plain_note_fr: "Sur un PC portable, cela signifie que la batterie est absente, retirée ou non reconnue. Sur un PC de bureau, c'est normal.".to_string(),
                provenance_fr: bat.provenance.label_fr().to_string(),
            }
        }
        BatteryPresence::Indeterminate => {
            let mut details = vec![bat.state_label_fr.clone()];
            details.extend(bat.notes.iter().cloned());
            ComponentCardSummary {
                title_fr: "Batterie",
                status: InspectionStatus::Unavailable,
                headline_fr: "État de batterie non lisible".to_string(),
                details_fr: details,
                plain_note_fr: "Je n'arrive pas à lire l'état de la batterie sur cette machine. Cela ne veut pas dire qu'elle est mauvaise : ce test reste à faire autrement.".to_string(),
                provenance_fr: bat.provenance.label_fr().to_string(),
            }
        }
        BatteryPresence::Present => {
            let capacity_pct = compute_battery_capacity_percent(
                bat.design_capacity_mwh,
                bat.full_charge_capacity_mwh,
            );

            let headline = match (bat.charge_percent, capacity_pct) {
                (Some(chg), Some(cap)) => {
                    format!("Charge {chg} % · Capacité restante {cap} % de l'origine")
                }
                (Some(chg), None) => {
                    format!("Charge actuelle : {chg} % (capacité d'usure non lisible)")
                }
                (None, Some(cap)) => format!("Capacité maximale : {cap} % de l'origine"),
                (None, None) => "Batterie présente (mesures détaillées indisponibles)".to_string(),
            };

            let mut details = Vec::new();
            if let Some(name) = &bat.device_name {
                details.push(format!("Batterie : {name}"));
            }
            details.push(format!("État : {}", bat.state_label_fr));
            if let Some(ac) = bat.ac_connected {
                details.push(if ac {
                    "Secteur : branché".to_string()
                } else {
                    "Secteur : sur batterie".to_string()
                });
            }
            if let (Some(full), Some(design)) =
                (bat.full_charge_capacity_mwh, bat.design_capacity_mwh)
            {
                details.push(format!(
                    "Capacité pleine actuelle : {full} mWh / conception : {design} mWh"
                ));
            }
            if let Some(cycles) = bat.cycle_count
                && cycles > 0
            {
                details.push(format!("Cycles comptés par le firmware : {cycles}"));
            }
            details.extend(bat.notes.iter().cloned());

            let status = if capacity_pct.is_some_and(|pct| pct < 50) {
                InspectionStatus::ProblemObserved
            } else if capacity_pct.is_none() {
                InspectionStatus::ToVerify
            } else {
                InspectionStatus::Observed
            };

            let plain_note = match capacity_pct {
                Some(pct) if pct < 50 => format!(
                    "Même chargée à 100 %, cette batterie ne retient qu'environ {pct} % de sa capacité d'origine : l'autonomie peut être nettement réduite."
                ),
                Some(pct) => format!(
                    "La capacité maximale mesurée représente environ {pct} % de la capacité d'origine. Seul un essai réel montre la tenue dans la durée."
                ),
                None => "Le niveau de charge (%) ne prouve pas à lui seul que la batterie est neuve : la capacité d'origine n'a pas pu être lue.".to_string(),
            };

            ComponentCardSummary {
                title_fr: "Batterie",
                status,
                headline_fr: headline,
                details_fr: details,
                plain_note_fr: plain_note,
                provenance_fr: bat.provenance.label_fr().to_string(),
            }
        }
    }
}

/// Summarizes GPU adapters and dedicated vs shared memory.
pub fn summarize_gpu(gpus: &[GpuAdapterInfo]) -> ComponentCardSummary {
    if gpus.is_empty() {
        return ComponentCardSummary {
            title_fr: "Graphique (GPU)",
            status: InspectionStatus::Unavailable,
            headline_fr: "Aucun adaptateur graphique lu".to_string(),
            details_fr: vec!["Pilote ou DXGI indisponible.".to_string()],
            plain_note_fr:
                "Vérifiez dans le Gestionnaire de périphériques qu'un pilote graphique est actif."
                    .to_string(),
            provenance_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
        };
    }

    let has_dedicated = gpus.iter().any(|g| g.is_integrated_hint == Some(false));
    let headline = gpus
        .iter()
        .map(|g| g.name.as_str())
        .collect::<Vec<_>>()
        .join(" + ");

    let mut details = Vec::new();
    for gpu in gpus {
        let role = match gpu.is_integrated_hint {
            Some(false) => "GPU dédié",
            Some(true) => "Graphique intégré",
            None => "Adaptateur graphique",
        };
        let ded = gpu
            .dedicated_vram_bytes
            .map(format_capacity_dual)
            .unwrap_or_else(|| "indisponible".to_string());
        let shared = gpu
            .shared_system_bytes
            .map(format_capacity_dual)
            .unwrap_or_else(|| "indisponible".to_string());
        details.push(format!(
            "{role} : {} — VRAM dédiée : {ded} · Mémoire partagée : {shared}",
            gpu.name
        ));
        if let Some(drv) = &gpu.driver_version {
            details.push(format!("  ↳ Version pilote : {drv}"));
        }
    }

    let plain_note = if has_dedicated {
        "Une puce graphique dédiée est détectée en plus de l'affichage intégré : utile pour certains logiciels 3D, montage ou jeux légers.".to_string()
    } else {
        "Graphique intégré au processeur : suffisant pour bureautique, études et vidéo courante, mais limité pour la 3D lourde et les jeux exigeants.".to_string()
    };

    ComponentCardSummary {
        title_fr: "Graphique (GPU)",
        status: InspectionStatus::Observed,
        headline_fr: headline,
        details_fr: details,
        plain_note_fr: plain_note,
        provenance_fr: gpus[0].provenance.label_fr().to_string(),
    }
}

/// Summarizes primary display resolution, refresh rate, and Windows scaling.
pub fn summarize_display(disp: &DisplayInfo) -> ComponentCardSummary {
    let headline = match (disp.width_px, disp.height_px, disp.refresh_hz) {
        (Some(w), Some(h), Some(hz)) => format!("{w} × {h} px · {hz} Hz"),
        (Some(w), Some(h), None) => format!("{w} × {h} px"),
        _ => "Résolution non détectée".to_string(),
    };

    let mut details = Vec::new();
    if let Some(scale) = disp.scale_percent {
        let dpi_txt = disp.dpi.map(|d| format!(" ({d} DPI)")).unwrap_or_default();
        details.push(format!("Mise à l'échelle Windows : {scale} %{dpi_txt}"));
    }
    details.push(format!("Écrans actifs détectés : {}", disp.monitor_count));

    ComponentCardSummary {
        title_fr: "Écran",
        status: if disp.width_px.is_some() {
            InspectionStatus::Observed
        } else {
            InspectionStatus::Unavailable
        },
        headline_fr: headline,
        details_fr: details,
        plain_note_fr:
            "Utilisez le test écran pour vérifier l'absence de pixels morts, taches ou lignes."
                .to_string(),
        provenance_fr: disp.provenance.label_fr().to_string(),
    }
}

/// Summarizes detected network/audio/camera/Bluetooth peripherals & PnP status.
pub fn summarize_peripherals(p: &PeripheralsSummary) -> ComponentCardSummary {
    let headline = format!(
        "Audio : {} sortie(s) / {} micro(s) · Caméra : {} · Réseau : {}",
        p.audio_outputs.len(),
        p.audio_inputs.len(),
        p.cameras.len(),
        p.network_adapters.len()
    );

    let mut details = Vec::new();
    if !p.network_adapters.is_empty() {
        details.push(format!(
            "Réseau présent : {}",
            p.network_adapters.join(", ")
        ));
    }
    if !p.bluetooth_adapters.is_empty() {
        details.push(format!("Bluetooth : {}", p.bluetooth_adapters.join(", ")));
    } else {
        details.push("Bluetooth : aucun adaptateur détecté".to_string());
    }
    if !p.audio_outputs.is_empty() {
        details.push(format!("Sorties audio : {}", p.audio_outputs.join(", ")));
    }
    if !p.audio_inputs.is_empty() {
        details.push(format!("Entrées micro : {}", p.audio_inputs.join(", ")));
    }
    if !p.cameras.is_empty() {
        details.push(format!("Caméras : {}", p.cameras.join(", ")));
    } else {
        details.push("Caméra : aucune détectée".to_string());
    }
    details.push(format!(
        "Contrôleurs USB détectés : {}",
        p.usb_controllers_count
    ));
    if !p.pnp_error_devices.is_empty() {
        details.push(format!(
            "Périphériques avec alerte Windows (PnP) : {}",
            p.pnp_error_devices.join(", ")
        ));
    }

    let status = if !p.pnp_error_devices.is_empty() {
        InspectionStatus::ToVerify
    } else {
        InspectionStatus::Observed
    };

    ComponentCardSummary {
        title_fr: "Ports & Périphériques",
        status,
        headline_fr: headline,
        details_fr: details,
        plain_note_fr: "La présence d'un pilote ne prouve pas que le composant fonctionne physiquement : testez clavier, son, webcam et ports USB.".to_string(),
        provenance_fr: MeasurementProvenance::Measured.label_fr().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_battery_handles_absent_without_claiming_broken() {
        let bat = BatteryInfo {
            presence: BatteryPresence::Absent,
            device_name: None,
            ac_connected: Some(true),
            charge_percent: None,
            state_label_fr: "Aucune batterie système signalée par Windows".to_string(),
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
            provenance: MeasurementProvenance::Measured,
            notes: vec![],
        };
        let card = summarize_battery(&bat);
        assert_eq!(card.status, InspectionStatus::ToVerify);
        assert!(card.headline_fr.contains("Aucune batterie"));
    }

    #[test]
    fn summarize_battery_flags_low_capacity_without_accusing_fraud() {
        let bat = BatteryInfo {
            presence: BatteryPresence::Present,
            device_name: Some("HP Primary".to_string()),
            ac_connected: Some(true),
            charge_percent: Some(100),
            state_label_fr: "En charge".to_string(),
            design_capacity_mwh: Some(48_000),
            full_charge_capacity_mwh: Some(19_200),
            cycle_count: Some(420),
            provenance: MeasurementProvenance::Measured,
            notes: vec![],
        };
        let card = summarize_battery(&bat);
        assert_eq!(card.status, InspectionStatus::ProblemObserved);
        assert!(card.headline_fr.contains("40 %"));
        assert!(card.plain_note_fr.contains("40 %"));
    }

    #[test]
    fn summarize_disks_identifies_system_hdd() {
        let disks = vec![PhysicalDiskInfo {
            device_number: Some(0),
            model: "WDC WD5000LPLX-60ZNTT1".to_string(),
            bus_type: Some("SATA".to_string()),
            kind: DiskKind::Hdd,
            size_bytes: Some(500_107_862_016),
            is_system_disk: true,
            smart: None,
            provenance: MeasurementProvenance::Measured,
            note: None,
        }];
        let card = summarize_disks(&disks);
        assert_eq!(card.status, InspectionStatus::Observed);
        assert!(card.headline_fr.contains("HDD"));
        assert!(card.headline_fr.contains("500,1 Go"));
    }
}
