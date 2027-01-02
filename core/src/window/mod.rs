//! Window module - Win32 window management with DPI awareness
//!
//! This module provides a complete Win32 window implementation with:
//! - Per-monitor DPI awareness (V2)
//! - Custom non-client area (title bar, close button)
//! - Hit testing for resize borders and caption
//! - Mouse tracking for hover effects
//! - Message loop with proper cleanup

pub mod cursor;
pub mod dpi;
pub mod hit_test;
pub mod message_loop;
pub mod win32;

use crate::app::LoadMessage;
use crate::display::DisplayConfig;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::core::Result;

/// Window configuration
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// Initial window width in pixels
    pub width: i32,
    /// Initial window height in pixels
    pub height: i32,
    /// Window title
    pub title: String,
    /// Enable custom title bar with close button
    pub custom_title_bar: bool,
    /// Resize border thickness in DIPs
    pub resize_border_dip: f32,
    /// Title bar height in DIPs
    pub title_bar_height_dip: f32,
    /// Height of the thumbnail gallery strip at the bottom (in pixels).
    /// When 0, no gallery is shown.
    pub gallery_height_px: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 800,
            title: "One1mage".to_string(),
            custom_title_bar: true,
            resize_border_dip: 8.0,
            title_bar_height_dip: 50.0, // CLOSE_BUTTON_RADIUS_DIP
            gallery_height_px: 80,
        }
    }
}

/// High-level window wrapper
pub struct Window {
    hwnd: HWND,
    app_window: Box<AppWindow>,
    config: WindowConfig,
}

impl Window {
    /// Create a new window without an image
    pub fn new(config: WindowConfig) -> Result<Self> {
        Self::new_with_receiver(config, DisplayConfig::default(), None, None, None)
    }

    /// Create a new window with an optional background image receiver.
    /// The renderer is created once, inside the native window, through
    /// the display factory (composition / Direct2D / GDI fallback).
    pub fn new_with_receiver(
        config: WindowConfig,
        display_config: DisplayConfig,
        image_receiver: Option<std::sync::mpsc::Receiver<LoadMessage>>,
        navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
        navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
    ) -> Result<Self> {
        // Initialize DPI awareness
        init_per_monitor_dpi_awareness_v2()?;

        // Create window class and window with a placeholder image (1x1 transparent)
        let placeholder_image = image::RgbaImage::new(1, 1);
        let (hwnd, app_window) = win32::create_window(
            &config,
            &display_config,
            placeholder_image,
            image_receiver,
            navigate_sender,
            navigate_receiver,
        )?;

        Ok(Self {
            hwnd,
            app_window,
            config,
        })
    }

    /// Set the callback for gallery and directional image navigation.
    pub fn set_navigate_callback(
        &mut self,
        callback: Box<dyn FnMut(PathBuf, win32::ResidentImage)>,
    ) {
        self.app_window.navigate_callback = Some(callback);
    }

    /// Set the directional (next/previous) navigation callback, invoked on
    /// the left/right arrow keys.
    pub fn set_navigate_direction_callback(&mut self, callback: Box<dyn FnMut(bool)>) {
        self.app_window.navigate_direction_callback = Some(callback);
    }

    /// Mark the path currently shown as the gallery's current image.
    pub fn set_gallery_current(&mut self, path: PathBuf) -> win32::ResidentImage {
        self.app_window.set_gallery_current(path)
    }

    /// Fix the navigation (`FolderListing`) order used to draw and hit-test
    /// the gallery thumbnails.
    pub fn set_gallery_order(&mut self, order: Vec<PathBuf>) {
        self.app_window.set_gallery_order(order);
    }

    /// Display an image in the window
    pub fn display_image(&mut self, image: image::RgbaImage) -> Result<()> {
        // Update the renderer with the new image
        self.app_window.update_image(image)?;

        // Show window if not already visible
        if !self.app_window.visible {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    self.hwnd,
                    windows::Win32::UI::WindowsAndMessaging::SW_SHOWMAXIMIZED,
                );
            }
            self.app_window.visible = true;
        }

        Ok(())
    }

    /// Show the invalid-format status text in the window
    pub fn show_invalid_format(&mut self) -> Result<()> {
        self.app_window.show_invalid_format()
    }

    /// Backend name of the active renderer, if one was created.
    pub fn backend_name(&self) -> Option<&'static str> {
        self.app_window
            .renderer
            .as_deref()
            .map(|renderer| renderer.backend_name())
    }

    /// Run the message loop
    pub fn run(mut self) -> Result<()> {
        run_message_loop(self.hwnd, &mut self.app_window)
    }

    /// Get the window handle
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Get the window config
    pub fn config(&self) -> &WindowConfig {
        &self.config
    }

    #[cfg(test)]
    pub(crate) fn test_window(hwnd: HWND, app_window: AppWindow, config: WindowConfig) -> Self {
        Self {
            hwnd,
            app_window: Box::new(app_window),
            config,
        }
    }
}

pub use cursor::{StandardCursors, load_standard_cursors};
pub use dpi::{get_dpi_for_window, init_per_monitor_dpi_awareness_v2};
pub use hit_test::{close_button_contains_dip, hit_test};
pub use message_loop::run_message_loop;
/// Re-export key types
pub use win32::AppWindow;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use windows::Win32::UI::WindowsAndMessaging::HCURSOR;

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
            previews: HashMap::new(),
            center_image_path: None,
            pending_complete: None,
            complete_cache: HashMap::new(),
            gallery_current: None,
            gallery_order: Vec::new(),
            gallery_height_px: WindowConfig::default().gallery_height_px,
        }
    }

    #[test]
    fn window_exposes_configuration_and_handles_a_placeholder_image() {
        let config = WindowConfig::default();
        let mut window = Window {
            hwnd: HWND::default(),
            app_window: Box::new(app_window()),
            config: config.clone(),
        };

        assert_eq!(window.hwnd(), HWND::default());
        assert_eq!(window.config().title, config.title);
        assert!(window.display_image(image::RgbaImage::new(1, 1)).is_ok());
    }

    #[test]
    fn window_config_has_default_gallery_height() {
        let config = WindowConfig::default();
        assert_eq!(config.gallery_height_px, 80);
    }

    #[test]
    fn window_config_gallery_height_can_be_disabled() {
        let config = WindowConfig {
            gallery_height_px: 0,
            ..WindowConfig::default()
        };
        assert_eq!(config.gallery_height_px, 0);
    }

    #[test]
    fn window_new_executes_the_native_creation_path() {
        let _ = Window::new(WindowConfig::default());
    }
}
