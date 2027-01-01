//! Self-contained WhatsApp-ready HTML report generator, versioned JSON import/export,
//! atomic local file persistence, and neutral multi-PC comparison.

use std::path::Path;

use base64::Engine as _;
use lame_scalpel_domain::{
    BatteryPresence, ClaimComparisonRow, HardwareSnapshot, MachineKind, PurchaseCondition,
    RecordedTestResult, TestOutcome, compute_battery_capacity_percent, format_capacity_dual,
    format_machine_name, format_mhz,
};
use lame_scalpel_knowledge_engine::{AdviceCard, UsageAssessment};
use serde::{Deserialize, Serialize};

const LOGO_PNG_BYTES: &[u8] =
    include_bytes!("../../../assets/branding/Logo_LAME_INFORMATIQUE_concept3.png");

const MAX_IMPORT_JSON_BYTES: u64 = 2 * 1024 * 1024;
pub const REPORT_SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectionReport {
    pub schema_version: String,
    pub app_version: String,
    pub kb_version: String,
    pub generated_at_local: String,
    pub portable_mode: bool,
    pub machine_kind: MachineKind,
    pub purchase_condition: PurchaseCondition,
    pub label_optional: String,
    pub price_display_optional: String,
    pub snapshot: HardwareSnapshot,
    pub vendor_claims: lame_scalpel_domain::VendorClaims,
    pub claim_comparisons: Vec<ClaimComparisonRow>,
    pub recorded_tests: Vec<RecordedTestResult>,
    pub advice_cards: Vec<AdviceCard>,
    pub usage_assessments: Vec<UsageAssessment>,
}

/// Multi-PC neutral comparison row (never produces a score or buying verdict).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiPcComparisonEntry {
    pub label: String,
    pub date: String,
    pub price_display: String,
    pub cpu_summary: String,
    pub ram_summary: String,
    pub storage_summary: String,
    pub battery_summary: String,
    pub gpu_summary: String,
    pub tests_done_summary: String,
    pub focus_usage_summary: String,
    pub alerts_count: usize,
}

