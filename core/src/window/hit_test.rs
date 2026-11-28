//! Hit testing for custom window frame
//!
//! Provides hit testing logic for:
//! - Close button (quarter circle in top-right)
//! - Resize borders
//! - Title bar / caption area
//! - Client area

use crate::renderer::{CLOSE_BUTTON_RADIUS_DIP, IMAGE_MARGIN_DIP};
use crate::window::win32::AppWindow;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        UI::WindowsAndMessaging::{
            GetClientRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT,
            HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed,
        },
        Graphics::Gdi::ScreenToClient,
    },
    core::Result,
};

/// Resize border thickness in DIPs
pub const RESIZE_BORDER_DIP: f32 = 8.0;

/// Perform hit testing for custom window frame
/// 
/// Returns the hit test code (HTCLIENT, HTCAPTION, HTTOPLEFT, etc.)
/// or None to use default handling.
pub fn hit_test(hwnd: HWND, state: &AppWindow, lparam: LPARAM) -> Option<u32> {
    let mut point = POINT {
        x: (lparam.0 as u16 as i16) as i32,
        y: ((lparam.0 >> 16) as u16 as i16) as i32,
    };
    if !unsafe { ScreenToClient(hwnd, &mut point) }.as_bool() {
        return None;
    }
    let (width, height) = client_size(hwnd).ok()?;
    let dpi_scale = state.dpi.max(1) as f32 / 96.0;
    let x_dip = point.x as f32 / dpi_scale;
    let y_dip = point.y as f32 / dpi_scale;
    let width_dip = width as f32 / dpi_scale;

    // Check close button first (top-right quarter circle)
    if close_button_contains_dip(x_dip, y_dip, width_dip) {
        return Some(HTCLIENT);
    }

    // Check resize borders (only when not maximized)
    if !unsafe { IsZoomed(hwnd) }.as_bool() {
        let border = (RESIZE_BORDER_DIP * dpi_scale).ceil() as i32;
        let left = point.x < border;
        let right = point.x >= width as i32 - border;
        let top = point.y < border;
        let bottom = point.y >= height as i32 - border;
        let edge = match (left, right, top, bottom) {
            (true, _, true, _) => Some(HTTOPLEFT),
            (_, true, true, _) => Some(HTTOPRIGHT),
            (true, _, _, true) => Some(HTBOTTOMLEFT),
            (_, true, _, true) => Some(HTBOTTOMRIGHT),
            (true, _, _, _) => Some(HTLEFT),
            (_, true, _, _) => Some(HTRIGHT),
            (_, _, true, _) => Some(HTTOP),
            (_, _, _, true) => Some(HTBOTTOM),
            _ => None,
        };
        if edge.is_some() {
            return edge;
        }
    }

    // Check title bar area (top region)
    let title_bar_height_px = (state.config.title_bar_height_dip * dpi_scale).ceil() as i32;
    if point.y < title_bar_height_px {
        return Some(HTCAPTION);
    }

    Some(HTCLIENT)
}

/// Check if a point (in DIPs) is within the close button area
/// 
/// The close button is a quarter circle in the top-right corner
/// with radius CLOSE_BUTTON_RADIUS_DIP.
pub fn close_button_contains_dip(x: f32, y: f32, width: f32) -> bool {
    if x < width - CLOSE_BUTTON_RADIUS_DIP
        || x > width
        || !(0.0..=CLOSE_BUTTON_RADIUS_DIP).contains(&y)
    {
        return false;
    }
    let dx = width - x;
    dx * dx + y * y <= CLOSE_BUTTON_RADIUS_DIP * CLOSE_BUTTON_RADIUS_DIP
}

/// Check if a point (in LPARAM) is within the close button area
pub fn close_button_contains(hwnd: HWND, state: &AppWindow, lparam: LPARAM) -> Option<bool> {
    let (width, _) = client_size(hwnd).ok()?;
    let dpi_scale = 96.0 / state.dpi.max(1) as f32;
    let x = (lparam.0 as u16 as i16) as f32 * dpi_scale;
    let y = ((lparam.0 >> 16) as u16 as i16) as f32 * dpi_scale;
    let width_dip = width as f32 * dpi_scale;
    Some(close_button_contains_dip(x, y, width_dip))
}

/// Get client size in pixels
fn client_size(hwnd: HWND) -> Result<(u32, u32)> {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect)?;
    }
    Ok((
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

/// Calculate image area dimensions in DIPs
/// 
/// Returns ((window_width_dip, window_height_dip), (image_width_dip, image_height_dip))
pub fn image_area_dimensions(width: u32, height: u32, dpi: u32) -> ((f32, f32), (f32, f32)) {
    let dpi_scale = 96.0 / dpi.max(1) as f32;
    let width_dip = width as f32 * dpi_scale;
    let height_dip = height as f32 * dpi_scale;
    (
        (width_dip, height_dip),
        (
            (width_dip - IMAGE_MARGIN_DIP * 2.0).max(0.0),
            (height_dip - IMAGE_MARGIN_DIP * 2.0).max(0.0),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_area_keeps_margins_and_uses_the_full_window_height() {
        let ((width_dip, height_dip), image_area) = image_area_dimensions(1920, 1080, 144);

        assert_eq!((width_dip, height_dip), (1280.0, 720.0));
        assert_eq!(image_area, (1120.0, 560.0));
    }

    #[test]
    fn close_button_hit_area_is_the_visible_quarter_circle() {
        assert!(close_button_contains_dip(980.0, 20.0, 1000.0));
        assert!(close_button_contains_dip(1000.0, 50.0, 1000.0));
        assert!(!close_button_contains_dip(1000.0, 51.0, 1000.0));
        assert!(!close_button_contains_dip(949.0, 10.0, 1000.0));
    }
}