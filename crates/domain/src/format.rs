//! Pure formatting and safety calculation helpers for hardware values.

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const GB: f64 = 1_000_000_000.0;
const MIB: f64 = 1024.0 * 1024.0;

/// Formats a floating-point number with French decimal comma and fixed precision.
pub fn format_decimal_fr(value: f64, decimals: usize) -> String {
    let formatted = format!("{value:.decimals$}");
    formatted.replace('.', ",")
}

/// Formats byte counts explicitly in both decimal (Go) and binary (Gio) units so
/// users understand why a "500 Go" disk shows ~465,8 Gio in Windows.
pub fn format_capacity_dual(bytes: u64) -> String {
    if bytes == 0 {
        return "0 octets".to_string();
    }
    let gib = bytes as f64 / GIB;
    let gb = bytes as f64 / GB;
    if gib >= 1.0 {
        format!(
            "{} Go ({} Gio)",
            format_decimal_fr(gb, 1),
            format_decimal_fr(gib, 1)
        )
    } else {
        let mib = bytes as f64 / MIB;
        format!("{} Mio", format_decimal_fr(mib, 0))
    }
}

/// Formats MHz cleanly as GHz and MHz in French.
pub fn format_mhz(mhz: u32) -> String {
    if mhz >= 1000 {
        let ghz = mhz as f64 / 1000.0;
        format!("{} GHz ({} MHz)", format_decimal_fr(ghz, 2), mhz)
    } else {
        format!("{mhz} MHz")
    }
}

pub fn format_machine_name(
    manufacturer: Option<&str>,
    model: Option<&str>,
    separator: &str,
    fallback: &str,
) -> String {
    match (manufacturer, model) {
        (Some(m), Some(p)) => {
            let m_trim = m.trim();
            let p_trim = p.trim();
            if m_trim.is_empty() {
                p_trim.to_string()
            } else if p_trim.is_empty() {
                m_trim.to_string()
            } else if p_trim.len() >= m_trim.len()
                && p_trim
                    .get(..m_trim.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(m_trim))
                && p_trim[m_trim.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || c == '-' || c == '_')
            {
                p_trim.to_string()
            } else {
                format!("{m_trim}{separator}{p_trim}")
            }
        }
        (None, Some(p)) => p.trim().to_string(),
        (Some(m), None) => m.trim().to_string(),
        (None, None) => fallback.to_string(),
    }
}

/// Safely computes full-charge capacity as a percentage of design capacity.
///
/// Returns `None` if inputs are missing, zero, or physically incoherent
/// (e.g. reported full capacity > 150% of design capacity due to firmware quirk).
pub fn compute_battery_capacity_percent(
    design_capacity_mwh: Option<u64>,
    full_charge_capacity_mwh: Option<u64>,
) -> Option<u8> {
    let design = design_capacity_mwh?;
    let full = full_charge_capacity_mwh?;
    if design == 0 || full == 0 {
        return None;
    }
    let pct = (full as f64 / design as f64) * 100.0;
    if !pct.is_finite() || pct > 150.0 {
        return None;
    }
    Some(pct.round().clamp(0.0, 100.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_capacity_dual_covers_gb_gib_mib_and_zero() {
        assert_eq!(
            format_capacity_dual(500_107_862_016),
            "500,1 Go (465,8 Gio)"
        );
        assert_eq!(format_capacity_dual(0), "0 octets");
        assert_eq!(format_capacity_dual(512 * 1024 * 1024), "512 Mio");
    }

    #[test]
    fn battery_capacity_percent_handles_valid_and_invalid_inputs() {
        assert_eq!(
            compute_battery_capacity_percent(Some(48_000), Some(19_200)),
            Some(40)
        );
        assert_eq!(
            compute_battery_capacity_percent(Some(0), Some(19_200)),
            None
        );
        assert_eq!(
            compute_battery_capacity_percent(Some(48_000), Some(0)),
            None
        );
        assert_eq!(compute_battery_capacity_percent(None, Some(19_200)), None);
        assert_eq!(
            compute_battery_capacity_percent(Some(40_000), Some(80_000)),
            None
        );
        assert_eq!(
            compute_battery_capacity_percent(Some(48_000), Some(49_500)),
            Some(100)
        );
    }

    #[test]
    fn format_machine_name_deduplicates_manufacturer_prefix() {
        assert_eq!(
            format_machine_name(Some("HP"), Some("HP ProBook 640 G4"), " — ", "N/A"),
            "HP ProBook 640 G4"
        );
        assert_eq!(
            format_machine_name(Some("Dell"), Some("Latitude 5420"), " ", "N/A"),
            "Dell Latitude 5420"
        );
        assert_eq!(format_machine_name(None, None, " ", "N/A"), "N/A");
    }
}
