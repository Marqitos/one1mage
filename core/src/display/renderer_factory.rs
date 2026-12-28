//! Renderer factory for creating renderers with fallback support

use crate::display::DisplayBackend;
use crate::display::DisplayConfig;
use crate::display::GdiRenderer;
use crate::renderer::{Renderer, RendererFactory as RendererFactoryTrait};
use image::RgbaImage;
use log::{info, warn};
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::core::Result;

/// Factory for creating renderers with automatic fallback
pub struct DisplayRendererFactory;

impl DisplayRendererFactory {
    /// Create a renderer with automatic fallback based on configuration
    pub fn create_with_fallback(
        config: &DisplayConfig,
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: RgbaImage,
    ) -> Result<Box<dyn Renderer>> {
        let start = Instant::now();

        if config.force_software {
            info!("Backend: forzando renderizado por software (GDI)");
            return Ok(Box::new(GdiRenderer::new(hwnd, width, height, dpi, image)?));
        }

        // Try Direct2D with Composition first
        if matches!(
            config.preferred_backend,
            DisplayBackend::Direct2DComposition
        ) {
            info!("Backend: intentando Direct2D con DirectComposition...");
            if let Ok(renderer) = RendererFactoryTrait::try_create_direct2d_with_composition(
                hwnd,
                width,
                height,
                dpi,
                image.clone(),
                true,
            ) {
                info!(
                    "Backend: Direct2D con DirectComposition creado en {:?}",
                    start.elapsed()
                );
                return Ok(Box::new(renderer));
            }
            warn!("Backend: Direct2D con DirectComposition no disponible, intentando fallback...");
        }

        // Try Direct2D without Composition
        if matches!(
            config.preferred_backend,
            DisplayBackend::Direct2D | DisplayBackend::Direct2DComposition
        ) {
            info!("Backend: intentando Direct2D sin DirectComposition...");
            if let Ok(renderer) = RendererFactoryTrait::try_create_direct2d_with_composition(
                hwnd,
                width,
                height,
                dpi,
                image.clone(),
                false,
            ) {
                info!("Backend: Direct2D creado en {:?}", start.elapsed());
                return Ok(Box::new(renderer));
            }
            warn!("Backend: Direct2D no disponible, intentando GDI...");
        }

        // Fallback to GDI
        info!("Backend: usando fallback GDI/GDI+");
        Ok(Box::new(GdiRenderer::new(hwnd, width, height, dpi, image)?))
    }

    /// Detect which backend would be used based on configuration
    pub fn detect_backend(config: &DisplayConfig) -> DisplayBackend {
        if config.force_software {
            DisplayBackend::Gdi
        } else {
            DisplayBackend::Direct2DComposition
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::win32::create_test_window;

    #[test]
    fn force_software_creates_a_gdi_renderer() {
        let config = DisplayConfig {
            force_software: true,
            ..DisplayConfig::default()
        };

        let test_window = create_test_window();
        let hwnd = test_window.hwnd();
        let renderer = DisplayRendererFactory::create_with_fallback(
            &config,
            hwnd,
            100,
            80,
            96,
            RgbaImage::new(1, 1),
        )
        .unwrap();

        assert_eq!(renderer.size(), (100, 80));
        assert_eq!(renderer.dpi(), 96);
    }

    #[test]
    fn force_software_rejects_an_invalid_hwnd() {
        let config = DisplayConfig {
            force_software: true,
            ..DisplayConfig::default()
        };

        assert!(
            DisplayRendererFactory::create_with_fallback(
                &config,
                HWND::default(),
                100,
                80,
                96,
                RgbaImage::new(1, 1),
            )
            .is_err()
        );
    }

    #[test]
    fn preferred_gdi_backend_creates_a_gdi_renderer() {
        let config = DisplayConfig {
            preferred_backend: DisplayBackend::Gdi,
            ..DisplayConfig::default()
        };
        let test_window = create_test_window();
        let hwnd = test_window.hwnd();

        let renderer = DisplayRendererFactory::create_with_fallback(
            &config,
            hwnd,
            100,
            80,
            96,
            RgbaImage::new(1, 1),
        )
        .unwrap();

        assert_eq!(renderer.size(), (100, 80));
        assert_eq!(renderer.backend_name(), "Gdi");
        assert_eq!(config.preferred_backend, DisplayBackend::Gdi);
    }

    #[test]
    fn preferred_direct2d_backend_creates_direct2d_without_composition() {
        let config = DisplayConfig {
            preferred_backend: DisplayBackend::Direct2D,
            ..DisplayConfig::default()
        };
        let test_window = create_test_window();
        let hwnd = test_window.hwnd();
        let (width, height) = crate::window::win32::client_size(hwnd).unwrap();

        let renderer = DisplayRendererFactory::create_with_fallback(
            &config,
            hwnd,
            width,
            height,
            96,
            RgbaImage::new(1, 1),
        )
        .unwrap();

        assert_eq!(renderer.backend_name(), "Direct2D");
    }

    #[test]
    fn preferred_composition_backend_creates_direct2d_composition() {
        let config = DisplayConfig {
            preferred_backend: DisplayBackend::Direct2DComposition,
            ..DisplayConfig::default()
        };
        let test_window = create_test_window();
        let hwnd = test_window.hwnd();
        let (width, height) = crate::window::win32::client_size(hwnd).unwrap();

        let renderer = DisplayRendererFactory::create_with_fallback(
            &config,
            hwnd,
            width,
            height,
            96,
            RgbaImage::new(1, 1),
        )
        .unwrap();

        assert_eq!(renderer.backend_name(), "Direct2DComposition");
    }
}
