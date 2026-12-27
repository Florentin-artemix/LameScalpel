//! Pure UI session state and formatting helpers (Lot 1 + Lot 2).
//!
//! Keeps deterministic state transitions decoupled from Win32 and Slint UI handles
//! so every critical behavior can be unit-tested offline.

use lame_scalpel_domain::{
    ClaimComparisonRow, ClaimedStorageType, HardwareSnapshot, MachineKind, MeasurementProvenance,
    PriceCurrency, PurchaseCondition, RecordedTestResult, TestOutcome, VendorClaims,
    compare_vendor_claims,
};
use lame_scalpel_knowledge_engine::{
    AdviceCard, KnowledgeBase, UpgradeOption, UpgradeSimulation, UsageAssessment, evaluate_advice,
    evaluate_usages, simulate_upgrade,
};
use lame_scalpel_reports::{
    InspectionReport, MultiPcComparisonEntry, REPORT_SCHEMA_VERSION, compare_reports,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidedStepId {
    ScreenColors = 0,
    Keyboard = 1,
    Pointer = 2,
    Audio = 3,
    Microphone = 4,
    Webcam = 5,
    UsbPorts = 6,
    PhysicalAndCharger = 7,
}

impl GuidedStepId {
    pub const ALL: [Self; 8] = [
        Self::ScreenColors,
        Self::Keyboard,
        Self::Pointer,
        Self::Audio,
        Self::Microphone,
        Self::Webcam,
        Self::UsbPorts,
        Self::PhysicalAndCharger,
    ];

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn id_str(self) -> &'static str {
        match self {
            Self::ScreenColors => "guided-screen",
            Self::Keyboard => "guided-keyboard",
            Self::Pointer => "guided-pointer",
            Self::Audio => "guided-audio",
            Self::Microphone => "guided-microphone",
            Self::Webcam => "guided-webcam",
            Self::UsbPorts => "guided-usb",
            Self::PhysicalAndCharger => "guided-physical-charger",
        }
    }

    pub fn title_fr(self) -> &'static str {
        match self {
            Self::ScreenColors => "1. Écran (couleurs unies)",
            Self::Keyboard => "2. Clavier (AZERTY / QWERTY)",
            Self::Pointer => "3. Pavé tactile & souris",
            Self::Audio => "4. Audio gauche / droite",
            Self::Microphone => "5. Microphone (avec accord)",
            Self::Webcam => "6. Webcam (aperçu RAM)",
            Self::UsbPorts => "7. Ports USB (2e clé)",
            Self::PhysicalAndCharger => "8. Châssis, ports & chargeur",
        }
    }

    pub fn category_fr(self) -> &'static str {
        match self {
            Self::ScreenColors => "Affichage",
            Self::Keyboard | Self::Pointer => "Saisie",
            Self::Audio | Self::Microphone | Self::Webcam => "Multimédia",
            Self::UsbPorts => "Connectique",
            Self::PhysicalAndCharger => "État physique & alimentation",
        }
    }
}

pub const ACTIVE_CPU_ID: &str = "active-cpu-bounded";
pub const ACTIVE_RAM_ID: &str = "active-ram-bounded";
pub const ACTIVE_STORAGE_ID: &str = "active-storage-read";

pub struct AppSessionState {
    pub app_version: String,
    pub portable_mode: bool,
    pub machine_kind: MachineKind,
    pub purchase_condition: PurchaseCondition,
    pub label_optional: String,
    pub snapshot: HardwareSnapshot,
    pub kb: KnowledgeBase,
    pub vendor_claims: VendorClaims,
    pub claim_comparisons: Vec<ClaimComparisonRow>,
    pub guided_results: Vec<RecordedTestResult>,
    pub active_results: Vec<RecordedTestResult>,
    pub advice_cards: Vec<AdviceCard>,
    pub usage_assessments: Vec<UsageAssessment>,
    pub selected_upgrade: UpgradeOption,
    pub upgrade_sim: UpgradeSimulation,
    pub imported_reports: Vec<InspectionReport>,
    pub focus_usage_id: Option<String>,
}

