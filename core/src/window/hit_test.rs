//! Hit testing for custom window frame
//!
//! Provides hit testing logic for:
//! - Close button (quarter circle in top-right)
//! - Resize borders
//! - Title bar / caption area
//! - Client area

use crate::renderer::{
    CLOSE_BUTTON_RADIUS_DIP, CURRENT_THUMB_SIZE_DIP, GALLERY_HEIGHT_DIP, IMAGE_MARGIN_DIP,
    THUMB_SIZE_DIP,
};
use crate::window::win32::AppWindow;
use image::RgbaImage;
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::{
            GetClientRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT,
            HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed,
        },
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

/// Determine which gallery thumbnail was clicked, if any.
///
/// Returns the path of the clicked thumbnail, or None if the click was
/// outside the gallery strip or on no thumbnail.
pub fn gallery_click_path(hwnd: HWND, state: &AppWindow, lparam: LPARAM) -> Option<PathBuf> {
    if state.gallery_thumbnails.is_empty() || state.gallery_height_px <= 0 {
        return None;
    }

    let (width, height) = client_size(hwnd).ok()?;
    let dpi_scale = state.dpi.max(1) as f32 / 96.0;
    let x = (lparam.0 as u16 as i16) as f32 / dpi_scale;
    let y = ((lparam.0 >> 16) as u16 as i16) as f32 / dpi_scale;
    let width_dip = width as f32 / dpi_scale;
    let height_dip = height as f32 / dpi_scale;

    // Click must be in the gallery strip at the bottom
    let gallery_top = height_dip - GALLERY_HEIGHT_DIP;
    if y < gallery_top || y > height_dip || x < 0.0 || x > width_dip {
        return None;
    }

    // Build ordered list of thumbnails (same order as renderer: the
    // FolderListing navigation order fixed in `gallery_order`)
    let mut thumbnails: Vec<(&PathBuf, &std::sync::Arc<RgbaImage>)> =
        state.gallery_thumbnails.iter().collect();
    thumbnails.sort_by(|a, b| {
        let position = |path: &PathBuf| {
            state
                .gallery_order
                .iter()
                .position(|ordered| ordered == path)
                .unwrap_or(usize::MAX)
        };
        position(a.0).cmp(&position(b.0)).then_with(|| a.0.cmp(b.0))
    });

    let current_index = state
        .gallery_current
        .as_ref()
        .and_then(|c| thumbnails.iter().position(|(p, _)| *p == c));

    let current_size = CURRENT_THUMB_SIZE_DIP;
    let neighbor_size = THUMB_SIZE_DIP;
    let spacing = 8.0;

    let total_width: f32 = thumbnails
        .iter()
        .enumerate()
        .map(|(i, _)| {
            if current_index == Some(i) {
                current_size
            } else {
                neighbor_size
            }
        })
        .sum::<f32>()
        + spacing * (thumbnails.len() as f32 - 1.0);

    let mut x_pos = ((width_dip - total_width) / 2.0).max(0.0);

    for (i, (path, _)) in thumbnails.iter().enumerate() {
        let size = if current_index == Some(i) {
            current_size
        } else {
            neighbor_size
        };
        let rect_left = x_pos;
        let rect_right = x_pos + size;
        if x >= rect_left && x <= rect_right {
            return Some((*path).clone());
        }
        x_pos += size + spacing;
    }

    None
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
    use std::collections::HashMap;
    use windows::{
        Win32::{
            Foundation::{HINSTANCE, LPARAM, LRESULT, POINT, WPARAM},
            Graphics::Gdi::ClientToScreen,
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW,
                SW_SHOW, ShowWindow, UnregisterClassW, WNDCLASSW, WS_OVERLAPPEDWINDOW,
            },
        },
        core::w,
    };

    unsafe extern "system" fn test_window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    fn app_window() -> AppWindow {
        AppWindow {
            renderer: None,
            arrow_cursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR::default(),
            hand_cursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR::default(),
            dpi: 96,
            visible: true,
            close_button_hovered: false,
            tracking_mouse_leave: false,
            last_reported_size: None,
            failure: None,
            config: crate::window::WindowConfig::default(),
            image_receiver: None,
            navigate_sender: None,
            navigate_receiver: None,
            navigate_callback: None,
            navigate_direction_callback: None,
            gallery_thumbnails: HashMap::new(),
            previews: HashMap::new(),
            center_image_path: None,
            pending_complete: None,
            complete_cache: HashMap::new(),
            gallery_current: None,
            gallery_order: Vec::new(),
            gallery_height_px: crate::window::WindowConfig::default().gallery_height_px,
        }
    }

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

    #[test]
    fn invalid_hwnds_return_no_hit_test() {
        let state = app_window();

        assert_eq!(hit_test(HWND::default(), &state, LPARAM(0)), None);
        assert_eq!(
            close_button_contains(HWND::default(), &state, LPARAM(0)),
            None
        );
    }

    #[test]
    fn image_area_dimensions_handle_zero_dpi_and_zero_size() {
        assert_eq!(image_area_dimensions(0, 0, 0), ((0.0, 0.0), (0.0, 0.0)));
    }

    #[test]
    fn real_window_hit_testing_covers_edges_title_and_client_area() {
        let module = unsafe { GetModuleHandleW(None) }.unwrap();
        let instance = HINSTANCE(module.0);
        let class_name = w!("One1mageHitTestCoverage");
        let class = WNDCLASSW {
            lpfnWndProc: Some(test_window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassW(&class) }, 0);
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                class_name,
                w!("One1mage hit-test coverage"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                100,
                80,
                None,
                None,
                instance,
                None,
            )
        }
        .unwrap();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let state = app_window();
        let (width, _) = client_size(hwnd).unwrap();
        let point = |x: i32, y: i32| {
            let mut point = POINT { x, y };
            unsafe {
                ClientToScreen(hwnd, &mut point).unwrap();
            }
            LPARAM(((point.x as u32) | ((point.y as u32) << 16)) as isize)
        };

        assert_eq!(
            hit_test(hwnd, &state, point(width as i32 - 10, 10)),
            Some(HTCLIENT)
        );
        assert_eq!(hit_test(hwnd, &state, point(1, 1)), Some(HTTOPLEFT));
        assert_eq!(hit_test(hwnd, &state, point(50, 1)), Some(HTTOP));
        assert_eq!(hit_test(hwnd, &state, point(50, 20)), Some(HTCAPTION));
        assert_eq!(
            close_button_contains(
                hwnd,
                &state,
                LPARAM((((width as i32 - 10) as u32) | (10u32 << 16)) as isize),
            ),
            Some(true)
        );

        unsafe {
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(class_name, instance);
        }
    }
}
