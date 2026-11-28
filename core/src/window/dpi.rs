//! DPI awareness and scaling utilities
//!
//! Provides per-monitor DPI awareness V2 initialization and
//! DPI-related helper functions.

use windows::{
    Win32::{
        Foundation::HWND,
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetProcessDpiAwarenessContext,
        },
    },
    core::Result,
};

/// Initialize per-monitor DPI awareness V2
/// 
/// Must be called before creating any windows.
pub fn init_per_monitor_dpi_awareness_v2() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    Ok(())
}

/// Get DPI for a specific window
pub fn get_dpi_for_window(hwnd: HWND) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(1)
}

/// Convert pixels to DIPs (device-independent pixels)
pub fn pixels_to_dips(pixels: u32, dpi: u32) -> f32 {
    pixels as f32 * 96.0 / dpi.max(1) as f32
}

/// Convert DIPs to pixels
pub fn dips_to_pixels(dips: f32, dpi: u32) -> u32 {
    (dips * dpi.max(1) as f32 / 96.0).ceil() as u32
}

/// Get the DPI scale factor (1.0 = 96 DPI)
pub fn dpi_scale_factor(dpi: u32) -> f32 {
    dpi.max(1) as f32 / 96.0
}

/// Get the inverse DPI scale factor
pub fn inverse_dpi_scale_factor(dpi: u32) -> f32 {
    96.0 / dpi.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_to_dips_at_96_dpi() {
        assert_eq!(pixels_to_dips(96, 96), 96.0);
        assert_eq!(pixels_to_dips(192, 96), 192.0);
    }

    #[test]
    fn pixels_to_dips_at_144_dpi() {
        assert_eq!(pixels_to_dips(144, 144), 96.0);
        assert_eq!(pixels_to_dips(288, 144), 192.0);
    }

    #[test]
    fn dips_to_pixels_at_96_dpi() {
        assert_eq!(dips_to_pixels(96.0, 96), 96);
        assert_eq!(dips_to_pixels(192.0, 96), 192);
    }

    #[test]
    fn dips_to_pixels_at_144_dpi() {
        assert_eq!(dips_to_pixels(96.0, 144), 144);
        assert_eq!(dips_to_pixels(192.0, 144), 288);
    }

    #[test]
    fn dpi_scale_factor_96() {
        assert_eq!(dpi_scale_factor(96), 1.0);
    }

    #[test]
    fn dpi_scale_factor_144() {
        assert_eq!(dpi_scale_factor(144), 1.5);
    }

    #[test]
    fn inverse_dpi_scale_factor_96() {
        assert_eq!(inverse_dpi_scale_factor(96), 1.0);
    }

    #[test]
    fn inverse_dpi_scale_factor_144() {
        assert_eq!(inverse_dpi_scale_factor(144), 2.0 / 3.0);
    }
}