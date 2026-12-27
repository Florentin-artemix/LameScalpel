//! Core domain types representing hardware readings, tests, vendor claims,
//! usage assessments, and reports (without personal data or serials).

use serde::{Deserialize, Serialize};

/// Distinguishes how a piece of hardware information was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeasurementProvenance {
    /// Directly observed from a live Windows hardware/system API.
    Measured,
    /// Declared by firmware (SMBIOS/ACPI/Registry) or OS metadata.
    FirmwareDeclared,
    /// Confirmed manually by the user during guided inspection.
    ManualConfirmation,
    /// Conditional estimation (never presented as a raw measurement).
    ConditionalEstimate,
    /// Not accessible, blocked by permissions, or absent on this machine.
    Unavailable,
}

impl MeasurementProvenance {
    /// Returns a concise French label suitable for non-technical users.
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Measured => "Mesuré via Windows",
            Self::FirmwareDeclared => "Déclaré par le matériel / système",
            Self::ManualConfirmation => "Confirmé manuellement",
            Self::ConditionalEstimate => "Estimation conditionnelle",
            Self::Unavailable => "Information indisponible",
        }
    }
}

/// Honest status used throughout LAME Scalpel (never color-only: symbol + text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InspectionStatus {
    /// Reading or test succeeded under observed conditions.
    Observed,
    /// Partial data, ambiguous vendor claim, or item needing verification.
    ToVerify,
    /// An anomaly, wear warning, or mismatch was observed.
    ProblemObserved,
    /// Data unavailable, absent prerequisite, or not tested yet.
    Unavailable,
}

impl InspectionStatus {
    /// Symbol paired with text for accessibility and color-independent clarity.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Observed => "✓",
            Self::ToVerify => "⚠",
            Self::ProblemObserved => "✕",
            Self::Unavailable => "—",
        }
    }

    /// Plain-French status label.
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Observed => "Relevé obtenu",
            Self::ToVerify => "À vérifier",
            Self::ProblemObserved => "Problème observé",
            Self::Unavailable => "Indisponible",
        }
    }
}

/// Machine form factor selected or detected in context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MachineKind {
    Laptop,
    Desktop,
    Unknown,
}

impl MachineKind {
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Laptop => "PC portable",
            Self::Desktop => "PC de bureau",
            Self::Unknown => "Type non précisé",
        }
    }
}

/// Purchase condition context (covers both new and used PCs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PurchaseCondition {
    Used,
    New,
    ExistingOwnPc,
}

impl PurchaseCondition {
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Used => "Achat d'occasion",
            Self::New => "Achat neuf",
            Self::ExistingOwnPc => "Mon PC actuel",
        }
    }
}

/// Firmware mode detected via Windows GetFirmwareType.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirmwareMode {
    Uefi,
    LegacyBios,
    Unknown,
}

impl FirmwareMode {
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Uefi => "UEFI",
            Self::LegacyBios => "BIOS hérité (Legacy)",
            Self::Unknown => "Inconnu",
        }
    }
}

/// Dated OS support summary (without claiming ESU eligibility).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsSupportSummary {
    pub status_label_fr: String,
    pub needs_attention: bool,
    pub explanation_fr: String,
}

/// Basic system and OS identification (read-only, no personal data or serials).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SystemOverview {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_build: Option<String>,
    pub os_build_number: Option<u32>,
    pub os_architecture: Option<String>,
    pub firmware_mode: Option<FirmwareMode>,
    pub secure_boot_enabled: Option<bool>,
    pub tpm_present: Option<bool>,
    pub tpm_version: Option<String>,
    pub is_virtual_machine_hint: Option<bool>,
    pub os_support: Option<OsSupportSummary>,
}

/// Processor inventory details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuInfo {
    pub model_name: Option<String>,
    pub vendor: Option<String>,
    pub family_generation: Option<String>,
    pub generation_number: Option<u32>,
    pub architecture: Option<String>,
    pub physical_cores: Option<u32>,
    pub logical_processors: Option<u32>,
    pub nominal_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub current_mhz: Option<u32>,
    pub virtualization_supported: Option<bool>,
    pub provenance: MeasurementProvenance,
    pub notes: Vec<String>,
}

