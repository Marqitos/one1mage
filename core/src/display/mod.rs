//! Display module - Renderer abstraction with Direct2D and GDI fallback
//!
//! This module provides a unified interface for rendering images with
//! automatic fallback from Direct2D (hardware accelerated) to GDI (software).
//!
//! The renderer selection priority:
//! 1. Direct2D 1.1 with DirectComposition (the best performance, per-monitor DPI)
//! 2. Direct2D 1.1 without DirectComposition (good performance)
//! 3. GDI/GDI+ (fallback, works everywhere)

use crate::app::LoadMessage;
use crate::renderer::Renderer;
use crate::window::{Window, WindowConfig};
use image::RgbaImage;
use log::debug;
use std::path::PathBuf;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::core::Result;

pub mod renderer_factory;

/// Display backend type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayBackend {
    /// Direct2D with DirectComposition (hardware accelerated)
    Direct2DComposition,
    /// Direct2D without DirectComposition (hardware accelerated)
    Direct2D,
    /// GDI/GDI+ (software rendering, fallback)
    Gdi,
}

impl Default for Display {
    fn default() -> Self {
        Self::new(DisplayConfig::default())
    }
}

/// Display configuration
#[derive(Debug, Clone)]
pub struct DisplayConfig {
    /// Preferred backend (will fallback if unavailable)
    pub preferred_backend: DisplayBackend,
    /// Window configuration
    pub window: WindowConfig,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            preferred_backend: DisplayBackend::Direct2DComposition,
            window: WindowConfig::default(),
        }
    }
}

/// Handle returned by show_window() for async image loading
pub struct DisplayHandle {
    window: Window,
    preview_width: u32,
    preview_height: u32,
    image_sender: Option<std::sync::mpsc::Sender<LoadMessage>>,
}

impl DisplayHandle {
    pub fn hwnd(&self) -> HWND {
        self.window.hwnd()
    }

    /// Get the preview dimensions for loading the appropriate image size
    pub fn preview_dimensions(&self) -> (u32, u32) {
        (self.preview_width, self.preview_height)
    }

    /// Get the sender for background image loading
    pub fn image_sender(&self) -> Option<std::sync::mpsc::Sender<LoadMessage>> {
        self.image_sender.clone()
    }

    /// Set the image to display.
    pub fn set_image(&mut self, image: RgbaImage) -> Result<()> {
        self.window.display_image(image)
    }

    /// Show the invalid-format status text in the window.
    pub fn show_invalid_format(&mut self) -> Result<()> {
        self.window.show_invalid_format()
    }

    /// Set the callback for gallery and directional image navigation.
    pub fn set_navigate_callback(
        &mut self,
        callback: Box<dyn FnMut(PathBuf, crate::window::win32::ResidentImage)>,
    ) {
        self.window.set_navigate_callback(callback);
    }

    /// Set the directional (next/previous) navigation callback.
    pub fn set_navigate_direction_callback(&mut self, callback: Box<dyn FnMut(bool)>) {
        self.window.set_navigate_direction_callback(callback);
    }

    /// Mark the path currently shown as the gallery's current image.
    pub fn set_gallery_current(&mut self, path: PathBuf) -> crate::window::win32::ResidentImage {
        self.window.set_gallery_current(path)
    }

    /// Fix the navigation (`FolderListing`) order for the gallery.
    pub fn set_gallery_order(&mut self, order: Vec<PathBuf>) {
        self.window.set_gallery_order(order);
    }

    /// Send image from background thread (posts WM_IMAGE_LOADED message)
    pub fn send_image(&self, message: LoadMessage) -> Result<()> {
        if let Some(sender) = &self.image_sender {
            sender.send(message).map_err(|_| {
                windows::core::Error::new(
                    windows::core::HRESULT(0x80004005u32 as i32),
                    "Failed to send image to UI thread",
                )
            })?;

            // Post message to wake up the message loop
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.window.hwnd(),
                    crate::window::win32::WM_IMAGE_LOADED,
                    WPARAM(0),
                    LPARAM(0),
                )?;
            }
        }
        Ok(())
    }

    /// Run the message loop (blocks until window closes)
    pub fn run(self) -> Result<()> {
        self.window.run()
    }
}

/// High-level display manager with automatic renderer fallback
pub struct Display {
    config: DisplayConfig,
    backend_used: Option<DisplayBackend>,
}