impl AppSessionState {
    pub fn new(
        app_version: String,
        portable_mode: bool,
        snapshot: HardwareSnapshot,
        kb: KnowledgeBase,
    ) -> Self {
        let machine_kind = if matches!(
            snapshot.battery.presence,
            lame_scalpel_domain::BatteryPresence::Present
        ) {
            MachineKind::Laptop
        } else {
            MachineKind::Unknown
        };

        let guided_results = default_guided_results(&snapshot);
        let active_results = default_active_results();
        let vendor_claims = VendorClaims::default();
        let claim_comparisons = compare_vendor_claims(&snapshot, &vendor_claims);
        let advice_cards = evaluate_advice(&kb, &snapshot, &claim_comparisons, &guided_results);
        let usage_assessments = evaluate_usages(&kb, &snapshot);
        let selected_upgrade = UpgradeOption::UpgradeHddToSsd;
        let upgrade_sim = simulate_upgrade(&snapshot, selected_upgrade);
        let focus_usage_id = kb.usages.first().map(|u| u.id.clone());

        Self {
            app_version,
            portable_mode,
            machine_kind,
            purchase_condition: PurchaseCondition::Used,
            label_optional: String::new(),
            snapshot,
            kb,
            vendor_claims,
            claim_comparisons,
            guided_results,
            active_results,
            advice_cards,
            usage_assessments,
            selected_upgrade,
            upgrade_sim,
            imported_reports: Vec::new(),
            focus_usage_id,
        }
    }

    pub fn update_snapshot(&mut self, snapshot: HardwareSnapshot) {
        self.snapshot = snapshot;
        for rec in &mut self.guided_results {
            let untouched = matches!(
                rec.outcome,
                TestOutcome::NotStarted | TestOutcome::UnavailableOrPermissionDenied
            );
            if !untouched {
                continue;
            }
            if rec.id == GuidedStepId::Microphone.id_str() {
                if self.snapshot.peripherals.audio_inputs.is_empty() {
                    rec.outcome = TestOutcome::UnavailableOrPermissionDenied;
                    rec.summary_fr =
                        "Aucun microphone détecté ou accès bloqué par Windows.".to_string();
                } else {
                    rec.outcome = TestOutcome::NotStarted;
                    rec.summary_fr = "Pas encore exécuté.".to_string();
                }
            } else if rec.id == GuidedStepId::Webcam.id_str() {
                if self.snapshot.peripherals.cameras.is_empty() {
                    rec.outcome = TestOutcome::UnavailableOrPermissionDenied;
                    rec.summary_fr = "Aucune caméra intégrée/USB détectée par Windows.".to_string();
                } else {
                    rec.outcome = TestOutcome::NotStarted;
                    rec.summary_fr = "Pas encore exécuté.".to_string();
                }
            }
        }
        self.recompute_derived();
    }

    pub fn update_vendor_claims(&mut self, claims: VendorClaims) {
        self.vendor_claims = claims;
        self.recompute_derived();
    }

    pub fn record_guided_outcome(
        &mut self,
        step: GuidedStepId,
        outcome: TestOutcome,
        provenance: MeasurementProvenance,
        summary_fr: impl Into<String>,
        evidence_fr: impl Into<String>,
        timestamp_local: impl Into<String>,
    ) {
        if let Some(rec) = self
            .guided_results
            .iter_mut()
            .find(|r| r.id == step.id_str())
        {
            rec.outcome = outcome;
            rec.provenance = provenance;
            rec.summary_fr = summary_fr.into();
            rec.evidence_fr = evidence_fr.into();
            rec.timestamp_local = timestamp_local.into();
        }
        self.recompute_derived();
    }

    pub fn record_active_outcome(
        &mut self,
        test_id: &str,
        outcome: TestOutcome,
        provenance: MeasurementProvenance,
        summary_fr: impl Into<String>,
        evidence_fr: impl Into<String>,
        timestamp_local: impl Into<String>,
    ) {
        if let Some(rec) = self.active_results.iter_mut().find(|r| r.id == test_id) {
            rec.outcome = outcome;
            rec.provenance = provenance;
            rec.summary_fr = summary_fr.into();
            rec.evidence_fr = evidence_fr.into();
            rec.timestamp_local = timestamp_local.into();
        }
        self.recompute_derived();
    }

    pub fn set_upgrade_option(&mut self, option: UpgradeOption) {
        self.selected_upgrade = option;
        self.upgrade_sim = simulate_upgrade(&self.snapshot, option);
    }

    /// Clears user session inputs, recorded test states, and imported reports (without touching disk).
    pub fn reset_session_data(&mut self) {
        self.label_optional.clear();
        self.vendor_claims = VendorClaims::default();
        self.guided_results = default_guided_results(&self.snapshot);
        self.active_results = default_active_results();
        self.imported_reports.clear();
        self.recompute_derived();
    }

