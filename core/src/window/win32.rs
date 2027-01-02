//! Win32 window implementation
//!
//! Contains the core window procedure, window class registration,
//! and AppWindow state management.

use crate::app::LoadMessage;
use crate::display::DisplayConfig;
use crate::display::renderer_factory::DisplayRendererFactory;
use crate::renderer::Renderer;
use crate::window::hit_test::gallery_click_path;
use crate::window::message_loop::post_quit_message;
use crate::window::{cursor, hit_test};

use image::RgbaImage;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_LEFT, VK_RIGHT,
            },
            WindowsAndMessaging::{
                CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW,
                GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, HCURSOR, HTCLIENT, PostMessageW,
                RegisterClassW, SIZE_MINIMIZED, SW_SHOWMAXIMIZED, SWP_NOACTIVATE, SWP_NOZORDER,
                SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_CLOSE, WM_DESTROY,
                WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR,
                WM_SIZE, WM_USER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
            },
        },
    },
    core::{Error, HSTRING, w},
};

/// Custom message for background image loading completion
pub const WM_IMAGE_LOADED: u32 = WM_USER + 1;

/// Custom message for gallery thumbnail click navigation
pub const WM_NAVIGATE: u32 = WM_USER + 2;

/// Application window state
pub struct AppWindow {
    pub renderer: Option<Box<dyn Renderer>>,
    pub arrow_cursor: HCURSOR,
    pub hand_cursor: HCURSOR,
    pub dpi: u32,
    pub visible: bool,
    pub close_button_hovered: bool,
    pub tracking_mouse_leave: bool,
    pub last_reported_size: Option<(u32, u32, u32)>,
    pub failure: Option<String>,
    pub config: super::WindowConfig,
    /// Channel receiver for background image loading
    pub image_receiver: Option<std::sync::mpsc::Receiver<LoadMessage>>,
    /// Height of the thumbnail gallery strip at the bottom (in pixels).
    /// When 0, no gallery is shown.
    pub gallery_height_px: i32,
    /// Miniaturas de la galería: ruta del archivo -> imagen RGBA (40x40 o 64x64).
    pub gallery_thumbnails: HashMap<PathBuf, RgbaImage>,
    /// Ruta de la imagen actual en la galería (para distinguirla visualmente).
    pub gallery_current: Option<PathBuf>,
    /// Channel sender for navigation requests (gallery thumbnail click).
    pub navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
    /// Channel receiver for navigation requests (gallery thumbnail click).
    pub navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
    /// Callback to navigate to a different image (set by Viewer::run).
    pub navigate_callback: Option<Box<dyn FnMut(PathBuf)>>,
    /// Callback for directional navigation (next/previous) via keyboard.
    pub navigate_direction_callback: Option<Box<dyn FnMut(bool)>>, // true = next, false = previous
}

impl AppWindow {
    /// Get the area available for the main image (excluding gallery strip).
    /// Returns (width_px, height_px) of the image area.
    pub fn image_area_px(&self, hwnd: HWND) -> windows::core::Result<(u32, u32)> {
        let (width, height) = client_size(hwnd)?;
        let gallery_h = if self.gallery_height_px > 0 {
            self.gallery_height_px as u32
        } else {
            0
        };
        let image_height = height.saturating_sub(gallery_h);
        Ok((width, image_height))
    }

    /// Update window size and renderer
    pub fn update_size(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        let (width, height) = client_size(hwnd)?;
        self.dpi = unsafe { GetDpiForWindow(hwnd) }.max(1);
        if width > 0
            && height > 0
            && let Some(renderer) = self.renderer.as_mut()
        {
            renderer.resize(width, height, self.dpi)?;
            renderer.render_with_hover(self.close_button_hovered)?;
        }
        if self.visible {
            self.report_size(width, height);
        }
        Ok(())
    }