/// Individual physical memory slot parsed from SMBIOS Type 17 (no serials).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySlotInfo {
    pub locator: String,
    pub populated: bool,
    pub size_bytes: Option<u64>,
    pub memory_type: Option<String>,
    pub form_factor: Option<String>,
    pub configured_speed_mts: Option<u32>,
    pub is_soldered_hint: bool,
}

/// Memory inventory details separating installed firmware value from OS-usable RAM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub installed_bytes: Option<u64>,
    pub usable_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub memory_load_percent: Option<u32>,
    pub total_slots_declared: Option<u32>,
    pub occupied_slots: Option<u32>,
    pub free_slots_declared: Option<u32>,
    pub max_capacity_firmware_bytes: Option<u64>,
    pub slots: Vec<MemorySlotInfo>,
    pub provenance: MeasurementProvenance,
    pub notes: Vec<String>,
}

/// Physical storage classification without confusing M.2 form factor with NVMe protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiskKind {
    SsdNvme,
    SsdSata,
    SsdOtherBus,
    Hdd,
    Emmc,
    Virtual,
    Removable,
    Unknown,
}

impl DiskKind {
    /// Human-readable French classification.
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::SsdNvme => "SSD NVMe",
            Self::SsdSata => "SSD SATA",
            Self::SsdOtherBus => "SSD",
            Self::Hdd => "Disque dur mécanique (HDD)",
            Self::Emmc => "Mémoire eMMC",
            Self::Virtual => "Disque virtuel",
            Self::Removable => "Support amovible",
            Self::Unknown => "Type non déterminé",
        }
    }

    pub fn is_ssd(self) -> bool {
        matches!(self, Self::SsdNvme | Self::SsdSata | Self::SsdOtherBus)
    }
}

/// Read-only SMART / storage reliability indicators (never defaulted to healthy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSmartInfo {
    pub predict_failure: Option<bool>,
    pub temperature_celsius: Option<i16>,
    pub warning_temperature_celsius: Option<i16>,
    pub status_label_fr: String,
    pub detail_note_fr: String,
    pub provenance: MeasurementProvenance,
}

/// Physical disk entry (distinct from logical partitions/volumes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalDiskInfo {
    pub device_number: Option<u32>,
    pub model: String,
    pub bus_type: Option<String>,
    pub kind: DiskKind,
    pub size_bytes: Option<u64>,
    pub is_system_disk: bool,
    pub smart: Option<StorageSmartInfo>,
    pub provenance: MeasurementProvenance,
    pub note: Option<String>,
}

/// Logical mounted volume summary (no private folder listing or volume serials).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalVolumeInfo {
    pub drive_letter: String,
    pub filesystem: Option<String>,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub is_system_volume: bool,
    pub physical_disk_number: Option<u32>,
}

/// GPU adapter entry distinguishing dedicated VRAM from shared system memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub vendor: Option<String>,
    pub is_integrated_hint: Option<bool>,
    pub dedicated_vram_bytes: Option<u64>,
    pub shared_system_bytes: Option<u64>,
    pub driver_version: Option<String>,
    pub provenance: MeasurementProvenance,
}

/// Primary/active display parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub adapter_name: Option<String>,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub refresh_hz: Option<u32>,
    pub dpi: Option<u32>,
    pub scale_percent: Option<u32>,
    pub monitor_count: u32,
    pub provenance: MeasurementProvenance,
}

/// Presence and PnP health of peripherals (never exporting MAC, SSID, or serials).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PeripheralsSummary {
    pub network_adapters: Vec<String>,
    pub wifi_present: Option<bool>,
    pub ethernet_present: Option<bool>,
    pub bluetooth_adapters: Vec<String>,
    pub audio_outputs: Vec<String>,
    pub audio_inputs: Vec<String>,
    pub cameras: Vec<String>,
    pub usb_controllers_count: u32,
    pub pnp_error_devices: Vec<String>,
}

/// Presence of an internal battery on the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatteryPresence {
    Present,
    Absent,
    Indeterminate,
}

/// Battery capacity and power state (wear is never confused with current charge).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub presence: BatteryPresence,
    pub device_name: Option<String>,
    pub ac_connected: Option<bool>,
    pub charge_percent: Option<u8>,
    pub state_label_fr: String,
    pub design_capacity_mwh: Option<u64>,
    pub full_charge_capacity_mwh: Option<u64>,
    pub cycle_count: Option<u32>,
    pub provenance: MeasurementProvenance,
    pub notes: Vec<String>,
}