    pub fn recompute_derived(&mut self) {
        self.claim_comparisons = compare_vendor_claims(&self.snapshot, &self.vendor_claims);
        let mut all_tests = self.guided_results.clone();
        all_tests.extend(self.active_results.clone());
        self.advice_cards = evaluate_advice(
            &self.kb,
            &self.snapshot,
            &self.claim_comparisons,
            &all_tests,
        );
        self.usage_assessments = evaluate_usages(&self.kb, &self.snapshot);
        self.upgrade_sim = simulate_upgrade(&self.snapshot, self.selected_upgrade);
    }

    pub fn all_recorded_tests(&self) -> Vec<RecordedTestResult> {
        let mut combined = self.guided_results.clone();
        combined.extend(self.active_results.clone());
        combined
    }

    pub fn build_report(&self) -> InspectionReport {
        let price_display_optional = match (
            self.vendor_claims.price_amount,
            self.vendor_claims.price_currency,
        ) {
            (Some(amt), Some(cur)) => format!("{amt} {}", cur.label()),
            (Some(amt), None) => amt.to_string(),
            _ => String::new(),
        };

        InspectionReport {
            schema_version: REPORT_SCHEMA_VERSION.to_string(),
            app_version: self.app_version.clone(),
            kb_version: self.kb.manifest.kb_version.clone(),
            generated_at_local: self.snapshot.collected_at_local.clone(),
            portable_mode: self.portable_mode,
            machine_kind: self.machine_kind,
            purchase_condition: self.purchase_condition,
            label_optional: self.label_optional.clone(),
            price_display_optional,
            snapshot: self.snapshot.clone(),
            vendor_claims: self.vendor_claims.clone(),
            claim_comparisons: self.claim_comparisons.clone(),
            recorded_tests: self.all_recorded_tests(),
            advice_cards: self.advice_cards.clone(),
            usage_assessments: self.usage_assessments.clone(),
        }
    }

    pub fn multi_pc_comparison(&self) -> Vec<MultiPcComparisonEntry> {
        let mut reports = Vec::with_capacity(1 + self.imported_reports.len());
        reports.push(self.build_report());
        reports.extend(self.imported_reports.iter().cloned());
        compare_reports(&reports, self.focus_usage_id.as_deref())
    }
}

fn default_guided_results(snapshot: &HardwareSnapshot) -> Vec<RecordedTestResult> {
    GuidedStepId::ALL
        .iter()
        .map(|step| {
            let mut outcome = TestOutcome::NotStarted;
            let mut summary = "Pas encore exécuté.".to_string();

            if matches!(step, GuidedStepId::Microphone)
                && snapshot.peripherals.audio_inputs.is_empty()
            {
                outcome = TestOutcome::UnavailableOrPermissionDenied;
                summary = "Aucun microphone détecté ou accès bloqué par Windows.".to_string();
            } else if matches!(step, GuidedStepId::Webcam)
                && snapshot.peripherals.cameras.is_empty()
            {
                outcome = TestOutcome::UnavailableOrPermissionDenied;
                summary = "Aucune caméra intégrée/USB détectée par Windows.".to_string();
            }

            RecordedTestResult {
                id: step.id_str().to_string(),
                title_fr: step.title_fr().to_string(),
                category_fr: step.category_fr().to_string(),
                is_active: false,
                outcome,
                provenance: MeasurementProvenance::ManualConfirmation,
                summary_fr: summary,
                evidence_fr: String::new(),
                timestamp_local: String::new(),
            }
        })
        .collect()
}