impl Display {
    /// Create a new display manager
    pub fn new(config: DisplayConfig) -> Self {
        println!("Display: Inicializando gestor de visualización...");
        println!("Display: Backend preferido: {:?}", config.preferred_backend);

        Self {
            config,
            backend_used: None,
        }
    }

    /// Show the preview window without an image, returns a handle for async image loading
    /// and the preview dimensions for loading the appropriate image size.
    pub fn show_window(
        &mut self,
        navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
        navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
    ) -> Result<DisplayHandle> {
        // Create a channel for background image loading
        let (tx, rx) = std::sync::mpsc::channel();

        // Create window first (without image) with the receiver. The
        // renderer is created once, inside the native window, through
        // the display factory (composition -> Direct2D -> GDI).
        let mut window = Window::new_with_receiver(
            self.config.window.clone(),
            self.config.clone(),
            Some(rx),
            navigate_sender,
            navigate_receiver,
        )?;

        // Get window size and DPI for renderer creation
        let (width, height) = crate::window::win32::client_size(window.hwnd())?;
        let dpi = crate::window::dpi::get_dpi_for_window(window.hwnd());

        // Calculate preview dimensions (with margins)
        let scale = 96.0 / dpi.max(1) as f32;
        let width_dip = width as f32 * scale;
        let height_dip = height as f32 * scale;

        // Use the same margins as the renderer (IMAGE_MARGIN_DIP = 80.0)
        const IMAGE_MARGIN_DIP: f32 = 80.0;
        let available_width = (width_dip - IMAGE_MARGIN_DIP * 2.0).max(1.0);
        let available_height = (height_dip - IMAGE_MARGIN_DIP * 2.0).max(1.0);

        let preview_width = (available_width / scale).round() as u32;
        let preview_height = (available_height / scale).round() as u32;

        // Report the backend that was actually created for the window
        self.backend_used = window.backend_name().and_then(|name| match name {
            "Direct2DComposition" => Some(DisplayBackend::Direct2DComposition),
            "Direct2D" => Some(DisplayBackend::Direct2D),
            "Gdi" => Some(DisplayBackend::Gdi),
            _ => None,
        });

        debug!("Display: Usando backend: {:?}", self.backend_used);

        // Show window
        window.display_image(RgbaImage::new(1, 1))?;

        Ok(DisplayHandle {
            window,
            preview_width,
            preview_height,
            image_sender: Some(tx),
        })
    }

    /// Show an image in a window with automatic renderer selection (legacy method)
    pub fn show_image(&mut self, image: RgbaImage) -> Result<()> {
        let mut handle = self.show_window(None, None)?;
        handle.set_image(image)?;
        handle.run()
    }

    /// Get the backend that was actually used
    pub fn backend_used(&self) -> Option<DisplayBackend> {
        self.backend_used
    }

