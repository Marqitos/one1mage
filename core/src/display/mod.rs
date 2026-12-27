//! Display module - Renderer abstraction with Direct2D and GDI fallback
//!
//! This module provides a unified interface for rendering images with
//! automatic fallback from Direct2D (hardware accelerated) to GDI (software).
//!
//! The renderer selection priority:
//! 1. Direct2D 1.1 with DirectComposition (the best performance, per-monitor DPI)
//! 2. Direct2D 1.1 without DirectComposition (good performance)
//! 3. GDI/GDI+ (fallback, works everywhere)

use crate::DisplayRendererFactory;
use crate::app::LoadMessage;
use crate::renderer::Renderer;
use crate::window::{Window, WindowConfig};
use image::RgbaImage;
use log::debug;
use std::sync::{Arc, Mutex};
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

/// Display configuration
#[derive(Debug, Clone)]
pub struct DisplayConfig {
    /// Preferred backend (will fallback if unavailable)
    pub preferred_backend: DisplayBackend,
    /// Window configuration
    pub window: WindowConfig,
    /// Force software rendering (disable DirectX)
    pub force_software: bool,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            preferred_backend: DisplayBackend::Direct2DComposition,
            window: WindowConfig::default(),
            force_software: false,
        }
    }
}

/// Handle returned by show_window() for async image loading
pub struct DisplayHandle {
    window: Window,
    renderer: Arc<Mutex<Option<Box<dyn Renderer>>>>,
    preview_width: u32,
    preview_height: u32,
    image_sender: Option<std::sync::mpsc::Sender<LoadMessage>>,
}

impl DisplayHandle {
    /// Get the preview dimensions for loading the appropriate image size
    pub fn preview_dimensions(&self) -> (u32, u32) {
        (self.preview_width, self.preview_height)
    }

    /// Get the sender for background image loading
    pub fn image_sender(&self) -> Option<std::sync::mpsc::Sender<LoadMessage>> {
        self.image_sender.clone()
    }

