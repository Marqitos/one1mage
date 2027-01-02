//! Renderer module - Direct2D/Direct3D/DirectComposition rendering
//!
//! This module provides hardware-accelerated rendering using Direct2D 1.1,
//! Direct3D 11, DXGI, and DirectComposition for smooth, high-performance
//! image display with DPI awareness.

pub mod composition;
pub mod d2d;
pub mod d3d;
pub mod dxgi;

use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0,
};
use windows::core::Result;

/// Re-export the main renderer type
pub use d2d::Direct2DRenderer;

/// Constants for renderer
pub const CLOSE_BUTTON_RADIUS_DIP: f32 = 50.0;
pub const IMAGE_MARGIN_DIP: f32 = 80.0;
/// Height of the gallery strip at the bottom (in DIPs).
pub const GALLERY_HEIGHT_DIP: f32 = 64.0;
/// Thumbnail size for neighbors in the gallery strip (in DIPs).
pub const THUMB_SIZE_DIP: f32 = 40.0;
/// Thumbnail size for the current image in the gallery strip (in DIPs).
pub const CURRENT_THUMB_SIZE_DIP: f32 = 64.0;
/// Zoom step factor per step (multiply/divide by this).
pub const ZOOM_STEP: f32 = 1.14;
/// Minimum zoom factor (fit-to-window is 1.0, can go smaller).
pub const MIN_ZOOM: f32 = 0.1;
/// Maximum zoom factor.
pub const MAX_ZOOM: f32 = 10.0;

/// Renderer configuration
#[derive(Debug, Clone)]
pub struct RendererConfig {
    /// Enable DirectComposition for independent visual tree
    pub use_composition: bool,
    /// Preferred D3D feature level
    pub feature_level: D3DFeatureLevel,
    /// Swap chain buffer count
    pub buffer_count: u32,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            use_composition: true,
            feature_level: D3DFeatureLevel::Level11_0,
            buffer_count: 2,
        }
    }
}

/// D3D feature level preference
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum D3DFeatureLevel {
    Level11_0,
    Level10_1,
    Level10_0,
}

/// Window background style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Background {
    /// Solid black at 50 % opacity.
    #[default]
    Black,
    /// Checkerboard pattern at 50 % opacity.
    Checkered,
}

impl D3DFeatureLevel {
    pub fn to_raw(self) -> windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL {
        match self {
            D3DFeatureLevel::Level11_0 => D3D_FEATURE_LEVEL_11_0,
            D3DFeatureLevel::Level10_1 => D3D_FEATURE_LEVEL_10_1,
            D3DFeatureLevel::Level10_0 => D3D_FEATURE_LEVEL_10_0,
        }
    }
}

/// High-level renderer trait for different backends
pub trait Renderer {
    /// Resize the render target
    fn resize(&mut self, width: u32, height: u32, dpi: u32) -> Result<()>;

    /// Render a frame
    fn render(&self) -> Result<()>;

    /// Update the displayed image
    fn update_image(&mut self, image: image::RgbaImage) -> Result<()>;

    /// Get current size
    fn size(&self) -> (u32, u32);

    /// Get current DPI
    fn dpi(&self) -> u32;

    /// Render a frame honoring the close-button hover state.
    /// Default delegates to `render`.
    fn render_with_hover(&self, _close_button_hovered: bool) -> Result<()> {
        self.render()
    }

    /// Switch the window status to the invalid-format text.
    /// Default is a no-op for renderers without status text.
    fn set_invalid_format(&mut self) -> Result<()> {
        Ok(())
    }

    /// Set gallery thumbnails for rendering in the bottom strip.
    /// `current` is the path of the image currently displayed (for highlighting).
    fn set_gallery_thumbnails(
        &mut self,
        _thumbnails: &[(PathBuf, Arc<RgbaImage>)],
        _current: Option<&PathBuf>,
    ) -> Result<()> {
        Ok(())
    }

