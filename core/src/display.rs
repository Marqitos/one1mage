//! Display module - Renderer abstraction with Direct2D and GDI fallback
//!
//! This module provides a unified interface for rendering images with
//! automatic fallback from Direct2D (hardware accelerated) to GDI (software).
//!
//! The renderer selection priority:
//! 1. Direct2D 1.1 with DirectComposition (best performance, per-monitor DPI)
//! 2. Direct2D 1.1 without DirectComposition (good performance)
//! 3. GDI/GDI+ (fallback, works everywhere)

use crate::renderer::{Renderer, RendererFactory};
use crate::window::WindowConfig;
use std::path::Path;
use windows::Win32::Foundation::HWND;
use windows::core::Result;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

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

/// High-level display manager with automatic renderer fallback
pub struct Display {
    config: DisplayConfig,
    renderer: Option<Box<dyn Renderer>>,
    backend_used: Option<DisplayBackend>,
}

impl Display {
    /// Create a new display manager
    pub fn new(config: DisplayConfig) -> Self {
        println!("Display: Inicializando gestor de visualización...");
        println!("Display: Backend preferido: {:?}", config.preferred_backend);
        
        Self {
            config,
            renderer: None,
            backend_used: None,
        }
    }
    
    /// Create with default configuration
    pub fn default() -> Self {
        Self::new(DisplayConfig::default())
    }
    
    /// Show an image in a window with automatic renderer selection
    pub fn show_image(&mut self, image_path: &Path) -> Result<()> {
        // Load image
        let image = image::open(image_path)
            .map_err(|error| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("no se pudo decodificar '{}': {error}", image_path.display()),
                )
            })?
            .into_rgba8();
        
        // Initialize DPI awareness
        crate::window::dpi::init_per_monitor_dpi_awareness_v2()?;
        
        // Create window
        let (hwnd, mut app_window) = crate::window::win32::create_window(
            &self.config.window,
            image.clone(),
        )?;
        
        // Try to create renderer with fallback
        let (width, height) = crate::window::win32::client_size(hwnd)?;
        let dpi = crate::window::dpi::get_dpi_for_window(hwnd);
        
        self.renderer = Self::create_renderer_with_fallback(
                    &self.config,
            hwnd,
            width.max(1),
            height.max(1),
            dpi,
            image,
            self.config.force_software,
        )?;
        
        // Determine which backend was used
        self.backend_used = Some(self.detect_backend());
        
        println!("Display: Usando backend: {:?}", self.backend_used.unwrap());
        
        // Show window
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd,
                if self.config.window.maximized { 
                    windows::Win32::UI::WindowsAndMessaging::SW_SHOWMAXIMIZED 
                } else { 
                    SW_SHOW
                }
            );
        }
        
        // Run message loop
        crate::window::message_loop::run_message_loop(hwnd, app_window)?;
        
        Ok(())
    }
    
    /// Create renderer with automatic fallback
    fn create_renderer_with_fallback(
            config: &DisplayConfig,
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
        force_software: bool,
    ) -> Result<Option<Box<dyn Renderer>>> {
        if force_software {
            println!("Display: Forzando renderizado por software (GDI)");
            return Ok(Some(Box::new(GdiRenderer::new(hwnd, width, height, dpi, image)?)));
        }
        
        // Try Direct2D with Composition first
            if matches!(config.preferred_backend, DisplayBackend::Direct2DComposition) {
            println!("Display: Intentando Direct2D con DirectComposition...");
            if let Ok(renderer) = RendererFactory::try_create_direct2d(hwnd, width, height, dpi, image.clone()) {
                println!("Display: Direct2D con DirectComposition creado exitosamente");
                return Ok(Some(Box::new(renderer)));
            }
            println!("Display: Direct2D con DirectComposition no disponible, intentando fallback...");
        }
        
        // Try Direct2D without Composition
            if matches!(config.preferred_backend, DisplayBackend::Direct2D | DisplayBackend::Direct2DComposition) {
            println!("Display: Intentando Direct2D sin DirectComposition...");
            // For now, same as above - in future could create without composition
            if let Ok(renderer) = RendererFactory::try_create_direct2d(hwnd, width, height, dpi, image.clone()) {
                println!("Display: Direct2D creado exitosamente");
                return Ok(Some(Box::new(renderer)));
            }
            println!("Display: Direct2D no disponible, intentando GDI...");
        }
        
        // Fallback to GDI
        println!("Display: Usando fallback GDI/GDI+");
        Ok(Some(Box::new(GdiRenderer::new(hwnd, width, height, dpi, image)?)))
    }
    
    fn detect_backend(&self) -> DisplayBackend {
        // In a real implementation, we'd check the actual renderer type
        // For now, return based on what we tried
        if !self.config.force_software {
            DisplayBackend::Direct2DComposition
        } else {
            DisplayBackend::Gdi
        }
    }
    
    /// Get the backend that was actually used
    pub fn backend_used(&self) -> Option<DisplayBackend> {
        self.backend_used
    }
    
    /// Check if hardware acceleration is active
    pub fn is_hardware_accelerated(&self) -> bool {
        matches!(self.backend_used, Some(DisplayBackend::Direct2DComposition | DisplayBackend::Direct2D))
    }
}

/// GDI/GDI+ software renderer (fallback)
pub struct GdiRenderer {
    hwnd: HWND,
    width: u32,
    height: u32,
    dpi: u32,
    image: image::RgbaImage,
    // GDI resources would go here
}

impl GdiRenderer {
    /// Create a new GDI renderer
    pub fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
    ) -> Result<Self> {
        println!("GdiRenderer: Creando renderer GDI ({}x{} @ {} DPI)", width, height, dpi);
        Ok(Self {
            hwnd,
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
        println!("GdiRenderer: Redimensionando a {}x{} @ {} DPI", width, height, dpi);
        self.width = width;
        self.height = height;
        self.dpi = dpi;
        Ok(())
    }
    
    fn render(&self) -> Result<()> {
        // In a real implementation, this would use GDI/GDI+ to draw
        // For now, just log
        println!("GdiRenderer: Renderizando frame ({}x{})", self.width, self.height);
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

    #[test]
    fn display_config_default() {
        let config = DisplayConfig::default();
        assert_eq!(config.preferred_backend, DisplayBackend::Direct2DComposition);
        assert!(!config.force_software);
    }

    #[test]
    fn display_backend_variants() {
        let _ = DisplayBackend::Direct2DComposition;
        let _ = DisplayBackend::Direct2D;
        let _ = DisplayBackend::Gdi;
    }
}