/// Builds a neutral side-by-side table across 2+ imported/current reports.
pub fn compare_reports(
    reports: &[InspectionReport],
    focus_usage_id: Option<&str>,
) -> Vec<MultiPcComparisonEntry> {
    reports
        .iter()
        .enumerate()
        .map(|(idx, rep)| {
            let label = if !rep.label_optional.trim().is_empty() {
                rep.label_optional.trim().to_string()
            } else {
                let model = rep
                    .snapshot
                    .system
                    .model
                    .as_deref()
                    .unwrap_or("PC inspecté");
                format!("PC {} — {model}", idx + 1)
            };

            let price_display = if !rep.price_display_optional.trim().is_empty() {
                rep.price_display_optional.trim().to_string()
            } else if let Some(amt) = rep.vendor_claims.price_amount {
                let cur = rep
                    .vendor_claims
                    .price_currency
                    .map(|c| c.label())
                    .unwrap_or("");
                format!("{amt} {cur}").trim().to_string()
            } else {
                "Non saisi".to_string()
            };

            let cpu_summary = format!(
                "{} ({} cœurs)",
                rep.snapshot
                    .cpu
                    .model_name
                    .as_deref()
                    .unwrap_or("CPU inconnu"),
                rep.snapshot
                    .cpu
                    .physical_cores
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".to_string())
            );

            let ram_summary = rep
                .snapshot
                .memory
                .installed_bytes
                .or(rep.snapshot.memory.usable_bytes)
                .map(format_capacity_dual)
                .unwrap_or_else(|| "Indisponible".to_string());

            let storage_summary = rep
                .snapshot
                .disks
                .iter()
                .find(|d| d.is_system_disk)
                .or_else(|| rep.snapshot.disks.first())
                .map(|d| {
                    format!(
                        "{} · {}",
                        d.kind.label_fr(),
                        d.size_bytes
                            .map(format_capacity_dual)
                            .unwrap_or_else(|| "?".to_string())
                    )
                })
                .unwrap_or_else(|| "Inconnu".to_string());

            let battery_summary = match rep.snapshot.battery.presence {
                BatteryPresence::Absent => "Aucune batterie détectée".to_string(),
                BatteryPresence::Indeterminate => "Non lisible".to_string(),
                BatteryPresence::Present => {
                    let cap = compute_battery_capacity_percent(
                        rep.snapshot.battery.design_capacity_mwh,
                        rep.snapshot.battery.full_charge_capacity_mwh,
                    );
                    match cap {
                        Some(p) => format!("{p} % de capacité d'origine"),
                        None => "Présente (usure non lisible)".to_string(),
                    }
                }
            };

            let gpu_summary = if rep.snapshot.gpus.is_empty() {
                "Non lu".to_string()
            } else {
                rep.snapshot
                    .gpus
                    .iter()
                    .map(|g| g.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" + ")
            };

            let passed = rep
                .recorded_tests
                .iter()
                .filter(|t| matches!(t.outcome, TestOutcome::PassedInConditions))
                .count();
            let issues = rep
                .recorded_tests
                .iter()
                .filter(|t| matches!(t.outcome, TestOutcome::ProblemObserved))
                .count();
            let tests_done_summary = format!(
                "{passed} réussi(s) · {issues} problème(s) / {} test(s)",
                rep.recorded_tests.len()
            );

            let focus_usage_summary = focus_usage_id
                .and_then(|uid| rep.usage_assessments.iter().find(|u| u.usage_id == uid))
                .map(|u| {
                    format!(
                        "{} {} — {}",
                        u.verdict.symbol(),
                        u.verdict.label_fr(),
                        u.title_fr
                    )
                })
                .unwrap_or_else(|| "Voir détails dans le rapport".to_string());

            let alerts_count = issues
                + rep
                    .claim_comparisons
                    .iter()
                    .filter(|c| {
                        matches!(
                            c.status,
                            lame_scalpel_domain::ClaimMatchStatus::MismatchObserved
                        )
                    })
                    .count();

            MultiPcComparisonEntry {
                label,
                date: rep.generated_at_local.clone(),
                price_display,
                cpu_summary,
                ram_summary,
                storage_summary,
                battery_summary,
                gpu_summary,
                tests_done_summary,
                focus_usage_summary,
                alerts_count,
            }
        })
        .collect()
}