    /// Update the displayed image
    pub fn update_image(&mut self, image: image::RgbaImage) -> windows::core::Result<()> {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.update_image(image)?;
        }
        Ok(())
    }

    pub fn show_invalid_format(&mut self) -> windows::core::Result<()> {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_invalid_format()?;
        }
        Ok(())
    }

    fn report_size(&mut self, width: u32, height: u32) {
        let size = (width, height, self.dpi);
        if self.last_reported_size == Some(size) {
            return;
        }
        self.last_reported_size = Some(size);

        let ((width_dip, height_dip), (image_width_dip, image_height_dip)) =
            hit_test::image_area_dimensions(width, height, self.dpi);
        let pixel_scale = self.dpi.max(1) as f32 / 96.0;
        println!(
            "Tamaño de ventana (área cliente): {width}x{height} px ({width_dip:.1}x{height_dip:.1} DIPs); área máxima para imagen (márgenes de 80 DIPs, incluye la zona superior): {:.0}x{:.0} px ({image_width_dip:.1}x{image_height_dip:.1} DIPs)",
            image_width_dip * pixel_scale,
            image_height_dip * pixel_scale,
        );
    }

    fn record_failure(&mut self, error: impl std::fmt::Display) {
        if self.failure.is_none() {
            self.failure = Some(error.to_string());
        }
        post_quit_message(1);
    }
}

/// Create window class and window, return HWND and AppWindow
pub fn create_window(
    config: &super::WindowConfig,
    display_config: &DisplayConfig,
    image: image::RgbaImage,
    image_receiver: Option<std::sync::mpsc::Receiver<LoadMessage>>,
    navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
    navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
) -> windows::core::Result<(HWND, Box<AppWindow>)> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let instance = HINSTANCE(module.0);
        let class_name = w!("One1mageWindowClass");
        let cursors = cursor::load_standard_cursors()?;
        let arrow_cursor = cursors.arrow;
        let hand_cursor = cursors.hand;

        let window_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: arrow_cursor,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            return Err(Error::from_win32());
        }

        let mut state = Box::new(AppWindow {
            renderer: None,
            arrow_cursor,
            hand_cursor,
            dpi: 96,
            visible: false,
            close_button_hovered: false,
            tracking_mouse_leave: false,
            last_reported_size: None,
            failure: None,
            config: config.clone(),
            image_receiver,
            navigate_sender,
            navigate_receiver,
            navigate_callback: None,
            navigate_direction_callback: None,
            gallery_height_px: config.gallery_height_px,
            gallery_thumbnails: HashMap::new(),
            gallery_current: None,
        });
        let state_ptr = (&mut *state as *mut AppWindow).cast::<c_void>();
        let window_title = HSTRING::from(&config.title);
        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            &window_title,
            WS_OVERLAPPEDWINDOW,
            windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            config.width,
            config.height,
            None,
            None,
            instance,
            Some(state_ptr.cast_const()),
        )?;
        let dpi = GetDpiForWindow(hwnd).max(1);
        let (width, height) = client_size(hwnd)?;
        let renderer = DisplayRendererFactory::create_with_fallback(
            display_config,
            hwnd,
            width.max(1),
            height.max(1),
            dpi,
            image,
        )?;
        renderer.render()?;
        state.renderer = Some(renderer);
        state.dpi = dpi;
        state.visible = true;

        let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        state.update_size(hwnd)?;

        Ok((hwnd, state))
    }
}

pub fn client_size(hwnd: HWND) -> windows::core::Result<(u32, u32)> {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect)?;
    }
    Ok((
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

#[cfg(test)]
pub(crate) struct TestWindow {
    hwnd: HWND,
    class_name: Vec<u16>,
    instance: HINSTANCE,
}

#[cfg(test)]
impl TestWindow {
    pub(crate) fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

#[cfg(test)]
impl Drop for TestWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
            let _ = windows::Win32::UI::WindowsAndMessaging::UnregisterClassW(
                windows::core::PCWSTR(self.class_name.as_ptr()),
                self.instance,
            );
        }
    }
}

#[cfg(test)]
pub(crate) fn create_test_window() -> TestWindow {
    create_test_window_with_size(100, 80)
}