    /// Check if hardware acceleration is active
    pub fn is_hardware_accelerated(&self) -> bool {
        matches!(
            self.backend_used,
            Some(DisplayBackend::Direct2DComposition | DisplayBackend::Direct2D)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GdiStatus {
    Loading,
    Image,
    InvalidFormat,
}

impl GdiStatus {
    fn text(self) -> &'static str {
        match self {
            Self::Loading => "Cargando...",
            Self::Image => "",
            Self::InvalidFormat => "El formato del archivo no es válido",
        }
    }
}

fn rgba_to_bgra(image: &RgbaImage) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(image.as_raw().len());
    for pixel in image.pixels() {
        bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    bgra
}

/// Destination rectangle in pixels: centered, aspect preserved,
/// margins of 80 DIPs, never enlarged above 100 % (mirrors the
/// Direct2D renderer's `image_destination_rect`).
fn gdi_destination_rect(
    width: u32,
    height: u32,
    dpi: u32,
    image_width: u32,
    image_height: u32,
) -> Option<(i32, i32, i32, i32)> {
    if image_width == 0 || image_height == 0 || width == 0 || height == 0 {
        return None;
    }
    let scale = 96.0 / dpi.max(1) as f32;
    let width_dip = width as f32 * scale;
    let height_dip = height as f32 * scale;
    let available_width = width_dip - 160.0;
    let available_height = height_dip - 160.0;
    if available_width <= 0.0 || available_height <= 0.0 {
        return None;
    }
    let fit = (available_width / image_width as f32)
        .min(available_height / image_height as f32)
        .min(1.0);
    let dest_w_dip = image_width as f32 * fit;
    let dest_h_dip = image_height as f32 * fit;
    let to_px = |dip: f32| (dip / scale).round() as i32;
    let left = to_px((width_dip - dest_w_dip) / 2.0);
    let top = to_px((height_dip - dest_h_dip) / 2.0);
    Some((
        left,
        top,
        to_px(dest_w_dip).max(1),
        to_px(dest_h_dip).max(1),
    ))
}

/// GDI software renderer (fallback): actually draws the image with
/// `StretchDIBits` over a black background, plus status text and the
/// custom close button, mirroring the Direct2D renderer's frame.
pub struct GdiRenderer {
    hwnd: HWND,
    width: u32,
    height: u32,
    dpi: u32,
    image: RgbaImage,
    bgra: Vec<u8>,
    status: GdiStatus,
}

impl GdiRenderer {
    /// Create a new GDI renderer
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32, image: RgbaImage) -> Result<Self> {
        if hwnd.is_invalid() || width == 0 || height == 0 {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(0x80070057u32 as i32),
                "GDI renderer requires a valid window and non-zero dimensions",
            ));
        }
        debug!("GdiRenderer: Creando renderer GDI ({width}x{height} @ {dpi} DPI)");
        let bgra = rgba_to_bgra(&image);
        Ok(Self {
            hwnd,
            width,
            height,
            dpi,
            image,
            bgra,
            status: GdiStatus::Loading,
        })
    }

    fn draw(&self, close_button_hovered: bool) -> Result<()> {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateFontW, CreatePen, CreateSolidBrush,
            DIB_RGB_COLORS, DeleteObject, FillRect, GetDC, GetTextExtentPoint32W, HALFTONE,
            PS_SOLID, Pie, ReleaseDC, SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode,
            SetTextColor, StretchDIBits, TRANSPARENT, TextOutW,
        };
        use windows::Win32::Graphics::Gdi::{FW_NORMAL, LineTo, MoveToEx, SetBkMode};
        use windows::core::w;

        if self.hwnd.is_invalid() || self.width == 0 || self.height == 0 {
            return Ok(());
        }

        let dc = unsafe { GetDC(self.hwnd) };
        if dc.is_invalid() {
            return Err(windows::core::Error::from_win32());
        }

        let result = (|| -> Result<()> {
            unsafe {
                // Black background.
                let brush = CreateSolidBrush(COLORREF(0x000000));
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: self.width as i32,
                    bottom: self.height as i32,
                };
                FillRect(dc, &rect, brush);
                let _ = DeleteObject(brush);

                match self.status {
                    GdiStatus::Loading | GdiStatus::InvalidFormat => {
                        let text: Vec<u16> = self.status.text().encode_utf16().collect();
                        SetBkMode(dc, TRANSPARENT);
                        SetTextColor(dc, COLORREF(0x00FFFFFF));
                        let font = CreateFontW(
                            -24,
                            0,
                            0,
                            0,
                            FW_NORMAL.0 as i32,
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                            w!("Segoe UI"),
                        );
                        let old_font = SelectObject(dc, font);
                        let mut extent = windows::Win32::Foundation::SIZE::default();
                        let _ = GetTextExtentPoint32W(dc, &text, &mut extent);
                        let x = ((self.width as i32 - extent.cx) / 2).max(0);
                        let y = ((self.height as i32 - extent.cy) / 2).max(0);
                        let _ = TextOutW(dc, x, y, &text);
                        let _ = SelectObject(dc, old_font);
                        let _ = DeleteObject(font);
                    }
                    GdiStatus::Image => {
                        if let Some((left, top, dest_w, dest_h)) = gdi_destination_rect(
                            self.width,
                            self.height,
                            self.dpi,
                            self.image.width(),
                            self.image.height(),
                        ) {
                            let mut info = BITMAPINFO::default();
                            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                            info.bmiHeader.biWidth = self.image.width() as i32;
                            info.bmiHeader.biHeight = -(self.image.height() as i32);
                            info.bmiHeader.biPlanes = 1;
                            info.bmiHeader.biBitCount = 32;
                            info.bmiHeader.biCompression = BI_RGB.0;
                            SetStretchBltMode(dc, HALFTONE);
                            let _ = SetBrushOrgEx(dc, 0, 0, None);
                            let lines = StretchDIBits(
                                dc,
                                left,
                                top,
                                dest_w,
                                dest_h,
                                0,
                                0,
                                self.image.width() as i32,
                                self.image.height() as i32,
                                Some(self.bgra.as_ptr().cast()),
                                &info,
                                DIB_RGB_COLORS,
                                SRCCOPY,
                            );
                            if lines == 0 {
                                return Err(windows::core::Error::from_win32());
                            }
                        }
                    }
                }

                // Close button: quarter circle in the top-right corner.
                let radius_px = (50.0 * self.dpi.max(1) as f32 / 96.0).round() as i32;
                if radius_px > 0 {
                    let right = self.width as i32;
                    let color = if close_button_hovered {
                        COLORREF(0x000000CC)
                    } else {
                        COLORREF(0x001D1D1D)
                    };
                    let brush = CreateSolidBrush(color);
                    let old_brush = SelectObject(dc, brush);
                    let _ = Pie(
                        dc,
                        right - radius_px,
                        0,
                        right,
                        radius_px,
                        right,
                        radius_px / 2,
                        right - radius_px / 2,
                        radius_px,
                    );
                    let _ = SelectObject(dc, old_brush);
                    let _ = DeleteObject(brush);

                    let icon_center = (radius_px as f32 * 0.42).round() as i32;
                    let half = (5.0 * self.dpi.max(1) as f32 / 96.0).round() as i32;
                    let pen = CreatePen(PS_SOLID, 2, COLORREF(0x00FFFFFF));
                    let old_pen = SelectObject(dc, pen);
                    let cx = right - icon_center;
                    let cy = icon_center;
                    let _ = MoveToEx(dc, cx - half, cy - half, None);
                    let _ = LineTo(dc, cx + half, cy + half);
                    let _ = MoveToEx(dc, cx + half, cy - half, None);
                    let _ = LineTo(dc, cx - half, cy + half);
                    let _ = SelectObject(dc, old_pen);
                    let _ = DeleteObject(pen);
                }
            }
            Ok(())
        })();

        unsafe {
            let _ = ReleaseDC(self.hwnd, dc);
        }
        result
    }
}

