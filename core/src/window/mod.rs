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

use crate::renderer::d2d::Direct2DRenderer;
use std::path::Path;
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
    /// Show maximized on startup
    pub maximized: bool,
    /// Enable custom title bar with close button
    pub custom_title_bar: bool,
    /// Resize border thickness in DIPs
    pub resize_border_dip: f32,
    /// Title bar height in DIPs
    pub title_bar_height_dip: f32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 800,
            title: "One1mage".to_string(),
            maximized: true,
            custom_title_bar: true,
            resize_border_dip: 8.0,
            title_bar_height_dip: 50.0, // CLOSE_BUTTON_RADIUS_DIP
        }
    }
}

/// High-level window wrapper
pub struct Window {
    hwnd: HWND,
    app_window: crate::window::win32::AppWindow,
    config: WindowConfig,
}

impl Window {
    /// Create and show a new window with the given image
    pub fn show(path: &Path, config: WindowConfig) -> Result<()> {
        // Initialize DPI awareness
        dpi::init_per_monitor_dpi_awareness_v2()?;
        
        // Load image
        let image = image::open(path)
            .map_err(|error| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("no se pudo decodificar '{}': {error}", path.display()),
                )
            })?
            .into_rgba8();
        
        // Create window class and window
        let (hwnd, app_window) = win32::create_window(&config, image)?;
        
        // Run message loop
        message_loop::run_message_loop(hwnd, app_window)?;
        
        Ok(())
    }
    
    /// Get the window handle
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    
    /// Get the window config
    pub fn config(&self) -> &WindowConfig {
        &self.config
    }
}

/// Re-export key types
pub use win32::AppWindow;
pub use dpi::{init_per_monitor_dpi_awareness_v2, get_dpi_for_window};
pub use hit_test::{hit_test, close_button_contains_dip};
pub use cursor::{load_standard_cursors, StandardCursors};
pub use message_loop::run_message_loop;