#[cfg(test)]
pub(crate) fn create_test_window_with_size(width: i32, height: i32) -> TestWindow {
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::UI::WindowsAndMessaging::{CW_USEDEFAULT, SW_SHOW};
    use windows::core::PCWSTR;

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let module = unsafe { GetModuleHandleW(None) }.unwrap();
    let instance = HINSTANCE(module.0);
    let class_name = format!(
        "One1mageTestWindow{}",
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    )
    .encode_utf16()
    .chain([0])
    .collect::<Vec<_>>();
    let class = WNDCLASSW {
        lpfnWndProc: Some(test_window_proc),
        hInstance: instance,
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    assert_ne!(unsafe { RegisterClassW(&class) }, 0);
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            w!("One1mage test window"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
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
    TestWindow {
        hwnd,
        class_name,
        instance,
    }
}

#[cfg(test)]
unsafe extern "system" fn test_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return LRESULT(1);
        }

        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppWindow;
        if state_ptr.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }

        match message {
            WM_IMAGE_LOADED => {
                let state = &mut *state_ptr;
                if let Some(receiver) = state.image_receiver.as_ref()
                    && let Ok(message) = receiver.try_recv()
                {
                    match message {
                        LoadMessage::Scaled(image) | LoadMessage::Complete(image) => {
                            if let Some(renderer) = state.renderer.as_mut()
                                && let Err(error) = renderer.update_image(image)
                            {
                                state.record_failure(error);
                            }
                        }
                        LoadMessage::GalleryThumb(image, path) => {
                            state.gallery_thumbnails.insert(path, image);
                            if let Some(renderer) = state.renderer.as_mut() {
                                let thumbnails: Vec<(std::path::PathBuf, image::RgbaImage)> = state
                                    .gallery_thumbnails
                                    .iter()
                                    .map(|(p, i)| (p.clone(), i.clone()))
                                    .collect();
                                let current = state.gallery_current.as_ref();
                                if let Err(error) =
                                    renderer.set_gallery_thumbnails(&thumbnails, current)
                                {
                                    state.record_failure(error);
                                }
                            }
                        }
                        LoadMessage::InvalidFormat => {
                            if let Err(error) = state.show_invalid_format() {
                                state.record_failure(error);
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_NCCALCSIZE => LRESULT(0),
            WM_NCHITTEST => {
                if let Some(hit) = hit_test::hit_test(hwnd, &*state_ptr, lparam) {
                    LRESULT(hit as isize)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }

            WM_SIZE => {
                if wparam.0 as u32 != SIZE_MINIMIZED
                    && let Err(error) = (&mut *state_ptr).update_size(hwnd)
                {
                    (&mut *state_ptr).record_failure(error);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let state = &mut *state_ptr;
                let hovered = hit_test::close_button_contains(hwnd, state, lparam).unwrap_or(false);
                if hovered != state.close_button_hovered {
                    state.close_button_hovered = hovered;
                    if let Some(renderer) = state.renderer.as_ref()
                        && let Err(error) = renderer.render_with_hover(hovered)
                    {
                        state.record_failure(error);
                    }
                }

                let cursor = if hovered {
                    state.hand_cursor
                } else {
                    state.arrow_cursor
                };
                let _ = SetCursor(cursor);
                if hovered && !state.tracking_mouse_leave {
                    let mut tracking = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if let Err(error) = TrackMouseEvent(&mut tracking) {
                        state.record_failure(error);
                    } else {
                        state.tracking_mouse_leave = true;
                    }
                }

                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let state = &mut *state_ptr;
                state.tracking_mouse_leave = false;
                if state.close_button_hovered {
                    state.close_button_hovered = false;
                    if let Some(renderer) = state.renderer.as_ref()
                        && let Err(error) = renderer.render_with_hover(false)
                    {
                        state.record_failure(error);
                    }
                }

                LRESULT(0)
            }
            WM_SETCURSOR
                if lparam.0 as u16 as u32 == HTCLIENT && (&*state_ptr).close_button_hovered =>
            {
                let _ = SetCursor((&*state_ptr).hand_cursor);
                LRESULT(1)
            }
            WM_DPICHANGED => {
                let dpi = ((wparam.0 >> 16) & 0xffff) as u32;
                let suggested = *(lparam.0 as *const RECT);
                (&mut *state_ptr).dpi = dpi.max(1);
                if let Err(error) = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                ) {
                    (&mut *state_ptr).record_failure(error);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if hit_test::close_button_contains(hwnd, &*state_ptr, lparam).unwrap_or(false) {
                    if let Err(error) = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) {
                        (&mut *state_ptr).record_failure(error);
                    }
                    LRESULT(0)
                } else if let Some(clicked_path) = gallery_click_path(hwnd, &*state_ptr, lparam) {
                    let state = &mut *state_ptr;
                    state.gallery_current = Some(clicked_path.clone());
                    if let Some(renderer) = state.renderer.as_mut() {
                        let thumbnails: Vec<(std::path::PathBuf, image::RgbaImage)> = state
                            .gallery_thumbnails
                            .iter()
                            .map(|(p, i)| (p.clone(), i.clone()))
                            .collect();
                        let current = state.gallery_current.as_ref();
                        if let Err(error) = renderer.set_gallery_thumbnails(&thumbnails, current) {
                            state.record_failure(error);
                        }
                    }
                    if let Some(callback) = &mut state.navigate_callback {
                        callback(clicked_path);
                    }
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_NAVIGATE => {
                let state = &mut *state_ptr;
                if let Some(callback) = &mut state.navigate_callback {
                    // WM_NAVIGATE carries the path in lparam as a pointer.
                    // This is used when navigation is triggered externally.
                    let _ = callback;
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let state = &mut *state_ptr;
                let vk = wparam.0 as i32;
                if vk == VK_LEFT.0 as i32 {
                    if let Some(callback) = &mut state.navigate_direction_callback {
                        callback(false); // previous
                    }
                    LRESULT(0)
                } else if vk == VK_RIGHT.0 as i32 {
                    if let Some(callback) = &mut state.navigate_direction_callback {
                        callback(true); // next
                    }
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut paint);
                if let Some(renderer) = (&*state_ptr).renderer.as_ref()
                    && let Err(error) =
                        renderer.render_with_hover((&*state_ptr).close_button_hovered)
                {
                    (&mut *state_ptr).record_failure(error);
                }
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_DESTROY => {
                post_quit_message(0);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::WindowConfig;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, HCURSOR};

    fn app_window() -> AppWindow {
        AppWindow {
            renderer: None,
            arrow_cursor: HCURSOR::default(),
            hand_cursor: HCURSOR::default(),
            dpi: 96,
            visible: false,
            close_button_hovered: false,
            tracking_mouse_leave: false,
            last_reported_size: None,
            failure: None,
            config: WindowConfig::default(),
            image_receiver: None,
            navigate_sender: None,
            navigate_receiver: None,
            navigate_callback: None,
            navigate_direction_callback: None,
            gallery_thumbnails: HashMap::new(),
            gallery_current: None,
            gallery_height_px: WindowConfig::default().gallery_height_px,
        }
    }

    #[test]
    fn client_size_and_update_size_return_errors_for_an_invalid_hwnd() {
        assert!(client_size(HWND::default()).is_err());
        let mut state = app_window();
        assert!(state.update_size(HWND::default()).is_err());
    }

    #[test]
    fn app_window_records_failures_and_reports_sizes() {
        let mut state = app_window();
        state.visible = true;
        state.record_failure("test failure");
        state.report_size(800, 600);

        assert_eq!(state.failure.as_deref(), Some("test failure"));
        assert_eq!(state.last_reported_size, Some((800, 600, 96)));
    }

    #[test]
    fn app_window_image_area_excludes_gallery_strip() {
        let hwnd = create_test_window_with_size(1000, 800);
        let state = app_window();
        let (client_width, client_height) = client_size(hwnd.hwnd()).unwrap();
        let (width, height) = state.image_area_px(hwnd.hwnd()).unwrap();
        assert_eq!(width, client_width);
        assert_eq!(height, client_height - 80);
    }

    #[test]
    fn app_window_image_area_full_height_when_gallery_disabled() {
        let hwnd = create_test_window_with_size(1000, 800);
        let mut state = app_window();
        state.gallery_height_px = 0;
        let (client_width, client_height) = client_size(hwnd.hwnd()).unwrap();
        let (width, height) = state.image_area_px(hwnd.hwnd()).unwrap();
        assert_eq!(width, client_width);
        assert_eq!(height, client_height);
    }

    #[test]
    fn create_window_executes_the_native_creation_path() {
        let result = create_window(
            &WindowConfig::default(),
            &DisplayConfig::default(),
            image::RgbaImage::new(1, 1),
            None,
            None,
            None,
        );
        if let Ok((hwnd, _)) = result {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}
