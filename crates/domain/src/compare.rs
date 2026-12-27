//! Deterministic comparison between seller claims and detected hardware.
//!
//! Neutral factual language: never accuses of fraud, distinguishes ambiguous
//! vendor claims ("i7", "500 Go") from verified mismatches, and normalizes GB/GiB.

use serde::{Deserialize, Serialize};

use crate::format::{compute_battery_capacity_percent, format_capacity_dual};
use crate::types::{
    BatteryPresence, ClaimedStorageType, DiskKind, HardwareSnapshot, InspectionStatus,
    MeasurementProvenance, VendorClaims,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaimMatchStatus {
    Matches,
    MismatchObserved,
    InsufficientClaim,
    CannotVerify,
}

impl ClaimMatchStatus {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Matches => "✓",
            Self::MismatchObserved => "✕",
            Self::InsufficientClaim => "⚠",
            Self::CannotVerify => "—",
        }
    }

    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Matches => "Correspond à l'annonce",
            Self::MismatchObserved => "Différent de l'annonce",
            Self::InsufficientClaim => "Annonce imprécise / à vérifier",
            Self::CannotVerify => "Contrôle impossible",
        }
    }

    pub fn inspection_status(self) -> InspectionStatus {
        match self {
            Self::Matches => InspectionStatus::Observed,
            Self::MismatchObserved => InspectionStatus::ProblemObserved,
            Self::InsufficientClaim => InspectionStatus::ToVerify,
            Self::CannotVerify => InspectionStatus::Unavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimComparisonRow {
    pub field_fr: String,
    pub claimed_fr: String,
    pub detected_fr: String,
    pub source_fr: String,
    pub status: ClaimMatchStatus,
    pub explanation_fr: String,
}

/// Compares any filled seller claims against the detected hardware snapshot.
pub fn compare_vendor_claims(
    snapshot: &HardwareSnapshot,
    claims: &VendorClaims,
) -> Vec<ClaimComparisonRow> {
    let mut rows = Vec::new();

    if !claims.machine_label.trim().is_empty() {
        rows.push(compare_machine(snapshot, claims.machine_label.trim()));
    }
    if !claims.cpu_claim.trim().is_empty() {
        rows.push(compare_cpu(snapshot, claims.cpu_claim.trim()));
    }
    if let Some(ram_gb) = claims.ram_gb {
        rows.push(compare_ram(snapshot, ram_gb));
    }
    if claims.storage_gb.is_some()
        || claims
            .storage_type
            .is_some_and(|t| !matches!(t, ClaimedStorageType::Unspecified))
    {
        rows.push(compare_storage(snapshot, claims));
    }
    if !claims.gpu_claim.trim().is_empty() {
        rows.push(compare_gpu(snapshot, claims.gpu_claim.trim()));
    }
    if claims.battery_claimed_new.is_some() || claims.battery_hours_claimed.is_some() {
        rows.push(compare_battery(snapshot, claims));
    }

    rows
}

fn compare_machine(snapshot: &HardwareSnapshot, claimed: &str) -> ClaimComparisonRow {
    let detected = match (&snapshot.system.manufacturer, &snapshot.system.model) {
        (Some(m), Some(p)) => format!("{m} {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => "Modèle non exposé par le firmware".to_string(),
    };

    let (status, explanation) = if snapshot.system.model.is_none() {
        (
            ClaimMatchStatus::CannotVerify,
            "Le firmware ne déclare pas le nom exact du modèle : vérifiez l'étiquette sous le PC ou dans le BIOS.".to_string(),
        )
    } else {
        let norm_det = normalize_tokens(&detected);
        let tokens = significant_tokens(claimed);
        if tokens.is_empty() {
            (
                ClaimMatchStatus::InsufficientClaim,
                "Précisez la marque et le modèle exact (ex. HP ProBook 640 G4).".to_string(),
            )
        } else if tokens.iter().all(|t| norm_det.contains(t)) {
            (
                ClaimMatchStatus::Matches,
                "Le modèle déclaré par la carte mère correspond à l'annonce.".to_string(),
            )
        } else {
            (
                ClaimMatchStatus::MismatchObserved,
                format!(
                    "Le système indique « {detected} » alors que l'annonce indique « {claimed} ». Demandez au vendeur de vérifier la référence exacte."
                ),
            )
        }
    };

    ClaimComparisonRow {
        field_fr: "Modèle de PC".to_string(),
        claimed_fr: claimed.to_string(),
        detected_fr: detected,
        source_fr: MeasurementProvenance::FirmwareDeclared
            .label_fr()
            .to_string(),
        status,
        explanation_fr: explanation,
    }
}

fn compare_cpu(snapshot: &HardwareSnapshot, claimed: &str) -> ClaimComparisonRow {
    let Some(detected_model) = &snapshot.cpu.model_name else {
        return ClaimComparisonRow {
            field_fr: "Processeur".to_string(),
            claimed_fr: claimed.to_string(),
            detected_fr: "Non lisible".to_string(),
            source_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
            status: ClaimMatchStatus::CannotVerify,
            explanation_fr: "Impossible de lire le modèle de processeur via Windows.".to_string(),
        };
    };

    let norm_claim = normalize_tokens(claimed);
    let norm_det = normalize_tokens(detected_model);
    let tokens = significant_tokens(claimed);

    // Detect vague commercial-only claims like "Core i7" or "i5" without generation/SKU
    let has_specific_sku = tokens
        .iter()
        .any(|t| t.len() >= 4 && t.chars().any(|c| c.is_ascii_digit()));

    let (status, explanation) = if tokens.is_empty() {
        (
            ClaimMatchStatus::InsufficientClaim,
            "La mention est trop vague pour être vérifiée.".to_string(),
        )
    } else if !tokens.iter().all(|t| norm_det.contains(t)) {
        (
            ClaimMatchStatus::MismatchObserved,
            format!(
                "Le processeur détecté est « {detected_model} ». Ce modèle diffère de l'annonce « {claimed} »."
            ),
        )
    } else if !has_specific_sku && !norm_claim.contains("gen") {
        (
            ClaimMatchStatus::InsufficientClaim,
            format!(
                "Le PC contient bien un « {detected_model} », mais l'annonce ne précisait ni la génération ni la référence exacte. Un i7 ancien peut être plus lent qu'un i5 plus récent."
            ),
        )
    } else {
        (
            ClaimMatchStatus::Matches,
            "Le modèle exact de processeur correspond à la déclaration du vendeur.".to_string(),
        )
    };

    ClaimComparisonRow {
        field_fr: "Processeur".to_string(),
        claimed_fr: claimed.to_string(),
        detected_fr: detected_model.clone(),
        source_fr: snapshot.cpu.provenance.label_fr().to_string(),
        status,
        explanation_fr: explanation,
    }
}

fn compare_ram(snapshot: &HardwareSnapshot, claimed_gb: u32) -> ClaimComparisonRow {
    let actual_bytes = snapshot
        .memory
        .installed_bytes
        .or(snapshot.memory.usable_bytes);
    let Some(bytes) = actual_bytes else {
        return ClaimComparisonRow {
            field_fr: "Mémoire vive (RAM)".to_string(),
            claimed_fr: format!("{claimed_gb} Go"),
            detected_fr: "Indisponible".to_string(),
            source_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
            status: ClaimMatchStatus::CannotVerify,
            explanation_fr: "La capacité de RAM n'a pas pu être lue.".to_string(),
        };
    };

    let detected_gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let detected_str = format_capacity_dual(bytes);
    let claimed_f = f64::from(claimed_gb);

    // RAM modules are sold in binary GiB (often written "Go" in shops, e.g., 12 Go = 12 GiB).
    let diff = (detected_gib - claimed_f).abs();
    let (status, explanation) = if diff <= 0.6 {
        (
            ClaimMatchStatus::Matches,
            "La quantité de RAM installée correspond à l'annonce (une légère part réservée au matériel est normale sous Windows).".to_string(),
        )
    } else if detected_gib < claimed_f - 0.6 {
        (
            ClaimMatchStatus::MismatchObserved,
            format!(
                "L'annonce indique {claimed_gb} Go de RAM, mais seulement {detected_str} sont détectés. Une barrette peut être absente ou mal reconnue."
            ),
        )
    } else {
        (
            ClaimMatchStatus::MismatchObserved,
            format!(
                "La machine contient plus de RAM que prévu ({detected_str} détectés pour {claimed_gb} Go annoncés)."
            ),
        )
    };

    ClaimComparisonRow {
        field_fr: "Mémoire vive (RAM)".to_string(),
        claimed_fr: format!("{claimed_gb} Go"),
        detected_fr: detected_str,
        source_fr: snapshot.memory.provenance.label_fr().to_string(),
        status,
        explanation_fr: explanation,
    }
}

fn compare_storage(snapshot: &HardwareSnapshot, claims: &VendorClaims) -> ClaimComparisonRow {
    let claimed_type = claims
        .storage_type
        .unwrap_or(ClaimedStorageType::Unspecified);
    let claimed_label = match (claims.storage_gb, claimed_type) {
        (Some(gb), ClaimedStorageType::Unspecified) => format!("{gb} Go (type non précisé)"),
        (Some(gb), t) => format!("{gb} Go {}", t.label_fr()),
        (None, t) => t.label_fr().to_string(),
    };

    let internal_disks: Vec<_> = snapshot
        .disks
        .iter()
        .filter(|d| !matches!(d.kind, DiskKind::Removable | DiskKind::Virtual))
        .collect();

    if internal_disks.is_empty() {
        return ClaimComparisonRow {
            field_fr: "Stockage principal".to_string(),
            claimed_fr: claimed_label,
            detected_fr: "Aucun disque interne détecté".to_string(),
            source_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
            status: ClaimMatchStatus::CannotVerify,
            explanation_fr: "Impossible de vérifier les disques internes.".to_string(),
        };
    }

    let primary = internal_disks
        .iter()
        .copied()
        .find(|d| d.is_system_disk)
        .unwrap_or(internal_disks[0]);

    let total_internal_bytes: u64 = internal_disks.iter().filter_map(|d| d.size_bytes).sum();
    let detected_desc = format!(
        "{} · {}",
        primary.kind.label_fr(),
        format_capacity_dual(total_internal_bytes)
    );

    let mut issues = Vec::new();
    let mut cannot_verify_type = false;

    match claimed_type {
        ClaimedStorageType::Ssd => {
            if matches!(primary.kind, DiskKind::Hdd) {
                issues.push("L'annonce promet un SSD, mais Windows démarre sur un disque dur mécanique (HDD), nettement plus lent.");
            } else if matches!(primary.kind, DiskKind::Unknown) {
                cannot_verify_type = true;
            }
        }
        ClaimedStorageType::SsdNvme => {
            if !matches!(primary.kind, DiskKind::SsdNvme) {
                if matches!(primary.kind, DiskKind::Unknown) {
                    cannot_verify_type = true;
                } else {
                    issues.push("L'annonce promet un SSD NVMe, mais le disque système détecté n'est pas en NVMe.");
                }
            }
        }
        ClaimedStorageType::Hdd => {
            if primary.kind.is_ssd() {
                issues.push("Un SSD est présent alors que l'annonce indiquait un HDD.");
            }
        }
        ClaimedStorageType::Unspecified => {}
    }

    if let Some(claimed_gb) = claims.storage_gb {
        let total_gb_decimal = total_internal_bytes as f64 / 1_000_000_000.0;
        let total_gib = total_internal_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let c = f64::from(claimed_gb);
        // Accept both commercial decimal GB (e.g. 500 GB = 465 GiB) and binary GiB (e.g. 512 GB) within 10%.
        let close_decimal = (total_gb_decimal - c).abs() <= c * 0.10;
        let close_binary = (total_gib - c).abs() <= c * 0.10;
        if total_internal_bytes > 0 && !close_decimal && !close_binary {
            issues.push("La capacité totale détectée diffère de la capacité annoncée (même en tenant compte de la conversion Go/Gio).");
        }
    }

    let (status, explanation) = if !issues.is_empty() {
        (ClaimMatchStatus::MismatchObserved, issues.join(" "))
    } else if cannot_verify_type {
        (
            ClaimMatchStatus::CannotVerify,
            "Le type exact du disque (SSD vs HDD) n'est pas confirmé par le contrôleur."
                .to_string(),
        )
    } else if matches!(claimed_type, ClaimedStorageType::Unspecified) {
        (
            ClaimMatchStatus::InsufficientClaim,
            format!(
                "L'annonce indique la taille sans préciser SSD ou HDD. Disque principal détecté : {}.",
                primary.kind.label_fr()
            ),
        )
    } else {
        (
            ClaimMatchStatus::Matches,
            "Le type de disque et la capacité physique (normalisée Go/Gio) correspondent à l'annonce.".to_string(),
        )
    };

    ClaimComparisonRow {
        field_fr: "Stockage principal".to_string(),
        claimed_fr: claimed_label,
        detected_fr: detected_desc,
        source_fr: primary.provenance.label_fr().to_string(),
        status,
        explanation_fr: explanation,
    }
}

fn compare_gpu(snapshot: &HardwareSnapshot, claimed: &str) -> ClaimComparisonRow {
    if snapshot.gpus.is_empty() {
        return ClaimComparisonRow {
            field_fr: "Carte graphique (GPU)".to_string(),
            claimed_fr: claimed.to_string(),
            detected_fr: "Adaptateur non lu".to_string(),
            source_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
            status: ClaimMatchStatus::CannotVerify,
            explanation_fr: "Aucun adaptateur graphique lu par l'API.".to_string(),
        };
    }

    let detected_names = snapshot
        .gpus
        .iter()
        .map(|g| g.name.as_str())
        .collect::<Vec<_>>()
        .join(" + ");
    let norm_det = normalize_tokens(&detected_names);
    let tokens = significant_tokens(claimed);

    let (status, explanation) = if tokens.is_empty() {
        (
            ClaimMatchStatus::InsufficientClaim,
            "Précisez la référence annoncée (ex. Intel UHD 620, NVIDIA MX150).".to_string(),
        )
    } else if tokens.iter().all(|t| norm_det.contains(t)) {
        (
            ClaimMatchStatus::Matches,
            "L'adaptateur graphique annoncé est présent dans la liste détectée.".to_string(),
        )
    } else {
        (
            ClaimMatchStatus::MismatchObserved,
            format!("Détecté : « {detected_names} ». L'annonce (« {claimed} ») ne correspond pas."),
        )
    };

    ClaimComparisonRow {
        field_fr: "Carte graphique (GPU)".to_string(),
        claimed_fr: claimed.to_string(),
        detected_fr: detected_names,
        source_fr: snapshot.gpus[0].provenance.label_fr().to_string(),
        status,
        explanation_fr: explanation,
    }
}

fn compare_battery(snapshot: &HardwareSnapshot, claims: &VendorClaims) -> ClaimComparisonRow {
    let mut claim_parts = Vec::new();
    if claims.battery_claimed_new == Some(true) {
        claim_parts.push("Batterie annoncée neuve / en très bon état".to_string());
    }
    if let Some(hrs) = claims.battery_hours_claimed {
        claim_parts.push(format!("Autonomie annoncée : ~{hrs} h"));
    }
    let claimed_str = claim_parts.join(" · ");

    match snapshot.battery.presence {
        BatteryPresence::Absent => ClaimComparisonRow {
            field_fr: "Batterie".to_string(),
            claimed_fr: claimed_str,
            detected_fr: "Aucune batterie détectée".to_string(),
            source_fr: snapshot.battery.provenance.label_fr().to_string(),
            status: ClaimMatchStatus::MismatchObserved,
            explanation_fr: "Aucune batterie n'est détectée par Windows sur cette machine (retirée, débranchée ou HS).".to_string(),
        },
        BatteryPresence::Indeterminate => ClaimComparisonRow {
            field_fr: "Batterie".to_string(),
            claimed_fr: claimed_str,
            detected_fr: "Capteur non lisible".to_string(),
            source_fr: MeasurementProvenance::Unavailable.label_fr().to_string(),
            status: ClaimMatchStatus::CannotVerify,
            explanation_fr: "Impossible de lire la capacité d'usure via Windows : seule une observation réelle sur batterie peut renseigner.".to_string(),
        },
        BatteryPresence::Present => {
            let cap_pct = compute_battery_capacity_percent(
                snapshot.battery.design_capacity_mwh,
                snapshot.battery.full_charge_capacity_mwh,
            );
            let detected_str = match (snapshot.battery.charge_percent, cap_pct) {
                (Some(chg), Some(cap)) => format!("Charge {chg} % · Capacité max {cap} % d'origine"),
                (Some(chg), None) => format!("Charge {chg} % (capacité d'origine non lisible)"),
                (None, Some(cap)) => format!("Capacité max {cap} % d'origine"),
                (None, None) => "Présente (mesures indisponibles)".to_string(),
            };

            let (status, explanation) = if claims.battery_claimed_new == Some(true) {
                match cap_pct {
                    Some(pct) if pct < 80 => (
                        ClaimMatchStatus::MismatchObserved,
                        format!("La batterie ne conserve que {pct} % de sa capacité d'origine : elle présente une usure nette malgré une annonce « neuve » (le % de charge affiché ne prouve pas qu'elle est neuve)."),
                    ),
                    Some(pct) => (
                        ClaimMatchStatus::Matches,
                        format!("La capacité maximale mesurée est de {pct} % d'origine. Vérifiez tout de même la tenue réelle sur secteur débranché si elle est sûre."),
                    ),
                    None => (
                        ClaimMatchStatus::CannotVerify,
                        "Le niveau de charge (%) ne suffit pas à confirmer qu'une batterie est neuve : les capacités mWh n'ont pas pu être lues.".to_string(),
                    ),
                }
            } else {
                (
                    ClaimMatchStatus::InsufficientClaim,
                    "L'autonomie en heures ne peut pas être prouvée uniquement par un relevé instantané : observez la tenue réelle pendant l'inspection.".to_string(),
                )
            };

            ClaimComparisonRow {
                field_fr: "Batterie".to_string(),
                claimed_fr: claimed_str,
                detected_fr: detected_str,
                source_fr: snapshot.battery.provenance.label_fr().to_string(),
                status,
                explanation_fr: explanation,
            }
        }
    }
}

fn normalize_tokens(input: &str) -> String {
    input
        .to_ascii_lowercase()
        .replace(['-', '_', '(', ')', '@', ',', '.', '/'], " ")
}

fn significant_tokens(input: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "intel",
        "core",
        "cpu",
        "processeur",
        "pc",
        "laptop",
        "portable",
        "de",
        "avec",
        "gen",
        "generation",
        "génération",
        "carte",
        "graphique",
        "gpu",
        "ram",
        "go",
        "gb",
    ];
    normalize_tokens(input)
        .split_whitespace()
        .filter(|t| t.len() >= 2 && !STOP.contains(t))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn sample_snapshot() -> HardwareSnapshot {
        HardwareSnapshot {
            system: SystemOverview {
                manufacturer: Some("HP".to_string()),
                model: Some("HP ProBook 640 G4".to_string()),
                os_name: Some("Windows 10 Pro (22H2)".to_string()),
                os_build: Some("19045.6466".to_string()),
                os_build_number: Some(19045),
                os_architecture: Some("64 bits (x86_64)".to_string()),
                firmware_mode: Some(FirmwareMode::Uefi),
                secure_boot_enabled: Some(true),
                tpm_present: Some(true),
                tpm_version: Some("2.0".to_string()),
                is_virtual_machine_hint: Some(false),
                os_support: None,
            },
            cpu: CpuInfo {
                model_name: Some("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz".to_string()),
                vendor: Some("GenuineIntel".to_string()),
                family_generation: Some("Intel Core 8e génération".to_string()),
                generation_number: Some(8),
                architecture: Some("x86_64 (64 bits)".to_string()),
                physical_cores: Some(4),
                logical_processors: Some(8),
                nominal_mhz: Some(1800),
                max_mhz: Some(1800),
                current_mhz: Some(1600),
                virtualization_supported: Some(true),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            memory: MemoryInfo {
                installed_bytes: Some(12 * 1024 * 1024 * 1024),
                usable_bytes: Some(12_720_496_640),
                available_bytes: Some(5_000_000_000),
                memory_load_percent: Some(60),
                total_slots_declared: Some(2),
                occupied_slots: Some(2),
                free_slots_declared: Some(0),
                max_capacity_firmware_bytes: Some(32 * 1024 * 1024 * 1024),
                slots: vec![],
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            disks: vec![PhysicalDiskInfo {
                device_number: Some(0),
                model: "WDC WD5000LPLX-60ZNTT1".to_string(),
                bus_type: Some("SATA".to_string()),
                kind: DiskKind::Hdd,
                size_bytes: Some(500_107_862_016),
                is_system_disk: true,
                smart: None,
                provenance: MeasurementProvenance::Measured,
                note: None,
            }],
            volumes: vec![],
            gpus: vec![GpuAdapterInfo {
                name: "Intel(R) UHD Graphics 620".to_string(),
                vendor: Some("Intel".to_string()),
                is_integrated_hint: Some(true),
                dedicated_vram_bytes: Some(128 * 1024 * 1024),
                shared_system_bytes: Some(6 * 1024 * 1024 * 1024),
                driver_version: Some("31.0.101.2141".to_string()),
                provenance: MeasurementProvenance::Measured,
            }],
            display: DisplayInfo {
                adapter_name: None,
                width_px: Some(1366),
                height_px: Some(768),
                refresh_hz: Some(60),
                dpi: Some(96),
                scale_percent: Some(100),
                monitor_count: 1,
                provenance: MeasurementProvenance::Measured,
            },
            peripherals: PeripheralsSummary::default(),
            battery: BatteryInfo {
                presence: BatteryPresence::Present,
                device_name: Some("Primary".to_string()),
                ac_connected: Some(true),
                charge_percent: Some(99),
                state_label_fr: "Stable".to_string(),
                design_capacity_mwh: Some(48_017),
                full_charge_capacity_mwh: Some(27_178),
                cycle_count: Some(757),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            passive_diag: PassiveDiagnosticsSummary::default(),
            collected_at_local: "26/12/2026".to_string(),
            collection_duration_ms: 15,
            warnings: vec![],
        }
    }

    #[test]
    fn flags_hdd_when_ssd_claimed_and_flags_worn_battery_claimed_new() {
        let snap = sample_snapshot();
        let claims = VendorClaims {
            cpu_claim: "Core i7".to_string(),
            ram_gb: Some(16),
            storage_gb: Some(500),
            storage_type: Some(ClaimedStorageType::Ssd),
            battery_claimed_new: Some(true),
            ..Default::default()
        };

        let rows = compare_vendor_claims(&snap, &claims);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].status, ClaimMatchStatus::MismatchObserved); // i7 vs i5-8250U
        assert_eq!(rows[1].status, ClaimMatchStatus::MismatchObserved); // 16 Go vs 12 Go
        assert_eq!(rows[2].status, ClaimMatchStatus::MismatchObserved); // SSD vs HDD
        assert_eq!(rows[3].status, ClaimMatchStatus::MismatchObserved); // 57% vs "new"
    }

    #[test]
    fn normalizes_500gb_decimal_vs_465gib_and_flags_vague_i5() {
        let snap = sample_snapshot();
        let claims = VendorClaims {
            cpu_claim: "Core i5".to_string(),
            ram_gb: Some(12),
            storage_gb: Some(500),
            storage_type: Some(ClaimedStorageType::Hdd),
            ..Default::default()
        };

        let rows = compare_vendor_claims(&snap, &claims);
        assert_eq!(rows[0].status, ClaimMatchStatus::InsufficientClaim); // vague "Core i5"
        assert_eq!(rows[1].status, ClaimMatchStatus::Matches); // 12 Go
        assert_eq!(rows[2].status, ClaimMatchStatus::Matches); // 500 Go HDD == 465.8 Gio
    }
}
