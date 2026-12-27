//! Offline deterministic LAME Knowledge Engine (Windows).
//!
//! All data is loaded from structured, sourced JSON files in `knowledge/`
//! with zero LLM, zero internet requests, zero executable commands, and strict
//! schema/reference validation.

use std::collections::HashSet;

use lame_scalpel_domain::{
    BatteryPresence, ClaimComparisonRow, ClaimMatchStatus, DiskKind, HardwareSnapshot,
    InspectionStatus, RecordedTestResult, compute_battery_capacity_percent, format_capacity_dual,
};
use serde::{Deserialize, Serialize};

const MANIFEST_JSON: &str = include_str!("../../../knowledge/manifest.json");
const SOURCES_JSON: &str = include_str!("../../../knowledge/sources.json");
const OEM_FAMILIES_JSON: &str = include_str!("../../../knowledge/oem_families.json");
const USAGES_JSON: &str = include_str!("../../../knowledge/usages.json");
const ADVICE_RULES_JSON: &str = include_str!("../../../knowledge/advice_rules.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeManifest {
    pub schema_version: String,
    pub kb_version: String,
    pub updated_date: String,
    pub maintainer: String,
    pub covered_families: Vec<String>,
    pub known_gaps: Vec<String>,
    pub enrichment_guide: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeSource {
    pub id: String,
    pub title: String,
    pub url: String,
    pub consulted_date: String,
    pub scope: String,
    pub validation_status: String,
    pub license_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OemFamilyGuide {
    pub id: String,
    pub keywords: Vec<String>,
    pub family_name: String,
    pub source_id: String,
    pub summary_fr: String,
    pub check_before_buying_fr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageProfile {
    pub id: String,
    pub title_fr: String,
    pub examples_fr: String,
    pub lighter_alternatives_fr: String,
    pub requires_internet: bool,
    pub min_ram_gb: f64,
    pub comfort_ram_gb: f64,
    pub min_cores: u32,
    pub prefers_ssd: bool,
    pub needs_dedicated_gpu: bool,
    pub source_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdviceRule {
    pub id: String,
    pub title_fr: String,
    pub source_id: String,
    pub happening_fr: String,
    pub means_fr: String,
    pub free_action_fr: String,
    pub upgrade_option_fr: String,
    pub check_before_spending_fr: String,
}

pub struct KnowledgeBase {
    pub manifest: KnowledgeManifest,
    pub sources: Vec<KnowledgeSource>,
    pub oem_families: Vec<OemFamilyGuide>,
    pub usages: Vec<UsageProfile>,
    pub advice_rules: Vec<AdviceRule>,
}

impl KnowledgeBase {
    /// Parses and validates all embedded knowledge files.
    pub fn load() -> Result<Self, String> {
        let manifest: KnowledgeManifest = serde_json::from_str(MANIFEST_JSON)
            .map_err(|e| format!("manifest.json invalide : {e}"))?;
        let sources: Vec<KnowledgeSource> = serde_json::from_str(SOURCES_JSON)
            .map_err(|e| format!("sources.json invalide : {e}"))?;
        let oem_families: Vec<OemFamilyGuide> = serde_json::from_str(OEM_FAMILIES_JSON)
            .map_err(|e| format!("oem_families.json invalide : {e}"))?;
        let usages: Vec<UsageProfile> =
            serde_json::from_str(USAGES_JSON).map_err(|e| format!("usages.json invalide : {e}"))?;
        let advice_rules: Vec<AdviceRule> = serde_json::from_str(ADVICE_RULES_JSON)
            .map_err(|e| format!("advice_rules.json invalide : {e}"))?;

        let kb = Self {
            manifest,
            sources,
            oem_families,
            usages,
            advice_rules,
        };
        kb.validate()?;
        Ok(kb)
    }

    /// Validates unique IDs, source references, and non-empty fields.
    pub fn validate(&self) -> Result<(), String> {
        let mut source_ids = HashSet::new();
        for s in &self.sources {
            if s.id.trim().is_empty() || s.title.trim().is_empty() {
                return Err("Source avec id ou titre vide".to_string());
            }
            if !source_ids.insert(s.id.clone()) {
                return Err(format!("Doublon source_id : {}", s.id));
            }
        }

        let mut rule_ids = HashSet::new();
        for r in &self.advice_rules {
            if !rule_ids.insert(r.id.clone()) {
                return Err(format!("Doublon rule_id : {}", r.id));
            }
            if !source_ids.contains(&r.source_id) {
                return Err(format!(
                    "Source inconnue dans règle {} : {}",
                    r.id, r.source_id
                ));
            }
            if r.happening_fr.trim().is_empty()
                || r.means_fr.trim().is_empty()
                || r.free_action_fr.trim().is_empty()
            {
                return Err(format!("Texte incomplet dans règle {}", r.id));
            }
        }

        let mut usage_ids = HashSet::new();
        for u in &self.usages {
            if !usage_ids.insert(u.id.clone()) {
                return Err(format!("Doublon usage_id : {}", u.id));
            }
            if !source_ids.contains(&u.source_id) {
                return Err(format!(
                    "Source inconnue dans usage {} : {}",
                    u.id, u.source_id
                ));
            }
        }

        for oem in &self.oem_families {
            if !source_ids.contains(&oem.source_id) {
                return Err(format!(
                    "Source inconnue dans OEM {} : {}",
                    oem.id, oem.source_id
                ));
            }
        }

        Ok(())
    }

    pub fn source_title(&self, source_id: &str) -> String {
        self.sources
            .iter()
            .find(|s| s.id == source_id)
            .map(|s| format!("{} ({})", s.title, s.consulted_date))
            .unwrap_or_else(|| source_id.to_string())
    }
}

/// Concrete advice card structured as "ce qui se passe → ce que ça veut dire → ce qu'on fait".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdviceCard {
    pub id: String,
    pub severity: InspectionStatus,
    pub title_fr: String,
    pub happening_fr: String,
    pub means_fr: String,
    pub free_action_fr: String,
    pub upgrade_option_fr: String,
    pub check_before_spending_fr: String,
    pub source_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsageVerdict {
    Adapted,
    PossibleWithLimits,
    PoorlyAdapted,
    InsufficientData,
}

impl UsageVerdict {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Adapted => "✓",
            Self::PossibleWithLimits => "⚠",
            Self::PoorlyAdapted => "✕",
            Self::InsufficientData => "—",
        }
    }

    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Adapted => "Adapté",
            Self::PossibleWithLimits => "Possible avec limites",
            Self::PoorlyAdapted => "Peu adapté",
            Self::InsufficientData => "Données insuffisantes",
        }
    }

    pub fn status_kind(self) -> InspectionStatus {
        match self {
            Self::Adapted => InspectionStatus::Observed,
            Self::PossibleWithLimits => InspectionStatus::ToVerify,
            Self::PoorlyAdapted => InspectionStatus::ProblemObserved,
            Self::InsufficientData => InspectionStatus::Unavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageAssessment {
    pub usage_id: String,
    pub title_fr: String,
    pub verdict: UsageVerdict,
    pub explanation_fr: String,
    pub examples_fr: String,
    pub lighter_alternatives_fr: String,
    pub requires_internet_note_fr: String,
    pub source_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpgradeOption {
    FreeActionsOnly,
    UpgradeHddToSsd,
    AddRam4Gb,
    AddRam8Gb,
}

impl UpgradeOption {
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::FreeActionsOnly => "Actions logicielles gratuites (sans achat)",
            Self::UpgradeHddToSsd => "Remplacement HDD → SSD compatible",
            Self::AddRam4Gb => "Ajout conditionnel +4 Go RAM",
            Self::AddRam8Gb => "Ajout conditionnel +8 Go RAM",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeSimulation {
    pub option: UpgradeOption,
    pub feasibility_fr: String,
    pub before_summary_fr: String,
    pub after_summary_fr: String,
    pub what_improves_fr: String,
    pub what_does_not_change_fr: String,
    pub checks_required_fr: String,
}

/// Evaluates prioritized, neutral French advice cards from hardware readings,
/// vendor discrepancies, and recorded test results.
pub fn evaluate_advice(
    kb: &KnowledgeBase,
    snapshot: &HardwareSnapshot,
    comparisons: &[ClaimComparisonRow],
    tests: &[RecordedTestResult],
) -> Vec<AdviceCard> {
    let mut cards = Vec::new();
    let add_rule = |cards: &mut Vec<AdviceCard>, id: &str, severity: InspectionStatus| {
        if let Some(r) = kb.advice_rules.iter().find(|r| r.id == id) {
            cards.push(AdviceCard {
                id: r.id.clone(),
                severity,
                title_fr: r.title_fr.clone(),
                happening_fr: r.happening_fr.clone(),
                means_fr: r.means_fr.clone(),
                free_action_fr: r.free_action_fr.clone(),
                upgrade_option_fr: r.upgrade_option_fr.clone(),
                check_before_spending_fr: r.check_before_spending_fr.clone(),
                source_label: kb.source_title(&r.source_id),
            });
        }
    };

    // 1. Vendor claim discrepancies first
    for cmp in comparisons {
        if matches!(cmp.status, ClaimMatchStatus::MismatchObserved) {
            cards.push(AdviceCard {
                id: format!("claim-{}", cmp.field_fr),
                severity: InspectionStatus::ProblemObserved,
                title_fr: format!("Écart sur l'annonce : {}", cmp.field_fr),
                happening_fr: format!(
                    "Annoncé : « {} » · Détecté : « {} ».",
                    cmp.claimed_fr, cmp.detected_fr
                ),
                means_fr: cmp.explanation_fr.clone(),
                free_action_fr: "Montrez cette différence factuelle au vendeur sans l'accuser et demandez une explication ou une vérification.".to_string(),
                upgrade_option_fr: "Comparez avec d'autres machines ou négociez uniquement si la configuration réelle vous convient.".to_string(),
                check_before_spending_fr: "Ne payez jamais pour une caractéristique non confirmée ci-dessus.".to_string(),
                source_label: cmp.source_fr.clone(),
            });
        }
    }

    // 2. SMART alert
    if snapshot.disks.iter().any(|d| {
        d.smart
            .as_ref()
            .is_some_and(|s| s.predict_failure == Some(true))
    }) {
        add_rule(
            &mut cards,
            "rule-smart-alert",
            InspectionStatus::ProblemObserved,
        );
    }

    // 3. System disk is mechanical HDD
    let system_is_hdd = snapshot
        .disks
        .iter()
        .find(|d| d.is_system_disk)
        .or_else(|| snapshot.disks.first())
        .is_some_and(|d| matches!(d.kind, DiskKind::Hdd));
    if system_is_hdd {
        add_rule(&mut cards, "rule-hdd-system", InspectionStatus::ToVerify);
    }

    // 4. Low RAM <= 4.5 GiB
    let ram_gib = snapshot
        .memory
        .usable_bytes
        .or(snapshot.memory.installed_bytes)
        .map(|b| b as f64 / (1024.0 * 1024.0 * 1024.0));
    if ram_gib.is_some_and(|g| g <= 4.5) {
        add_rule(
            &mut cards,
            "rule-ram-4gb-or-less",
            InspectionStatus::ToVerify,
        );
    }

    // 5. Battery wear
    if matches!(snapshot.battery.presence, BatteryPresence::Present)
        && let Some(pct) = compute_battery_capacity_percent(
            snapshot.battery.design_capacity_mwh,
            snapshot.battery.full_charge_capacity_mwh,
        )
    {
        if pct < 50 {
            add_rule(
                &mut cards,
                "rule-battery-worn",
                InspectionStatus::ProblemObserved,
            );
        } else if pct < 80 {
            add_rule(
                &mut cards,
                "rule-battery-moderate-wear",
                InspectionStatus::ToVerify,
            );
        }
    }

    // 6. Windows 10 lifecycle note
    if snapshot
        .system
        .os_support
        .as_ref()
        .is_some_and(|s| s.needs_attention)
    {
        add_rule(
            &mut cards,
            "rule-win10-lifecycle",
            InspectionStatus::ToVerify,
        );
    }

    // 7. Interactive / active test anomalies
    for t in tests {
        if matches!(t.outcome, lame_scalpel_domain::TestOutcome::ProblemObserved) {
            cards.push(AdviceCard {
                id: format!("test-issue-{}", t.id),
                severity: InspectionStatus::ProblemObserved,
                title_fr: format!("Point signalé pendant le test : {}", t.title_fr),
                happening_fr: t.summary_fr.clone(),
                means_fr: "Un défaut constaté lors d'un test réel (clavier, écran, son, port ou charge) peut gêner votre usage quotidien ou coûter une réparation.".to_string(),
                free_action_fr: "Refaites le test une seconde fois pour confirmer qu'il ne s'agit pas d'un mauvais branchement ou d'une autorisation Windows désactivée.".to_string(),
                upgrade_option_fr: "Demandez un contrôle en atelier LAME ou vérifiez la disponibilité et le coût de la pièce avant de décider.".to_string(),
                check_before_spending_fr: "Vérifiez s'il s'agit d'un défaut matériel réel ou d'un pilote manquant.".to_string(),
                source_label: t.provenance.label_fr().to_string(),
            });
        }
    }

    // 8. OEM family guidance (HP ProBook/EliteBook, Dell Latitude, Lenovo ThinkPad)
    let model_combined = format!(
        "{} {}",
        snapshot.system.manufacturer.as_deref().unwrap_or_default(),
        snapshot.system.model.as_deref().unwrap_or_default()
    )
    .to_ascii_lowercase();
    for oem in &kb.oem_families {
        if oem.keywords.iter().any(|k| model_combined.contains(k)) {
            cards.push(AdviceCard {
                id: oem.id.clone(),
                severity: InspectionStatus::Observed,
                title_fr: format!("Repère modèle : {}", oem.family_name),
                happening_fr: oem.summary_fr.clone(),
                means_fr: "Connaître la famille du châssis évite de croire à tort qu'une pièce est facilement évolutive ou soudée.".to_string(),
                free_action_fr: "Inspectez l'onglet Mon PC (emplacements mémoire SMBIOS, disques physiques, batterie).".to_string(),
                upgrade_option_fr: oem.check_before_buying_fr.clone(),
                check_before_spending_fr: "Ne commandez jamais une barrette ou un SSD sans vérifier la référence exacte de la sous-version du PC.".to_string(),
                source_label: kb.source_title(&oem.source_id),
            });
        }
    }

    // 9. Pedagogical GHz / i7 vs i5 card (always helpful or if no major alert)
    add_rule(&mut cards, "rule-ghz-i7-myth", InspectionStatus::Observed);

    if cards
        .iter()
        .all(|c| !matches!(c.severity, InspectionStatus::ProblemObserved))
        && !system_is_hdd
    {
        add_rule(
            &mut cards,
            "rule-healthy-baseline",
            InspectionStatus::Observed,
        );
    }

    cards
}

/// Evaluates concrete Windows usages honestly with 4 states (never a universal score).
pub fn evaluate_usages(kb: &KnowledgeBase, snapshot: &HardwareSnapshot) -> Vec<UsageAssessment> {
    let ram_gib = snapshot
        .memory
        .installed_bytes
        .or(snapshot.memory.usable_bytes)
        .map(|b| b as f64 / (1024.0 * 1024.0 * 1024.0));
    let cores = snapshot.cpu.physical_cores;
    let primary_disk = snapshot
        .disks
        .iter()
        .find(|d| d.is_system_disk)
        .or_else(|| snapshot.disks.first());
    let has_ssd = primary_disk.is_some_and(|d| d.kind.is_ssd());
    let has_hdd = primary_disk.is_some_and(|d| matches!(d.kind, DiskKind::Hdd));
    let has_dedicated_gpu = snapshot
        .gpus
        .iter()
        .any(|g| g.is_integrated_hint == Some(false));

    kb.usages
        .iter()
        .map(|u| {
            let mut limits = Vec::new();
            let verdict = match (ram_gib, cores) {
                (None, _) | (_, None) => UsageVerdict::InsufficientData,
                (Some(r), Some(c)) => {
                    if r + 0.5 < u.min_ram_gb || c < u.min_cores {
                        limits.push(format!(
                            "Ressources en dessous du seuil conseillé ({:.1} Gio RAM · {} cœurs).",
                            r, c
                        ));
                        UsageVerdict::PoorlyAdapted
                    } else if u.needs_dedicated_gpu && !has_dedicated_gpu {
                        limits.push(
                            "Aucune puce graphique dédiée détectée : adapté seulement aux usages très légers de cette catégorie."
                                .to_string(),
                        );
                        UsageVerdict::PoorlyAdapted
                    } else {
                        if r + 0.5 < u.comfort_ram_gb {
                            limits.push(format!(
                                "RAM suffisante pour démarrer ({:.1} Gio), mais {} Go recommandés pour travailler avec plusieurs fenêtres.",
                                r, u.comfort_ram_gb as u32
                            ));
                        }
                        if u.prefers_ssd && has_hdd {
                            limits.push(
                                "Disque mécanique (HDD) détecté : temps de chargement plus longs qu'avec un SSD."
                                    .to_string(),
                            );
                        }
                        if limits.is_empty() {
                            UsageVerdict::Adapted
                        } else {
                            UsageVerdict::PossibleWithLimits
                        }
                    }
                }
            };

            let explanation_fr = match verdict {
                UsageVerdict::Adapted => {
                    "La RAM, le nombre de cœurs et le stockage observés conviennent à cet usage courant."
                        .to_string()
                }
                UsageVerdict::PossibleWithLimits | UsageVerdict::PoorlyAdapted => limits.join(" "),
                UsageVerdict::InsufficientData => {
                    "Impossible de confirmer cet usage : RAM ou nombre de cœurs non lus."
                        .to_string()
                }
            };

            let internet_note = if u.requires_internet {
                "Cet usage nécessite une connexion Internet ; LAME Scalpel fonctionne hors ligne."
            } else {
                if has_ssd {
                    "Fonctionne hors ligne sur ce PC selon les logiciels installés."
                } else {
                    "Fonctionne hors ligne avec des logiciels installés localement."
                }
            };

            UsageAssessment {
                usage_id: u.id.clone(),
                title_fr: u.title_fr.clone(),
                verdict,
                explanation_fr,
                examples_fr: u.examples_fr.clone(),
                lighter_alternatives_fr: u.lighter_alternatives_fr.clone(),
                requires_internet_note_fr: internet_note.to_string(),
                source_label: kb.source_title(&u.source_id),
            }
        })
        .collect()
}

/// Indicative, non-benchmark upgrade simulation (never invents %, seconds, FPS, or prices).
pub fn simulate_upgrade(snapshot: &HardwareSnapshot, option: UpgradeOption) -> UpgradeSimulation {
    let ram_bytes = snapshot
        .memory
        .installed_bytes
        .or(snapshot.memory.usable_bytes);
    let current_ram_str = ram_bytes
        .map(format_capacity_dual)
        .unwrap_or_else(|| "RAM inconnue".to_string());
    let primary = snapshot
        .disks
        .iter()
        .find(|d| d.is_system_disk)
        .or_else(|| snapshot.disks.first());
    let disk_str = primary
        .map(|d| {
            format!(
                "{} ({})",
                d.kind.label_fr(),
                d.size_bytes
                    .map(format_capacity_dual)
                    .unwrap_or_else(|| "taille inconnue".to_string())
            )
        })
        .unwrap_or_else(|| "Disque inconnu".to_string());

    let any_soldered = snapshot.memory.slots.iter().any(|s| s.is_soldered_hint);
    let free_slots = snapshot.memory.free_slots_declared;

    match option {
        UpgradeOption::FreeActionsOnly => UpgradeSimulation {
            option,
            feasibility_fr: "Réalisable immédiatement sans achat.".to_string(),
            before_summary_fr: format!("Config actuelle : {current_ram_str} · {disk_str}"),
            after_summary_fr: "Même matériel, moins de programmes en arrière-plan.".to_string(),
            what_improves_fr: "Fermer les onglets inutilisés, désactiver les lancements automatiques superflus et libérer de l'espace disque aide à réduire la saturation mémoire.".to_string(),
            what_does_not_change_fr: "La limite physique d'un disque HDD ou d'une RAM très faible reste présente en charge lourde.".to_string(),
            checks_required_fr: "Aucune dépense requise ; sauvegardez toujours avant de supprimer des fichiers.".to_string(),
        },
        UpgradeOption::UpgradeHddToSsd => {
            let already_ssd = primary.is_some_and(|d| d.kind.is_ssd());
            UpgradeSimulation {
                option,
                feasibility_fr: if already_ssd {
                    "Le disque principal est déjà un SSD : remplacement inutile sauf manque de capacité.".to_string()
                } else {
                    "Piste prioritaire si le disque principal est un HDD mécanique.".to_string()
                },
                before_summary_fr: format!("Stockage principal actuel : {disk_str}"),
                after_summary_fr: "Système et logiciels installés sur un SSD compatible.".to_string(),
                what_improves_fr: "Le démarrage de Windows, l'ouverture des logiciels (Word, navigateur, IDE) et la réactivité générale deviennent nettement plus confortables.".to_string(),
                what_does_not_change_fr: "La puissance du processeur, la carte graphique (jeux/3D) et l'usure de la batterie ne changent pas.".to_string(),
                checks_required_fr: "Vérifier le connecteur compatible (SATA 2,5\" ou M.2 SATA / NVMe) et sauvegarder les données avant migration.".to_string(),
            }
        }
        UpgradeOption::AddRam4Gb | UpgradeOption::AddRam8Gb => {
            let add_gb: u64 = if matches!(option, UpgradeOption::AddRam8Gb) { 8 } else { 4 };
            let after_ram = ram_bytes
                .map(|b| format_capacity_dual(b.saturating_add(add_gb * 1024 * 1024 * 1024)))
                .unwrap_or_else(|| format!("+{add_gb} Go conditionnels"));

            let feasibility = if any_soldered && free_slots == Some(0) {
                "Attention : les informations SMBIOS suggèrent une mémoire soudée ou aucun emplacement libre annoncé. L'ajout peut être impossible."
            } else if free_slots.is_some_and(|f| f > 0) {
                "Conditionnellement possible : SMBIOS déclare au moins un emplacement libre (à confirmer physiquement)."
            } else {
                "Conditionnel : nécessite vérification manuelle d'un slot libre ou remplacement d'une barrette existante."
            };

            UpgradeSimulation {
                option,
                feasibility_fr: feasibility.to_string(),
                before_summary_fr: format!("RAM actuelle : {current_ram_str}"),
                after_summary_fr: format!("RAM hypothétique : {after_ram}"),
                what_improves_fr: "Permet de garder davantage d'onglets navigateur, PDF, bureautique ou outils de développement ouverts simultanément.".to_string(),
                what_does_not_change_fr: "La vitesse d'un disque HDD lent, le processeur et la mémoire vidéo dédiée ne changent pas.".to_string(),
                checks_required_fr: "Confirmer DDR3/DDR4/DDR5, format SO-DIMM/DIMM, absence de RAM soudée, et la limite maximale OEM du châssis.".to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lame_scalpel_domain::*;

    struct FixtureSpec<'a> {
        model: &'a str,
        cpu_model: &'a str,
        cpu_gen: Option<u32>,
        cores: u32,
        ram_gb: u64,
        disk_kind: DiskKind,
        soldered: bool,
        battery_full: u64,
    }

    fn fixture_snapshot(spec: FixtureSpec<'_>) -> HardwareSnapshot {
        HardwareSnapshot {
            system: SystemOverview {
                manufacturer: Some("HP".to_string()),
                model: Some(spec.model.to_string()),
                os_name: Some("Windows 10 Pro (22H2)".to_string()),
                os_build: Some("19045.6466".to_string()),
                os_build_number: Some(19045),
                os_architecture: Some("64 bits (x86_64)".to_string()),
                firmware_mode: Some(FirmwareMode::Uefi),
                secure_boot_enabled: Some(true),
                tpm_present: Some(true),
                tpm_version: Some("2.0".to_string()),
                is_virtual_machine_hint: Some(false),
                os_support: Some(OsSupportSummary {
                    status_label_fr: "Windows 10 standard — fin de support oct. 2025".to_string(),
                    needs_attention: true,
                    explanation_fr: "Support terminé par défaut.".to_string(),
                }),
            },
            cpu: CpuInfo {
                model_name: Some(spec.cpu_model.to_string()),
                vendor: Some("GenuineIntel".to_string()),
                family_generation: spec.cpu_gen.map(|g| format!("Intel Core {g}e génération")),
                generation_number: spec.cpu_gen,
                architecture: Some("x86_64".to_string()),
                physical_cores: Some(spec.cores),
                logical_processors: Some(spec.cores * 2),
                nominal_mhz: Some(1800),
                max_mhz: Some(1800),
                current_mhz: Some(1600),
                virtualization_supported: Some(true),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            memory: MemoryInfo {
                installed_bytes: Some(spec.ram_gb * 1024 * 1024 * 1024),
                usable_bytes: Some(spec.ram_gb * 1024 * 1024 * 1024),
                available_bytes: Some(2 * 1024 * 1024 * 1024),
                memory_load_percent: Some(50),
                total_slots_declared: Some(if spec.soldered { 1 } else { 2 }),
                occupied_slots: Some(1),
                free_slots_declared: Some(if spec.soldered { 0 } else { 1 }),
                max_capacity_firmware_bytes: Some(32 * 1024 * 1024 * 1024),
                slots: vec![MemorySlotInfo {
                    locator: "DIMM 1".to_string(),
                    populated: true,
                    size_bytes: Some(spec.ram_gb * 1024 * 1024 * 1024),
                    memory_type: Some("DDR4".to_string()),
                    form_factor: Some("SO-DIMM".to_string()),
                    configured_speed_mts: Some(2400),
                    is_soldered_hint: spec.soldered,
                }],
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            disks: vec![PhysicalDiskInfo {
                device_number: Some(0),
                model: "Test Disk".to_string(),
                bus_type: Some("SATA".to_string()),
                kind: spec.disk_kind,
                size_bytes: Some(500_000_000_000),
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
                shared_system_bytes: Some(4 * 1024 * 1024 * 1024),
                driver_version: None,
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
                charge_percent: Some(100),
                state_label_fr: "Stable".to_string(),
                design_capacity_mwh: Some(48_000),
                full_charge_capacity_mwh: Some(spec.battery_full),
                cycle_count: Some(500),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            passive_diag: PassiveDiagnosticsSummary::default(),
            collected_at_local: "26/12/2026".to_string(),
            collection_duration_ms: 10,
            warnings: vec![],
        }
    }

    #[test]
    fn knowledge_base_validates_all_sources_and_ids() {
        let kb = KnowledgeBase::load().expect("KB must parse and validate cleanly");
        assert!(kb.usages.len() >= 10);
        assert!(kb.advice_rules.len() >= 8);
        assert!(kb.oem_families.len() >= 3);
    }

    #[test]
    fn evaluates_hdd_low_ram_worn_battery_win10_and_probook_oem() {
        let kb = KnowledgeBase::load().unwrap();
        let snap = fixture_snapshot(FixtureSpec {
            model: "HP ProBook 640 G4",
            cpu_model: "Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz",
            cpu_gen: Some(8),
            cores: 4,
            ram_gb: 4,
            disk_kind: DiskKind::Hdd,
            soldered: false,
            battery_full: 19_200,
        });
        let advice = evaluate_advice(&kb, &snap, &[], &[]);
        let ids: Vec<_> = advice.iter().map(|a| a.id.as_str()).collect();
        assert!(ids.contains(&"rule-hdd-system"));
        assert!(ids.contains(&"rule-ram-4gb-or-less"));
        assert!(ids.contains(&"rule-battery-worn"));
        assert!(ids.contains(&"rule-win10-lifecycle"));
        assert!(ids.contains(&"oem-hp-probook-elitebook"));
    }

    #[test]
    fn usages_handle_missing_data_without_guessing_and_flag_dedicated_gpu_needs() {
        let kb = KnowledgeBase::load().unwrap();
        let snap = fixture_snapshot(FixtureSpec {
            model: "Dell Latitude 5490",
            cpu_model: "Intel(R) Core(TM) i5-8350U",
            cpu_gen: Some(8),
            cores: 4,
            ram_gb: 16,
            disk_kind: DiskKind::SsdNvme,
            soldered: false,
            battery_full: 42_000,
        });
        let usages = evaluate_usages(&kb, &snap);
        let office = usages
            .iter()
            .find(|u| u.usage_id == "usage-office")
            .unwrap();
        assert_eq!(office.verdict, UsageVerdict::Adapted);
        let gaming = usages
            .iter()
            .find(|u| u.usage_id == "usage-gaming")
            .unwrap();
        assert_eq!(gaming.verdict, UsageVerdict::PoorlyAdapted);

        let mut missing_cpu = snap;
        missing_cpu.cpu.physical_cores = None;
        let usages_missing = evaluate_usages(&kb, &missing_cpu);
        assert!(
            usages_missing
                .iter()
                .all(|u| u.verdict == UsageVerdict::InsufficientData)
        );
    }

    #[test]
    fn upgrade_simulation_warns_when_ram_looks_soldered() {
        let snap = fixture_snapshot(FixtureSpec {
            model: "Lenovo ThinkPad X280",
            cpu_model: "Intel(R) Core(TM) i5-8250U",
            cpu_gen: Some(8),
            cores: 4,
            ram_gb: 8,
            disk_kind: DiskKind::SsdNvme,
            soldered: true,
            battery_full: 40_000,
        });
        let sim = simulate_upgrade(&snap, UpgradeOption::AddRam8Gb);
        assert!(sim.feasibility_fr.to_ascii_lowercase().contains("soudée"));
    }
}
