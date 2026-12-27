//! Read-only primary display resolution, refresh rate, and Windows scaling collector.

use std::ptr::null;

use lame_scalpel_domain::{DisplayInfo, MeasurementProvenance};
use windows_sys::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW,
    EnumDisplaySettingsW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

use crate::win_helpers::from_wide_slice;

/// Collects primary display resolution, refresh rate, DPI scaling, and active display count.
pub fn collect_display_info() -> DisplayInfo {
    let mut dev_mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };

    let ok = unsafe { EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut dev_mode) };
    let (width_px, height_px, refresh_hz) = if ok != 0 {
        (
            (dev_mode.dmPelsWidth > 0).then_some(dev_mode.dmPelsWidth),
            (dev_mode.dmPelsHeight > 0).then_some(dev_mode.dmPelsHeight),
            (dev_mode.dmDisplayFrequency > 0).then_some(dev_mode.dmDisplayFrequency),
        )
    } else {
        (None, None, None)
    };

    let raw_dpi = unsafe { GetDpiForSystem() };
    let (dpi, scale_percent) = if raw_dpi >= 96 {
        (Some(raw_dpi), Some(((raw_dpi * 100) + 48) / 96))
    } else {
        (None, None)
    };

    let mut monitor_count = 0u32;
    let mut adapter_name = None;
    let mut idx = 0u32;
    loop {
        let mut dd = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let has = unsafe { EnumDisplayDevicesW(null(), idx, &mut dd, 0) };
        if has == 0 {
            break;
        }
        if (dd.StateFlags & DISPLAY_DEVICE_ACTIVE) != 0 {
            monitor_count += 1;
            if adapter_name.is_none() {
                let s = from_wide_slice(&dd.DeviceString);
                if !s.is_empty() {
                    adapter_name = Some(s);
                }
            }
        }
        idx += 1;
    }

    DisplayInfo {
        adapter_name,
        width_px,
        height_px,
        refresh_hz,
        dpi,
        scale_percent,
        monitor_count: monitor_count.max(u32::from(width_px.is_some())),
        provenance: if width_px.is_some() {
            MeasurementProvenance::Measured
        } else {
            MeasurementProvenance::Unavailable
        },
    }
}