/// Passive read-only Windows Event Log & thermal summary (Lot 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PassiveDiagnosticsSummary {
    pub whea_events_30d: Option<u32>,
    pub kernel_power_unexpected_30d: Option<u32>,
    pub disk_errors_30d: Option<u32>,
    pub event_log_note_fr: String,
    pub thermal_zone_celsius: Option<i16>,
    pub thermal_note_fr: String,
    pub windows11_eligible_estimate: Option<bool>,
    pub windows11_notes_fr: Vec<String>,
}

/// Complete read-only hardware snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub system: SystemOverview,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<PhysicalDiskInfo>,
    pub volumes: Vec<LogicalVolumeInfo>,
    pub gpus: Vec<GpuAdapterInfo>,
    pub display: DisplayInfo,
    pub peripherals: PeripheralsSummary,
    pub battery: BatteryInfo,
    pub passive_diag: PassiveDiagnosticsSummary,
    pub collected_at_local: String,
    pub collection_duration_ms: u64,
    pub warnings: Vec<String>,
}

/// Optional price currency (no automatic conversion invented).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriceCurrency {
    Usd,
    Cdf,
}

impl PriceCurrency {
    pub fn label(self) -> &'static str {
        match self {
            Self::Usd => "USD ($)",
            Self::Cdf => "CDF (FC)",
        }
    }
}

/// Expected storage type claimed by the seller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaimedStorageType {
    Unspecified,
    Ssd,
    SsdNvme,
    Hdd,
}

impl ClaimedStorageType {
    pub fn label_fr(self) -> &'static str {
        match self {
            Self::Unspecified => "Non précisé",
            Self::Ssd => "SSD",
            Self::SsdNvme => "SSD NVMe",
            Self::Hdd => "Disque dur (HDD)",
        }
    }
}

/// Structured optional seller advertisement claims entered by the buyer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VendorClaims {
    pub machine_label: String,
    pub cpu_claim: String,
    pub ram_gb: Option<u32>,
    pub storage_gb: Option<u32>,
    pub storage_type: Option<ClaimedStorageType>,
    pub gpu_claim: String,
    pub screen_claim: String,
    pub battery_claimed_new: Option<bool>,
    pub battery_hours_claimed: Option<u32>,
    pub price_amount: Option<u64>,
    pub price_currency: Option<PriceCurrency>,
}

/// Standardized outcome for guided and advanced tests (never fakes success).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestOutcome {
    NotStarted,
    PassedInConditions,
    ProblemObserved,
    Indeterminate,
    SkippedByUser,
    NotApplicable,
    UnavailableOrPermissionDenied,
    Interrupted,
}

impl TestOutcome {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::PassedInConditions => "✓",
            Self::ProblemObserved => "✕",
            Self::Indeterminate => "⚠",
            Self::NotStarted
            | Self::SkippedByUser
            | Self::NotApplicable
            | Self::UnavailableOrPermissionDenied
            | Self::Interrupted => "—",
        }
    }

    pub fn label_fr(self) -> &'static str {
        match self {
            Self::NotStarted => "Non commencé",
            Self::PassedInConditions => "Réussi (conditions du test)",
            Self::ProblemObserved => "Problème observé",
            Self::Indeterminate => "À vérifier / indéterminé",
            Self::SkippedByUser => "Passé par l'utilisateur",
            Self::NotApplicable => "Non applicable",
            Self::UnavailableOrPermissionDenied => "Indisponible / permission",
            Self::Interrupted => "Interrompu",
        }
    }

    pub fn status_kind(self) -> InspectionStatus {
        match self {
            Self::PassedInConditions => InspectionStatus::Observed,
            Self::ProblemObserved => InspectionStatus::ProblemObserved,
            Self::Indeterminate => InspectionStatus::ToVerify,
            _ => InspectionStatus::Unavailable,
        }
    }
}

/// Traceable guided/advanced test execution record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedTestResult {
    pub id: String,
    pub title_fr: String,
    pub category_fr: String,
    pub is_active: bool,
    pub outcome: TestOutcome,
    pub provenance: MeasurementProvenance,
    pub summary_fr: String,
    pub evidence_fr: String,
    pub timestamp_local: String,
}