impl Renderer for GdiRenderer {
    fn resize(&mut self, width: u32, height: u32, dpi: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.width = width;
        self.height = height;
        self.dpi = dpi;
        Ok(())
    }

    fn render(&self) -> Result<()> {
        self.draw(false)
    }

    fn render_with_hover(&self, close_button_hovered: bool) -> Result<()> {
        self.draw(close_button_hovered)
    }

    fn update_image(&mut self, image: RgbaImage) -> Result<()> {
        self.bgra = rgba_to_bgra(&image);
        self.image = image;
        self.status = GdiStatus::Image;
        self.draw(false)
    }

    fn set_invalid_format(&mut self) -> Result<()> {
        self.status = GdiStatus::InvalidFormat;
        self.draw(false)
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn dpi(&self) -> u32 {
        self.dpi
    }

    fn backend_name(&self) -> &'static str {
        "Gdi"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::AppWindow;
    use crate::window::win32::{create_test_window, create_test_window_with_size};
    use std::collections::HashMap;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Duration;
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::HCURSOR;

    struct RecordingRenderer {
        updates: Arc<AtomicUsize>,
    }

    impl Renderer for RecordingRenderer {
        fn resize(&mut self, _width: u32, _height: u32, _dpi: u32) -> Result<()> {
            Ok(())
        }

        fn render(&self) -> Result<()> {
            Ok(())
        }

        fn update_image(&mut self, _image: RgbaImage) -> Result<()> {
            self.updates.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }

        fn size(&self) -> (u32, u32) {
            (1, 1)
        }

        fn dpi(&self) -> u32 {
            96
        }
    }

    #[test]
    fn display_config_default() {
        let config = DisplayConfig::default();
        assert_eq!(
            config.preferred_backend,
            DisplayBackend::Direct2DComposition
        );
    }

    #[test]
    fn gdi_destination_rect_fits_with_margins_without_enlarging() {
        // Smaller image: shown at original size, centered.
        assert_eq!(
            gdi_destination_rect(1000, 800, 96, 200, 100),
            Some((400, 350, 200, 100))
        );
        // Larger image: shrunk preserving aspect within the margins.
        assert_eq!(
            gdi_destination_rect(1000, 800, 96, 1600, 1200),
            Some((80, 85, 840, 630))
        );
        // At 192 DPI the 80 DIP margins consume more pixels.
        assert_eq!(
            gdi_destination_rect(2000, 1600, 192, 200, 100),
            Some((800, 700, 400, 200))
        );
        assert_eq!(gdi_destination_rect(1000, 800, 96, 0, 100), None);
    }

    #[test]
    fn display_backend_variants() {
        let _ = DisplayBackend::Direct2DComposition;
        let _ = DisplayBackend::Direct2D;
        let _ = DisplayBackend::Gdi;
    }

    #[test]
    fn gdi_renderer_updates_resizes_and_renders() {
        let test_window = create_test_window();
        let hwnd = test_window.hwnd();
        let mut renderer = GdiRenderer::new(hwnd, 100, 80, 96, RgbaImage::new(2, 2)).unwrap();

        renderer.resize(120, 90, 144).unwrap();
        renderer.update_image(RgbaImage::new(3, 3)).unwrap();
        renderer.render().unwrap();

        assert_eq!(renderer.size(), (120, 90));
        assert_eq!(renderer.dpi(), 144);
    }

    #[test]
    fn gdi_renderer_rejects_an_invalid_hwnd() {
        assert!(GdiRenderer::new(HWND::default(), 100, 80, 96, RgbaImage::new(1, 1)).is_err());
    }

    #[test]
    fn gdi_update_image_draws_the_image_immediately() {
        let test_window = create_test_window_with_size(1000, 800);
        let hwnd = test_window.hwnd();
        let (width, height) = crate::window::win32::client_size(hwnd).unwrap();
        let mut renderer = GdiRenderer::new(hwnd, width, height, 96, RgbaImage::new(1, 1)).unwrap();
        renderer
            .update_image(RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255])))
            .unwrap();

        let (left, top, _, _) = gdi_destination_rect(width, height, 96, 1, 1).unwrap();
        let dc = unsafe { GetDC(hwnd) };
        let pixel = unsafe { GetPixel(dc, left, top) };
        unsafe {
            let _ = ReleaseDC(hwnd, dc);
        }
        assert_eq!(pixel, windows::Win32::Foundation::COLORREF(0x000000FF));
    }

    #[test]
    fn display_reports_the_selected_backend_state() {
        let mut display = Display::default();

        assert_eq!(display.backend_used(), None);
        assert!(!display.is_hardware_accelerated());
        assert_eq!(
            display.config.preferred_backend,
            DisplayBackend::Direct2DComposition
        );

        display.backend_used = Some(DisplayBackend::Direct2D);
        assert!(display.is_hardware_accelerated());
        display.backend_used = Some(DisplayBackend::Gdi);
        assert!(!display.is_hardware_accelerated());
    }

    #[test]
    fn display_handle_updates_and_sends_images() {
        let updates = Arc::new(AtomicUsize::new(0));
        let app_window = AppWindow {
            renderer: Some(Box::new(RecordingRenderer {
                updates: Arc::clone(&updates),
            })),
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
            previews: HashMap::new(),
            center_image_path: None,
            pending_complete: None,
            complete_cache: HashMap::new(),
            gallery_current: None,
            gallery_order: Vec::new(),
            gallery_height_px: WindowConfig::default().gallery_height_px,
        };
        let window = Window::test_window(HWND::default(), app_window, WindowConfig::default());
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut handle = DisplayHandle {
            window,
            preview_width: 100,
            preview_height: 80,
            image_sender: Some(sender),
        };

        assert_eq!(handle.preview_dimensions(), (100, 80));
        assert!(handle.image_sender().is_some());
        handle.set_image(RgbaImage::new(2, 2)).unwrap();
        assert_eq!(updates.load(Ordering::Relaxed), 1);
        handle
            .send_image(LoadMessage::Complete(
                RgbaImage::new(3, 3),
                PathBuf::from("test.jpg"),
            ))
            .unwrap();
        let received = receiver.recv_timeout(Duration::from_secs(1)).unwrap();
        match received {
            LoadMessage::Complete(image, _) => assert_eq!(image.dimensions(), (3, 3)),
            LoadMessage::Scaled(..)
            | LoadMessage::GalleryThumb(_, _)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba la imagen completa")
            }
        }
        drop(receiver);
        assert!(
            handle
                .send_image(LoadMessage::Complete(
                    RgbaImage::new(4, 4),
                    PathBuf::from("test.jpg")
                ))
                .is_err()
        );
    }
}