    /// Set the zoom factor (1.0 = fit to window, >1.0 = zoom in, <1.0 = zoom out).
    fn set_zoom_factor(&mut self, _factor: f32) -> Result<()> {
        Ok(())
    }

    /// Zoom in by one step (multiply by zoom step).
    fn zoom_in(&mut self) -> Result<()> {
        Ok(())
    }

    /// Zoom out by one step (divide by zoom step).
    fn zoom_out(&mut self) -> Result<()> {
        Ok(())
    }

    /// Reset zoom to fit-to-window (factor 1.0) and clear pan offset.
    fn reset_zoom(&mut self) -> Result<()> {
        Ok(())
    }

    /// Pan the image by the given offset in DIPs.
    fn pan(&mut self, _dx: f32, _dy: f32) -> Result<()> {
        Ok(())
    }

    /// Get the current zoom factor.
    fn zoom_factor(&self) -> f32 {
        1.0
    }

    /// Set the window background style (black or checkered, both at 50 % opacity).
    fn set_background(&mut self, _background: Background) -> Result<()> {
        Ok(())
    }

    /// Get the current background style.
    fn background(&self) -> Background {
        Background::Black
    }

    /// Backend name for diagnostics (`Direct2DComposition`, `Direct2D`, `Gdi`).
    fn backend_name(&self) -> &'static str {
        "unknown"
    }
}

/// Factory for creating renderers with fallback support
pub struct RendererFactory;

impl RendererFactory {
    /// Try to create a Direct2D renderer, returns None if DirectX unavailable
    pub fn try_create_direct2d(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
    ) -> Result<Direct2DRenderer> {
        Self::try_create_direct2d_with_composition(hwnd, width, height, dpi, image, true)
    }

    /// Try to create a Direct2D renderer, optionally presenting through
    /// DirectComposition. Without composition the swap chain is bound
    /// directly to the HWND (true Direct2D-without-composition path).
    pub fn try_create_direct2d_with_composition(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
        use_composition: bool,
    ) -> Result<Direct2DRenderer> {
        Direct2DRenderer::new_with_composition(hwnd, width, height, dpi, image, use_composition)
    }

    /// Create a renderer with automatic fallback: Direct2D with
    /// composition, then without, then an error (the display layer
    /// adds the GDI fallback on top of this).
    pub fn create_with_fallback(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
    ) -> Result<Box<dyn Renderer>> {
        if let Ok(renderer) = Self::try_create_direct2d_with_composition(
            hwnd,
            width,
            height,
            dpi,
            image.clone(),
            true,
        ) {
            return Ok(Box::new(renderer));
        }
        if let Ok(renderer) =
            Self::try_create_direct2d_with_composition(hwnd, width, height, dpi, image, false)
        {
            return Ok(Box::new(renderer));
        }

        Err(windows::core::Error::new(
            windows::core::HRESULT(0x80004005u32 as i32),
            "No renderer available",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_config_and_feature_levels_are_exposed() {
        let config = RendererConfig::default();
        assert!(config.use_composition);
        assert_eq!(config.buffer_count, 2);
        assert_eq!(D3DFeatureLevel::Level11_0.to_raw(), D3D_FEATURE_LEVEL_11_0);
        assert_eq!(D3DFeatureLevel::Level10_1.to_raw(), D3D_FEATURE_LEVEL_10_1);
        assert_eq!(D3DFeatureLevel::Level10_0.to_raw(), D3D_FEATURE_LEVEL_10_0);
    }

    #[test]
    fn renderer_factory_returns_an_error_for_an_invalid_hwnd() {
        let image = image::RgbaImage::new(1, 1);
        assert!(
            RendererFactory::try_create_direct2d(HWND::default(), 100, 80, 96, image.clone())
                .is_err()
        );
        assert!(
            RendererFactory::create_with_fallback(HWND::default(), 100, 80, 96, image).is_err()
        );
    }
}
