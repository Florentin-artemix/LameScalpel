//! Pure domain model and business rules for LAME Scalpel.
//!
//! This crate intentionally has no Windows or UI dependencies so that all
//! formatting, vendor claim normalization, capacity safety checks, and status
//! distinctions remain strictly deterministic and testable.

pub mod compare;
pub mod format;
pub mod summary;
pub mod types;

pub use compare::{ClaimComparisonRow, ClaimMatchStatus, compare_vendor_claims};
pub use format::{
    compute_battery_capacity_percent, format_capacity_dual, format_decimal_fr, format_machine_name,
    format_mhz,
};
pub use summary::{
    ComponentCardSummary, summarize_battery, summarize_cpu, summarize_disks, summarize_display,
    summarize_gpu, summarize_memory, summarize_peripherals, summarize_system,
};
pub use types::*;