fn default_active_results() -> Vec<RecordedTestResult> {
    vec![
        RecordedTestResult {
            id: ACTIVE_CPU_ID.to_string(),
            title_fr: "Calcul processeur borné (<= 10 s)".to_string(),
            category_fr: "Test actif borné".to_string(),
            is_active: true,
            outcome: TestOutcome::NotStarted,
            provenance: MeasurementProvenance::Measured,
            summary_fr: "Test non lancé (annulable à tout moment).".to_string(),
            evidence_fr: String::new(),
            timestamp_local: String::new(),
        },
        RecordedTestResult {
            id: ACTIVE_RAM_ID.to_string(),
            title_fr: "Mémoire vive bornée (<= 128 Mio)".to_string(),
            category_fr: "Test actif borné".to_string(),
            is_active: true,
            outcome: TestOutcome::NotStarted,
            provenance: MeasurementProvenance::Measured,
            summary_fr: "Vérifie une plage libre <= 128 Mio sans toucher au reste.".to_string(),
            evidence_fr: String::new(),
            timestamp_local: String::new(),
        },
        RecordedTestResult {
            id: ACTIVE_STORAGE_ID.to_string(),
            title_fr: "Lecture disque temporaire (<= 32 Mio)".to_string(),
            category_fr: "Test actif borné".to_string(),
            is_active: true,
            outcome: TestOutcome::NotStarted,
            provenance: MeasurementProvenance::Measured,
            summary_fr: "Contrôle non destructif en dossier temporaire utilisateur.".to_string(),
            evidence_fr: String::new(),
            timestamp_local: String::new(),
        },
    ]
}

pub fn parse_claimed_storage_type(index: i32) -> Option<ClaimedStorageType> {
    Some(match index {
        1 => ClaimedStorageType::Ssd,
        2 => ClaimedStorageType::SsdNvme,
        3 => ClaimedStorageType::Hdd,
        _ => ClaimedStorageType::Unspecified,
    })
}

pub fn parse_price_currency(index: i32) -> Option<PriceCurrency> {
    match index {
        1 => Some(PriceCurrency::Usd),
        2 => Some(PriceCurrency::Cdf),
        _ => None,
    }
}

pub fn parse_optional_u32(raw: &str) -> Option<u32> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<u32>().ok()
}

pub fn parse_optional_u64(raw: &str) -> Option<u64> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lame_scalpel_domain::{
        BatteryInfo, BatteryPresence, CpuInfo, DiskKind, DisplayInfo, FirmwareMode, GpuAdapterInfo,
        MemoryInfo, PassiveDiagnosticsSummary, PeripheralsSummary, PhysicalDiskInfo,
        SystemOverview,
    };

    fn sample_snapshot() -> HardwareSnapshot {
        HardwareSnapshot {
            system: SystemOverview {
                manufacturer: Some("HP".to_string()),
                model: Some("ProBook 640 G4".to_string()),
                os_name: Some("Windows 10 Pro".to_string()),
                os_build: Some("19045.6466".to_string()),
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
                model_name: Some("Intel(R) Core(TM) i5-8250U".to_string()),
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
                model: "WD Blue".to_string(),
                bus_type: Some("SATA".to_string()),
                kind: DiskKind::Hdd,
                size_bytes: Some(500_000_000_000),
                is_system_disk: true,
                smart: None,
                provenance: MeasurementProvenance::Measured,
                note: None,
            }],
            volumes: vec![],
            gpus: vec![GpuAdapterInfo {
                name: "Intel UHD 620".to_string(),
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
                full_charge_capacity_mwh: Some(27_000),
                cycle_count: Some(757),
                provenance: MeasurementProvenance::Measured,
                notes: vec![],
            },
            passive_diag: PassiveDiagnosticsSummary::default(),
            collected_at_local: "26/12/2026 à 10:00:00".to_string(),
            collection_duration_ms: 42,
            warnings: vec![],
        }
    }

    #[test]
    fn guided_test_updates_advice_and_resets_cleanly() {
        let kb = KnowledgeBase::load().unwrap();
        let mut state = AppSessionState::new("0.2.0".to_string(), true, sample_snapshot(), kb);

        state.record_guided_outcome(
            GuidedStepId::Keyboard,
            TestOutcome::ProblemObserved,
            MeasurementProvenance::ManualConfirmation,
            "Touche Espace ne répond pas.",
            "Constaté au clavier",
            "10:01:00",
        );

        assert!(
            state
                .advice_cards
                .iter()
                .any(|c| c.id == "test-issue-guided-keyboard")
        );

        state.update_vendor_claims(VendorClaims {
            storage_type: Some(ClaimedStorageType::Ssd),
            ..Default::default()
        });
        assert!(!state.claim_comparisons.is_empty());

        let rep = state.build_report();
        assert_eq!(rep.schema_version, REPORT_SCHEMA_VERSION);
        assert!(rep.portable_mode);

        state.reset_session_data();
        assert!(state.claim_comparisons.is_empty());
        assert_eq!(
            state
                .guided_results
                .iter()
                .find(|t| t.id == GuidedStepId::Keyboard.id_str())
                .unwrap()
                .outcome,
            TestOutcome::NotStarted
        );
    }
}