    /// Set the image to display (can be called from any thread)
    pub fn set_image(&self, image: RgbaImage) -> Result<()> {
        // Update the renderer with the new image
        if let Ok(mut renderer_guard) = self.renderer.lock()
            && let Some(renderer) = renderer_guard.as_mut()
        {
            renderer.update_image(image)?;
        }
        Ok(())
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

    /// Create with default configuration
    pub fn default() -> Self {
        Self::new(DisplayConfig::default())
    }

    /// Show the preview window without an image, returns a handle for async image loading
    /// and the preview dimensions for loading the appropriate image size.
    pub fn show_window(&mut self) -> Result<DisplayHandle> {
        // Create a channel for background image loading
        let (tx, rx) = std::sync::mpsc::channel();

        // Initialize DPI awareness
        crate::window::dpi::init_per_monitor_dpi_awareness_v2()?;

        // Create window first (without image) with the receiver
        let mut window = Window::new_with_receiver(self.config.window.clone(), Some(rx))?;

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

        // Create a placeholder image for initial renderer setup
        let placeholder_image = RgbaImage::new(1, 1);

        // Try to create renderer with fallback using the factory
        let renderer = DisplayRendererFactory::create_with_fallback(
            &self.config,
            window.hwnd(),
            width.max(1),
            height.max(1),
            dpi,
            placeholder_image,
        )?;

        // Determine which backend was used
        self.backend_used = Some(DisplayRendererFactory::detect_backend(&self.config));

        debug!("Display: Usando backend: {:?}", self.backend_used.unwrap());

        // Wrap renderer in Arc<Mutex> for thread-safe access
        let renderer = Arc::new(Mutex::new(Some(renderer)));

        // Show window
        window.display_image(RgbaImage::new(1, 1))?;

        Ok(DisplayHandle {
            window,
            renderer,
            preview_width,
            preview_height,
            image_sender: Some(tx),
        })
    }

    /// Show an image in a window with automatic renderer selection (legacy method)
    pub fn show_image(&mut self, image: RgbaImage) -> Result<()> {
        let handle = self.show_window()?;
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

/// GDI/GDI+ software renderer (fallback)
pub struct GdiRenderer {
    _hwnd: HWND,
    width: u32,
    height: u32,
    dpi: u32,
    image: RgbaImage,
    // GDI resources would go here
}

impl GdiRenderer {
    /// Create a new GDI renderer
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32, image: RgbaImage) -> Result<Self> {
        println!(
            "GdiRenderer: Creando renderer GDI ({}x{} @ {} DPI)",
            width, height, dpi
        );
        Ok(Self {
            _hwnd: hwnd,
            width,
            height,
            dpi,
            image,
        })
    }
}

impl Renderer for GdiRenderer {
    fn resize(&mut self, width: u32, height: u32, dpi: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        println!(
            "GdiRenderer: Redimensionando a {}x{} @ {} DPI",
            width, height, dpi
        );
        self.width = width;
        self.height = height;
        self.dpi = dpi;
        Ok(())
    }

    fn render(&self) -> Result<()> {
        // In a real implementation, this would use GDI/GDI+ to draw
        // For now, just log
        println!(
            "GdiRenderer: Renderizando frame ({}x{})",
            self.width, self.height
        );
        Ok(())
    }

    fn update_image(&mut self, image: RgbaImage) -> Result<()> {
        println!(
            "GdiRenderer: Actualizando imagen ({}x{})",
            image.width(),
            image.height()
        );
        self.image = image;
        Ok(())
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn dpi(&self) -> u32 {
        self.dpi
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::AppWindow;
    use std::time::Duration;
    use windows::Win32::UI::WindowsAndMessaging::HCURSOR;

    #[test]
    fn display_config_default() {
        let config = DisplayConfig::default();
        assert_eq!(
            config.preferred_backend,
            DisplayBackend::Direct2DComposition
        );
        assert!(!config.force_software);
    }

    #[test]
    fn display_backend_variants() {
        let _ = DisplayBackend::Direct2DComposition;
        let _ = DisplayBackend::Direct2D;
        let _ = DisplayBackend::Gdi;
    }

    #[test]
    fn gdi_renderer_updates_resizes_and_renders() {
        let mut renderer =
            GdiRenderer::new(HWND::default(), 100, 80, 96, RgbaImage::new(2, 2)).unwrap();

        renderer.resize(120, 90, 144).unwrap();
        renderer.update_image(RgbaImage::new(3, 3)).unwrap();
        renderer.render().unwrap();

        assert_eq!(renderer.size(), (120, 90));
        assert_eq!(renderer.dpi(), 144);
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
    #[allow(clippy::arc_with_non_send_sync)]
    fn display_handle_updates_and_sends_images() {
        let app_window = AppWindow {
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
        };
        let window = Window::test_window(HWND::default(), app_window, WindowConfig::default());
        let renderer: Arc<Mutex<Option<Box<dyn Renderer>>>> = Arc::new(Mutex::new(Some(Box::new(
            GdiRenderer::new(HWND::default(), 100, 80, 96, RgbaImage::new(1, 1)).unwrap(),
        ))));
        let (sender, receiver) = std::sync::mpsc::channel();
        let handle = DisplayHandle {
            window,
            renderer,
            preview_width: 100,
            preview_height: 80,
            image_sender: Some(sender),
        };

        assert_eq!(handle.preview_dimensions(), (100, 80));
        assert!(handle.image_sender().is_some());
        handle.set_image(RgbaImage::new(2, 2)).unwrap();
        handle
            .send_image(LoadMessage::Complete(RgbaImage::new(3, 3)))
            .unwrap();
        let received = receiver.recv_timeout(Duration::from_secs(1)).unwrap();
        match received {
            LoadMessage::Complete(image) => assert_eq!(image.dimensions(), (3, 3)),
            LoadMessage::Scaled(_) | LoadMessage::InvalidFormat => {
                panic!("se esperaba la imagen completa")
            }
        }
        drop(receiver);
        assert!(
            handle
                .send_image(LoadMessage::Complete(RgbaImage::new(4, 4)))
                .is_err()
        );
    }
}