/// Generates a single self-contained HTML report optimized for WhatsApp mobile viewing.
///
/// Guarantees:
/// - Zero `<script>` tags, zero external URLs/CSS/fonts.
/// - Official LAME colors (`#003C8A`, `#0088C3`, `#00AFDD`, `#0B1221`, `#FFFFFF`, `#F4F8FC`).
/// - Official LAME logo embedded intact as Base64 PNG inside a white cartouche.
/// - All dynamic text escaped against HTML injection.
pub fn export_html_report(report: &InspectionReport) -> String {
    let logo_b64 = base64::engine::general_purpose::STANDARD.encode(LOGO_PNG_BYTES);
    let snap = &report.snapshot;
    let machine = format_machine_name(
        snap.system.manufacturer.as_deref(),
        snap.system.model.as_deref(),
        " — ",
        "Modèle non déclaré par le firmware",
    );

    let mut html = String::with_capacity(16 * 1024);
    html.push_str("<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str("<title>LAME Scalpel — Rapport d'inspection</title>\n<style>\n");
    html.push_str(
        "body{margin:0;padding:12px;background:#F4F8FC;color:#0B1221;font-family:system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;line-height:1.45;font-size:15px;}\n\
        .wrap{max-width:740px;margin:0 auto;}\n\
        .card{background:#FFFFFF;border:1px solid #D3E0EE;border-radius:10px;padding:14px;margin-bottom:12px;}\n\
        .hdr{background:#003C8A;color:#FFFFFF;border-radius:10px;padding:14px;margin-bottom:12px;display:flex;align-items:center;gap:14px;flex-wrap:wrap;}\n\
        .logo-box{background:#FFFFFF;border-radius:8px;padding:6px 10px;display:inline-flex;align-items:center;}\n\
        .logo-box img{height:44px;width:auto;display:block;}\n\
        h1{margin:0;font-size:18px;font-weight:700;color:#FFFFFF;}\n\
        h2{margin:0 0 8px 0;font-size:16px;color:#003C8A;border-bottom:1px solid #E4EEF7;padding-bottom:4px;}\n\
        .sub{font-size:13px;color:#D6ECFF;margin-top:2px;}\n\
        .warn-box{background:#FDF3E7;border:1px solid #B25E00;border-radius:8px;padding:10px;font-size:13px;color:#0B1221;margin-bottom:12px;}\n\
        .badge{display:inline-block;padding:2px 8px;border-radius:6px;font-size:12px;font-weight:700;border:1px solid;}\n\
        .st-ok{color:#1B8A4B;background:#E9F7EF;border-color:#1B8A4B;}\n\
        .st-warn{color:#B25E00;background:#FDF3E7;border-color:#B25E00;}\n\
        .st-bad{color:#C0392B;background:#FCECEB;border-color:#C0392B;}\n\
        .st-unk{color:#526579;background:#EEF2F6;border-color:#526579;}\n\
        table{width:100%;border-collapse:collapse;font-size:14px;}\n\
        th,td{text-align:left;padding:7px 6px;border-bottom:1px solid #E6EFF8;vertical-align:top;}\n\
        th{color:#003C8A;font-size:13px;}\n\
        .muted{color:#2E3D55;font-size:13px;}\n\
        .advice{border-left:4px solid #0088C3;background:#F4F8FC;padding:10px;border-radius:6px;margin-bottom:8px;}\n\
        .ftr{text-align:center;color:#2E3D55;font-size:12px;padding:12px 6px;}\n"
    );
    html.push_str("</style>\n</head>\n<body>\n<div class=\"wrap\">\n");

    html.push_str("<div class=\"hdr\">\n<div class=\"logo-box\"><img alt=\"Logo LAME INFORMATIQUE\" src=\"data:image/png;base64,");
    html.push_str(&logo_b64);
    html.push_str("\"></div>\n<div>\n<h1>LAME Scalpel — vérifiez un PC avant de payer</h1>\n");
    html.push_str(&format!(
        "<div class=\"sub\">Relevé du {} · {} · {} · KB {}</div>\n</div>\n</div>\n",
        escape_html(&report.generated_at_local),
        escape_html(report.machine_kind.label_fr()),
        escape_html(report.purchase_condition.label_fr()),
        escape_html(&report.kb_version),
    ));
    html.push_str("<div class=\"warn-box\"><strong>Information importante :</strong> Relevé indicatif à un instant donné, pas une certification du matériel, pas une garantie contre une panne, décision laissée à l'utilisateur.</div>\n");

    render_html_hardware_table(&mut html, report, &machine);
    render_html_comparisons_table(&mut html, report);
    render_html_tests_table(&mut html, report);
    render_html_advice_and_usage(&mut html, report);

    html.push_str("<div class=\"ftr\">LAME Scalpel — vérifiez un PC avant de payer · LAME informatique · On répare, on conseille, on simplifie</div>\n");
    html.push_str("</div>\n</body>\n</html>\n");
    html
}

fn render_html_hardware_table(html: &mut String, report: &InspectionReport, machine: &str) {
    let snap = &report.snapshot;
    html.push_str("<div class=\"card\">\n<h2>1. Identité matérielle détectée</h2>\n<table>\n");
    add_kv_row(html, "Machine", machine);
    if !report.price_display_optional.trim().is_empty() {
        add_kv_row(
            html,
            "Prix saisi (indicatif)",
            &report.price_display_optional,
        );
    }
    add_kv_row(
        html,
        "Système",
        &format!(
            "{} (build {})",
            snap.system.os_name.as_deref().unwrap_or("Windows"),
            snap.system.os_build.as_deref().unwrap_or("?")
        ),
    );
    add_kv_row(
        html,
        "Processeur",
        &format!(
            "{} · {} cœurs / {} logiques · {}",
            snap.cpu.model_name.as_deref().unwrap_or("Inconnu"),
            snap.cpu
                .physical_cores
                .map_or("?".to_string(), |c| c.to_string()),
            snap.cpu
                .logical_processors
                .map_or("?".to_string(), |c| c.to_string()),
            snap.cpu
                .nominal_mhz
                .map(format_mhz)
                .unwrap_or_else(|| "fréquence n/d".to_string())
        ),
    );
    add_kv_row(
        html,
        "Mémoire vive (RAM)",
        &format!(
            "{} installés · {} utilisables",
            snap.memory
                .installed_bytes
                .map(format_capacity_dual)
                .unwrap_or_else(|| "n/d".to_string()),
            snap.memory
                .usable_bytes
                .map(format_capacity_dual)
                .unwrap_or_else(|| "n/d".to_string())
        ),
    );

    let disks_txt = if snap.disks.is_empty() {
        escape_html("Aucun disque détecté")
    } else {
        snap.disks
            .iter()
            .map(|d| {
                let sz = d
                    .size_bytes
                    .map(format_capacity_dual)
                    .unwrap_or_else(|| "?".to_string());
                let smart = d
                    .smart
                    .as_ref()
                    .map(|s| format!(" — {}", s.status_label_fr))
                    .unwrap_or_default();
                escape_html(&format!(
                    "{} ({}, {}){smart}",
                    d.model,
                    d.kind.label_fr(),
                    sz
                ))
            })
            .collect::<Vec<_>>()
            .join("<br>")
    };
    html.push_str(&format!(
        "<tr><th>Disques physiques</th><td>{disks_txt}</td></tr>\n"
    ));

    let bat_txt = match snap.battery.presence {
        BatteryPresence::Absent => "Aucune batterie détectée par Windows".to_string(),
        BatteryPresence::Indeterminate => "État batterie non lisible".to_string(),
        BatteryPresence::Present => {
            let cap = compute_battery_capacity_percent(
                snap.battery.design_capacity_mwh,
                snap.battery.full_charge_capacity_mwh,
            );
            format!(
                "Charge {} % · Capacité max : {}",
                snap.battery
                    .charge_percent
                    .map_or("?".to_string(), |c| c.to_string()),
                cap.map_or("non lisible".to_string(), |p| format!("{p} % d'origine"))
            )
        }
    };
    add_kv_row(html, "Batterie", &bat_txt);

    let gpu_txt = if snap.gpus.is_empty() {
        "Non détecté".to_string()
    } else {
        snap.gpus
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    add_kv_row(html, "Graphique (GPU)", &gpu_txt);
    html.push_str("</table>\n</div>\n");
}

fn render_html_comparisons_table(html: &mut String, report: &InspectionReport) {
    if report.claim_comparisons.is_empty() {
        return;
    }
    html.push_str("<div class=\"card\">\n<h2>2. Comparaison annonce vendeur vs machine</h2>\n<table>\n<tr><th>Critère</th><th>Annoncé</th><th>Détecté</th><th>Constat</th></tr>\n");
    for row in &report.claim_comparisons {
        let cls = status_css_class(row.status.inspection_status());
        html.push_str(&format!(
            "<tr><td><strong>{}</strong></td><td>{}</td><td>{}</td><td><span class=\"badge {cls}\">{} {}</span><br><span class=\"muted\">{}</span></td></tr>\n",
            escape_html(&row.field_fr),
            escape_html(&row.claimed_fr),
            escape_html(&row.detected_fr),
            escape_html(row.status.symbol()),
            escape_html(row.status.label_fr()),
            escape_html(&row.explanation_fr),
        ));
    }
    html.push_str("</table>\n</div>\n");
}

fn render_html_tests_table(html: &mut String, report: &InspectionReport) {
    html.push_str("<div class=\"card\">\n<h2>3. Vérifications et tests</h2>\n");
    if report.recorded_tests.is_empty() {
        html.push_str(
            "<p class=\"muted\">Aucun test interactif ou avancé enregistré dans ce relevé.</p>\n",
        );
    } else {
        html.push_str(
            "<table>\n<tr><th>Test</th><th>Résultat</th><th>Preuve / détails</th></tr>\n",
        );
        for t in &report.recorded_tests {
            let cls = status_css_class(t.outcome.status_kind());
            html.push_str(&format!(
                "<tr><td><strong>{}</strong><br><span class=\"muted\">{} · {}</span></td><td><span class=\"badge {cls}\">{} {}</span></td><td>{}<br><span class=\"muted\">{}</span></td></tr>\n",
                escape_html(&t.title_fr),
                escape_html(&t.category_fr),
                escape_html(t.provenance.label_fr()),
                escape_html(t.outcome.symbol()),
                escape_html(t.outcome.label_fr()),
                escape_html(&t.summary_fr),
                escape_html(&t.evidence_fr),
            ));
        }
        html.push_str("</table>\n");
    }
    html.push_str("</div>\n");
}

fn render_html_advice_and_usage(html: &mut String, report: &InspectionReport) {
    if !report.advice_cards.is_empty() {
        html.push_str("<div class=\"card\">\n<h2>4. Les conseils de LAME INFORMATIQUE</h2>\n");
        for a in &report.advice_cards {
            let cls = status_css_class(a.severity);
            html.push_str(&format!(
                "<div class=\"advice\"><div><span class=\"badge {cls}\">{} {}</span> <strong>{}</strong></div>\n\
                <p><strong>Ce qui se passe :</strong> {}</p>\n\
                <p><strong>Ce que ça veut dire :</strong> {}</p>\n\
                <p><strong>Action gratuite :</strong> {}</p>\n\
                <p><strong>Piste d'amélioration :</strong> {}</p>\n\
                <p class=\"muted\"><strong>À vérifier avant dépense :</strong> {} · Source : {}</p></div>\n",
                escape_html(a.severity.symbol()),
                escape_html(a.severity.label_fr()),
                escape_html(&a.title_fr),
                escape_html(&a.happening_fr),
                escape_html(&a.means_fr),
                escape_html(&a.free_action_fr),
                escape_html(&a.upgrade_option_fr),
                escape_html(&a.check_before_spending_fr),
                escape_html(&a.source_label),
            ));
        }
        html.push_str("</div>\n");
    }

    if !report.usage_assessments.is_empty() {
        html.push_str("<div class=\"card\">\n<h2>5. Ce que vous pourrez faire avec ce PC</h2>\n<table>\n<tr><th>Usage</th><th>Évaluation</th><th>Précisions</th></tr>\n");
        for u in &report.usage_assessments {
            let cls = status_css_class(u.verdict.status_kind());
            html.push_str(&format!(
                "<tr><td><strong>{}</strong><br><span class=\"muted\">{}</span></td><td><span class=\"badge {cls}\">{} {}</span></td><td>{}<br><span class=\"muted\">{}</span></td></tr>\n",
                escape_html(&u.title_fr),
                escape_html(&u.examples_fr),
                escape_html(u.verdict.symbol()),
                escape_html(u.verdict.label_fr()),
                escape_html(&u.explanation_fr),
                escape_html(&u.requires_internet_note_fr),
            ));
        }
        html.push_str("</table>\n</div>\n");
    }
}

fn add_kv_row(html: &mut String, key: &str, val: &str) {
    html.push_str(&format!(
        "<tr><th>{}</th><td>{}</td></tr>\n",
        escape_html(key),
        escape_html(val)
    ));
}

fn status_css_class(st: lame_scalpel_domain::InspectionStatus) -> &'static str {
    use lame_scalpel_domain::InspectionStatus::*;
    match st {
        Observed => "st-ok",
        ToVerify => "st-warn",
        ProblemObserved => "st-bad",
        Unavailable => "st-unk",
    }
}

/// Escapes HTML special characters strictly to block XSS from firmware/vendor strings.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Writes text atomically via a temporary sibling file where possible, with clear errors
/// if the USB stick or folder is read-only or full.
pub fn write_text_atomic(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("rapport");
    let tmp_path = parent.join(format!(".{file_name}.tmp"));

    if let Err(err) = std::fs::write(&tmp_path, content.as_bytes()) {
        return Err(format!(
            "Impossible d'écrire dans « {} » ({err}). Vérifiez que la clé USB n'est pas verrouillée ou pleine.",
            parent.display()
        ));
    }

    if let Err(_rename_err) = std::fs::rename(&tmp_path, path) {
        // Fallback overwrite if destination already exists on certain Windows filesystems
        let write_direct = std::fs::write(path, content.as_bytes());
        let _ = std::fs::remove_file(&tmp_path);
        write_direct.map_err(|e| format!("Échec d'enregistrement du fichier ({e})."))?;
    }

    Ok(())
}

/// Serializes an inspection report to pretty JSON.
pub fn serialize_report_json(report: &InspectionReport) -> Result<String, String> {
    serde_json::to_string_pretty(report).map_err(|e| format!("Erreur de sérialisation JSON : {e}"))
}

/// Safely imports a versioned inspection JSON report with size and schema validation.
pub fn import_report_json(path: &Path) -> Result<InspectionReport, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("Impossible d'ouvrir le fichier JSON ({e})."))?;
    if meta.len() > MAX_IMPORT_JSON_BYTES {
        return Err("Fichier trop volumineux (> 2 Mio) : import refusé par sécurité.".to_string());
    }

    let raw =
        std::fs::read_to_string(path).map_err(|e| format!("Lecture UTF-8 impossible ({e})."))?;
    let report: InspectionReport = serde_json::from_str(&raw)
        .map_err(|e| format!("Format JSON de rapport LAME Scalpel invalide ({e})."))?;

    if report.schema_version != REPORT_SCHEMA_VERSION {
        return Err(format!(
            "Version de schéma non prise en charge ({}) ; version attendue {}.",
            report.schema_version, REPORT_SCHEMA_VERSION
        ));
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lame_scalpel_domain::*;
    use lame_scalpel_knowledge_engine::{KnowledgeBase, evaluate_advice, evaluate_usages};

    fn build_sample_report(xss_payload: &str) -> InspectionReport {
        let kb = KnowledgeBase::load().unwrap();
        let snapshot = HardwareSnapshot {
            system: SystemOverview {
                manufacturer: Some("HP".to_string()),
                model: Some(xss_payload.to_string()),
                os_name: Some("Windows 10 Pro".to_string()),
                os_build: Some("19045".to_string()),
                os_build_number: Some(19045),
                os_architecture: Some("64 bits".to_string()),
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
                architecture: Some("x86_64".to_string()),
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
                usable_bytes: Some(12 * 1024 * 1024 * 1024),
                available_bytes: Some(6 * 1024 * 1024 * 1024),
                memory_load_percent: Some(50),
                total_slots_declared: Some(2),
                occupied_slots: Some(2),
                free_slots_declared: Some(0),
                max_capacity_firmware_bytes: None,
                slots: vec![],
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            disks: vec![PhysicalDiskInfo {
                device_number: Some(0),
                model: "WDC WD5000LPLX".to_string(),
                bus_type: Some("SATA".to_string()),
                kind: DiskKind::Hdd,
                size_bytes: Some(500_000_000_000),
                is_system_disk: true,
                smart: None,
                provenance: MeasurementProvenance::Measured,
                note: None,
            }],
            volumes: vec![],
            gpus: vec![],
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
                charge_percent: Some(90),
                state_label_fr: "Stable".to_string(),
                design_capacity_mwh: Some(48_000),
                full_charge_capacity_mwh: Some(27_000),
                cycle_count: Some(500),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            passive_diag: PassiveDiagnosticsSummary::default(),
            collected_at_local: "26/12/2026".to_string(),
            collection_duration_ms: 15,
            warnings: vec![],
        };

        let claims = VendorClaims {
            cpu_claim: "Core i7".to_string(),
            price_amount: Some(280),
            price_currency: Some(PriceCurrency::Usd),
            ..Default::default()
        };
        let comparisons = compare_vendor_claims(&snapshot, &claims);
        let advice = evaluate_advice(&kb, &snapshot, &comparisons, &[]);
        let usages = evaluate_usages(&kb, &snapshot);

        InspectionReport {
            schema_version: REPORT_SCHEMA_VERSION.to_string(),
            app_version: "0.2.0".to_string(),
            kb_version: kb.manifest.kb_version,
            generated_at_local: "26/12/2026 à 08:30:00".to_string(),
            portable_mode: true,
            machine_kind: MachineKind::Laptop,
            purchase_condition: PurchaseCondition::Used,
            label_optional: "Offre test".to_string(),
            price_display_optional: "280 USD".to_string(),
            snapshot,
            vendor_claims: claims,
            claim_comparisons: comparisons,
            recorded_tests: vec![],
            advice_cards: advice,
            usage_assessments: usages,
        }
    }

    #[test]
    fn html_report_escapes_xss_and_embeds_logo_without_scripts() {
        let mut rep = build_sample_report("<script>alert(1)</script>");
        rep.snapshot.disks[0].model = "<img src=x onerror=alert(2)>".to_string();
        let html = export_html_report(&rep);
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&lt;img src=x onerror=alert(2)&gt;"));
        assert!(html.contains("data:image/png;base64,"));
        assert!(html.contains("LAME Scalpel — vérifiez un PC avant de payer"));
        assert!(html.contains("On répare, on conseille, on simplifie"));
        assert!(html.contains("Relevé indicatif à un instant donné"));
    }

    #[test]
    fn json_roundtrip_and_strict_import_validation_work() {
        let rep = build_sample_report("HP ProBook 640 G4");
        let json = serialize_report_json(&rep).unwrap();

        let dir = std::env::temp_dir();
        let pid = std::process::id();
        let path = dir.join(format!("lame_scalpel_test_report_{pid}.json"));
        write_text_atomic(&path, &json).unwrap();
        let loaded = import_report_json(&path).unwrap();
        assert_eq!(loaded.schema_version, "1.0");
        assert_eq!(
            loaded.snapshot.system.model,
            Some("HP ProBook 640 G4".to_string())
        );
        let _ = std::fs::remove_file(&path);

        let bad_path = dir.join(format!("lame_scalpel_bad_report_{pid}.json"));
        write_text_atomic(&bad_path, "{bad json").unwrap();
        assert!(import_report_json(&bad_path).is_err());
        let _ = std::fs::remove_file(&bad_path);
    }

    #[test]
    fn multi_pc_comparison_keeps_factual_rows() {
        let r1 = build_sample_report("HP ProBook 640 G4");
        let mut r2 = build_sample_report("Dell Latitude 5490");
        r2.price_display_optional = "450000 CDF".to_string();
        let table = compare_reports(&[r1, r2], Some("usage-office"));
        assert_eq!(table.len(), 2);
        assert_eq!(table[0].price_display, "280 USD");
        assert_eq!(table[1].price_display, "450000 CDF");
    }
}
