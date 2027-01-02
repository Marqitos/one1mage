//! Direct2D 1.1 renderer implementation
//!
//! Provides hardware-accelerated 2D rendering using Direct2D 1.1 with
//! Direct3D 11 interop and DirectComposition for independent visual tree.

use image::RgbaImage;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::sync::Arc;
use windows::{
    Win32::{
        Foundation::{BOOL, HWND},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED,
                    D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE,
                D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
                D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1CreateDevice, ID2D1Bitmap1,
                ID2D1Device, ID2D1DeviceContext, ID2D1Image, ID2D1SolidColorBrush,
                ID2D1StrokeStyle,
            },
            Direct3D::{
                D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_11_0,
            },
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext,
            },
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFontCollection,
                IDWriteTextFormat,
            },
            Dxgi::{
                Common::{
                    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_ALPHA_MODE_UNSPECIFIED,
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
                },
                CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
                DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGIOutput,
                IDXGISurface, IDXGISwapChain1,
            },
        },
    },
    core::{Interface, w},
};

use super::{
    Background, CLOSE_BUTTON_RADIUS_DIP, CURRENT_THUMB_SIZE_DIP, GALLERY_HEIGHT_DIP,
    IMAGE_MARGIN_DIP, MAX_ZOOM, MIN_ZOOM, THUMB_SIZE_DIP, ZOOM_STEP,
};

/// Zoom and pan state for the displayed image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomState {
    /// Current zoom factor (1.0 = fit to window).
    pub factor: f32,
    /// Horizontal pan offset in DIPs from the center of the image area.
    pub offset_x: f32,
    /// Vertical pan offset in DIPs from the center of the image area.
    pub offset_y: f32,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            factor: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

/// Direct2D renderer with DirectComposition integration
pub struct Direct2DRenderer {
    _d3d_device: ID3D11Device,
    _d3d_context: ID3D11DeviceContext,
    _d2d_device: ID2D1Device,
    context: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    use_composition: bool,
    _composition_device: Option<IDCompositionDevice>,
    _composition_target: Option<IDCompositionTarget>,
    _visual: Option<IDCompositionVisual>,
    _target_bitmap: Option<ID2D1Bitmap1>,
    image_bitmap: ID2D1Bitmap1,
    image_width: u32,
    image_height: u32,
    close_button_brush: ID2D1SolidColorBrush,
    foreground_brush: ID2D1SolidColorBrush,
    gallery_brush: ID2D1SolidColorBrush,
    width: u32,
    height: u32,
    dpi: u32,
    close_button_hovered: bool,
    status: WindowStatus,
    text_format: IDWriteTextFormat,
    /// Gallery thumbnails: (path, image) pairs for rendering in the bottom strip.
    gallery_thumbnails: Vec<(PathBuf, Arc<RgbaImage>)>,
    /// Path of the currently displayed image (for highlighting in the gallery).
    gallery_current: Option<PathBuf>,
    /// Zoom and pan state.
    zoom: ZoomState,
    /// Window background style.
    background: Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowStatus {
    Loading,
    Image,
    InvalidFormat,
}

impl WindowStatus {
    fn text(self) -> &'static str {
        match self {
            Self::Loading => "Cargando...",
            Self::Image => "",
            Self::InvalidFormat => "El formato del archivo no es válido",
        }
    }
}

impl Direct2DRenderer {
    /// Create a new Direct2D renderer for the given window
    pub fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
    ) -> windows::core::Result<Self> {
        Self::new_with_composition(hwnd, width, height, dpi, image, true)
    }

    /// Create a Direct2D renderer, presenting through DirectComposition
    /// (`use_composition = true`) or directly on the HWND swap chain.
    pub fn new_with_composition(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        image: image::RgbaImage,
        use_composition: bool,
    ) -> windows::core::Result<Self> {
        let image_width = image.width();
        let image_height = image.height();
        let pitch = image_width.checked_mul(4).ok_or_else(|| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80070057u32 as i32),
                "image row exceeds Direct2D's pitch limit",
            )
        })?;
        let image_pixels = premultiplied_bgra_pixels(image.as_raw());
        let feature_levels = [
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let mut d3d_device = None;
        let mut d3d_context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                Some(&mut d3d_context),
            )?;
        }
        let d3d_device = d3d_device.ok_or_else(windows::core::Error::from_win32)?;
        let d3d_context = d3d_context.ok_or_else(windows::core::Error::from_win32)?;
        let dxgi_device: IDXGIDevice = d3d_device.cast()?;
        let d2d_device: ID2D1Device = unsafe { D2D1CreateDevice(&dxgi_device, None) }?;
        let context = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }?;
        let swap_chain_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: BOOL(0),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        let (swap_chain, composition_device, composition_target, visual) = if use_composition {
            let swap_chain = unsafe {
                factory.CreateSwapChainForComposition(
                    &d3d_device,
                    &swap_chain_desc,
                    None::<&IDXGIOutput>,
                )
            }?;
            let composition_device: IDCompositionDevice =
                unsafe { DCompositionCreateDevice(&dxgi_device) }?;
            let composition_target =
                unsafe { composition_device.CreateTargetForHwnd(hwnd, BOOL(1)) }?;
            let visual = unsafe { composition_device.CreateVisual() }?;
            unsafe {
                visual.SetContent(&swap_chain)?;
                composition_target.SetRoot(&visual)?;
                composition_device.Commit()?;
            }
            (
                swap_chain,
                Some(composition_device),
                Some(composition_target),
                Some(visual),
            )
        } else {
            // Presentation directly on the HWND: no DirectComposition
            // device, target or visual tree is involved at all.
            let mut hwnd_swap_chain_desc = swap_chain_desc;
            hwnd_swap_chain_desc.AlphaMode = DXGI_ALPHA_MODE_UNSPECIFIED;
            let swap_chain = unsafe {
                factory.CreateSwapChainForHwnd(
                    &d3d_device,
                    hwnd,
                    &hwnd_swap_chain_desc,
                    None,
                    None::<&IDXGIOutput>,
                )
            }?;
            (swap_chain, None, None, None)
        };

        let target_bitmap = create_target_bitmap(&context, &swap_chain, dpi)?;
        unsafe {
            context.SetTarget(&target_bitmap);
            context.SetDpi(dpi as f32, dpi as f32);
        }
        let image_properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let image_bitmap = unsafe {
            context.CreateBitmap(
                D2D_SIZE_U {
                    width: image_width,
                    height: image_height,
                },
                Some(image_pixels.as_ptr().cast()),
                pitch,
                &image_properties,
            )
        }?;
        let close_button_brush = unsafe {
            context.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0x1d as f32 / 255.0,
                    g: 0x1d as f32 / 255.0,
                    b: 0x1d as f32 / 255.0,
                    a: 1.0,
                },
                None,
            )
        }?;
        let foreground_brush = unsafe {
            context.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0.94,
                    g: 0.94,
                    b: 0.94,
                    a: 1.0,
                },
                None,
            )
        }?;
        let gallery_brush = unsafe {
            context.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0x1d as f32 / 255.0,
                    g: 0x1d as f32 / 255.0,
                    b: 0x1d as f32 / 255.0,
                    a: 1.0,
                },
                None,
            )
        }?;
        let text_format = Self::create_text_format()?;

        Ok(Self {
            _d3d_device: d3d_device,
            _d3d_context: d3d_context,
            _d2d_device: d2d_device,
            context,
            swap_chain,
            use_composition,
            _composition_device: composition_device,
            _composition_target: composition_target,
            _visual: visual,
            _target_bitmap: Some(target_bitmap),
            image_bitmap,
            image_width,
            image_height,
            close_button_brush,
            foreground_brush,
            gallery_brush,
            width,
            height,
            dpi,
            close_button_hovered: false,
            status: WindowStatus::Loading,
            text_format,
            gallery_thumbnails: Vec::new(),
            gallery_current: None,
            zoom: ZoomState::default(),
            background: Background::default(),
        })
    }

    /// Update the displayed image
    pub fn update_image(&mut self, image: image::RgbaImage) -> windows::core::Result<()> {
        let image_width = image.width();
        let image_height = image.height();
        let pitch = image_width.checked_mul(4).ok_or_else(|| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80070057u32 as i32),
                "image row exceeds Direct2D's pitch limit",
            )
        })?;
        let image_pixels = premultiplied_bgra_pixels(image.as_raw());

        let image_properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let image_bitmap = unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U {
                    width: image_width,
                    height: image_height,
                },
                Some(image_pixels.as_ptr().cast()),
                pitch,
                &image_properties,
            )
        }?;

        self.image_bitmap = image_bitmap;
        self.image_width = image_width;
        self.image_height = image_height;
        self.status = WindowStatus::Image;
        // Reset zoom and pan when a new image is loaded.
        self.zoom = ZoomState::default();

        // Re-render with the new image
        self.render(self.close_button_hovered)
    }

    /// Resize the renderer's swap chain and target bitmap
    pub fn resize(
        &mut self,
        width: u32,
        height: u32,
        dpi: u32,
        close_button_hovered: bool,
    ) -> windows::core::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        if self.width != width || self.height != height {
            unsafe {
                self.context.SetTarget(None::<&ID2D1Image>);
            }
            self._target_bitmap = None;
            unsafe {
                self.swap_chain.ResizeBuffers(
                    0,
                    width,
                    height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            let target_bitmap = create_target_bitmap(&self.context, &self.swap_chain, dpi)?;
            unsafe {
                self.context.SetTarget(&target_bitmap);
            }
            self._target_bitmap = Some(target_bitmap);
            self.width = width;
            self.height = height;
        }
        if self.dpi != dpi {
            unsafe {
                self.context.SetDpi(dpi as f32, dpi as f32);
            }
            self.dpi = dpi;
        }
        self.render(close_button_hovered)
    }

    /// Render a frame
    pub fn render(&self, close_button_hovered: bool) -> windows::core::Result<()> {
        let scale = 96.0 / self.dpi.max(1) as f32;
        let width_dip = self.width as f32 * scale;
        let height_dip = self.height as f32 * scale;
        let background_color = if close_button_hovered {
            D2D1_COLOR_F {
                r: 0xcc as f32 / 255.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            }
        } else {
            D2D1_COLOR_F {
                r: 0x1d as f32 / 255.0,
                g: 0x1d as f32 / 255.0,
                b: 0x1d as f32 / 255.0,
                a: 1.0,
            }
        };

        unsafe {
            self.close_button_brush.SetColor(&background_color);
            self.context.BeginDraw();
            draw_background(
                &self.context,
                self.background,
                width_dip,
                height_dip,
                &self.foreground_brush,
            );
            match self.status {
                WindowStatus::Loading | WindowStatus::InvalidFormat => {
                    Self::draw_status_text(
                        &self.context,
                        &self.text_format,
                        &self.foreground_brush,
                        width_dip,
                        height_dip,
                        self.status.text(),
                    );
                }
                WindowStatus::Image => {
                    // Image area excludes the gallery strip at the bottom.
                    let image_height_dip = height_dip - GALLERY_HEIGHT_DIP;
                    if let Some(destination) = image_destination_rect(
                        width_dip,
                        image_height_dip,
                        self.image_width,
                        self.image_height,
                        self.zoom.factor,
                        self.zoom.offset_x,
                        self.zoom.offset_y,
                    ) {
                        self.context.DrawBitmap(
                            &self.image_bitmap,
                            Some(&destination),
                            1.0,
                            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                            None,
                            None,
                        );
                    }
                    draw_gallery_strip(
                        &self.context,
                        width_dip,
                        height_dip,
                        &self.gallery_brush,
                        &self.foreground_brush,
                        &self.gallery_thumbnails,
                        self.gallery_current.as_ref(),
                    );
                }
            }
            draw_close_button(
                &self.context,
                &self.close_button_brush,
                &self.foreground_brush,
                width_dip,
            );
            self.context.EndDraw(None, None)?;
            self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;
        }

        Ok(())
    }

    pub fn set_invalid_format(&mut self) -> windows::core::Result<()> {
        self.status = WindowStatus::InvalidFormat;
        self.render(self.close_button_hovered)
    }

    /// Set gallery thumbnails for rendering in the bottom strip.
    pub fn set_gallery_thumbnails(
        &mut self,
        thumbnails: &[(PathBuf, Arc<RgbaImage>)],
        current: Option<&PathBuf>,
    ) -> windows::core::Result<()> {
        self.gallery_thumbnails = thumbnails.to_vec();
        self.gallery_current = current.cloned();
        self.render(self.close_button_hovered)
    }

    /// Set the zoom factor (1.0 = fit to window).
    pub fn set_zoom_factor(&mut self, factor: f32) -> windows::core::Result<()> {
        self.zoom.factor = factor.clamp(MIN_ZOOM, MAX_ZOOM);
        self.render(self.close_button_hovered)
    }

    /// Zoom in by one step (multiply by ZOOM_STEP).
    pub fn zoom_in(&mut self) -> windows::core::Result<()> {
        self.zoom.factor = (self.zoom.factor * ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        self.render(self.close_button_hovered)
    }

    /// Zoom out by one step (divide by ZOOM_STEP).
    pub fn zoom_out(&mut self) -> windows::core::Result<()> {
        self.zoom.factor = (self.zoom.factor / ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        self.render(self.close_button_hovered)
    }

    /// Reset zoom to fit-to-window (factor 1.0) and clear pan offset.
    pub fn reset_zoom(&mut self) -> windows::core::Result<()> {
        self.zoom = ZoomState::default();
        self.render(self.close_button_hovered)
    }

    /// Pan the image by the given offset in DIPs.
    pub fn pan(&mut self, dx: f32, dy: f32) -> windows::core::Result<()> {
        self.zoom.offset_x += dx;
        self.zoom.offset_y += dy;
        self.render(self.close_button_hovered)
    }

    /// Set the window background style.
    pub fn set_background(&mut self, background: Background) -> windows::core::Result<()> {
        self.background = background;
        self.render(self.close_button_hovered)
    }

    /// Get current size in pixels
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn create_text_format() -> windows::core::Result<IDWriteTextFormat> {
        let factory: windows::Win32::Graphics::DirectWrite::IDWriteFactory =
            // SAFETY: DWriteCreateFactory returns a new shared factory owned here.
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        let text_format = unsafe {
            // SAFETY: The factory is valid and the font name and locale are static UTF-16 strings.
            factory.CreateTextFormat(
                w!("Segoe UI"),
                None::<&IDWriteFontCollection>,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                24.0,
                w!("es-ES"),
            )
        }?;
        unsafe {
            // SAFETY: The text format is valid and owned by this renderer.
            text_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        }
        unsafe {
            // SAFETY: The text format is valid and owned by this renderer.
            text_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        }
        unsafe {
            // SAFETY: The text format is valid and owned by this renderer.
            text_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        }
        Ok(text_format)
    }

    fn draw_status_text(
        context: &ID2D1DeviceContext,
        text_format: &IDWriteTextFormat,
        brush: &ID2D1SolidColorBrush,
        width: f32,
        height: f32,
        text: &str,
    ) {
        let text = text.encode_utf16().collect::<Vec<_>>();
        let rect = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: width,
            bottom: height,
        };
        unsafe {
            // SAFETY: The context, format, brush, and rectangle are valid for this draw call.
            context.DrawText(
                &text,
                text_format,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Get current DPI
    pub fn dpi(&self) -> u32 {
        self.dpi
    }
}

impl super::Renderer for Direct2DRenderer {
    fn resize(&mut self, width: u32, height: u32, dpi: u32) -> windows::core::Result<()> {
        // Default to not hovered for trait implementation
        self.resize(width, height, dpi, false)
    }

    fn render(&self) -> windows::core::Result<()> {
        // Default to not hovered for trait implementation
        self.render(false)
    }

    fn update_image(&mut self, image: image::RgbaImage) -> windows::core::Result<()> {
        Direct2DRenderer::update_image(self, image)
    }

    fn size(&self) -> (u32, u32) {
        self.size()
    }

    fn dpi(&self) -> u32 {
        self.dpi()
    }

    fn render_with_hover(&self, close_button_hovered: bool) -> windows::core::Result<()> {
        self.render(close_button_hovered)
    }

    fn set_invalid_format(&mut self) -> windows::core::Result<()> {
        Direct2DRenderer::set_invalid_format(self)
    }

    fn set_gallery_thumbnails(
        &mut self,
        thumbnails: &[(PathBuf, Arc<RgbaImage>)],
        current: Option<&PathBuf>,
    ) -> windows::core::Result<()> {
        Direct2DRenderer::set_gallery_thumbnails(self, thumbnails, current)
    }

    fn set_zoom_factor(&mut self, factor: f32) -> windows::core::Result<()> {
        Direct2DRenderer::set_zoom_factor(self, factor)
    }

    fn zoom_in(&mut self) -> windows::core::Result<()> {
        Direct2DRenderer::zoom_in(self)
    }

    fn zoom_out(&mut self) -> windows::core::Result<()> {
        Direct2DRenderer::zoom_out(self)
    }

    fn reset_zoom(&mut self) -> windows::core::Result<()> {
        Direct2DRenderer::reset_zoom(self)
    }

    fn pan(&mut self, dx: f32, dy: f32) -> windows::core::Result<()> {
        Direct2DRenderer::pan(self, dx, dy)
    }

    fn zoom_factor(&self) -> f32 {
        self.zoom.factor
    }

    fn set_background(&mut self, background: Background) -> windows::core::Result<()> {
        Direct2DRenderer::set_background(self, background)
    }

    fn background(&self) -> Background {
        self.background
    }

    fn backend_name(&self) -> &'static str {
        if self.use_composition {
            "Direct2DComposition"
        } else {
            "Direct2D"
        }
    }
}

/// Create a target bitmap from the swap chain
fn create_target_bitmap(
    context: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    dpi: u32,
) -> windows::core::Result<ID2D1Bitmap1> {
    let surface: IDXGISurface = unsafe { swap_chain.GetBuffer(0) }?;
    let properties = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi as f32,
        dpiY: dpi as f32,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: ManuallyDrop::new(None),
    };
    unsafe { context.CreateBitmapFromDxgiSurface(&surface, Some(&properties)) }
}

/// Convert RGBA pixels to premultiplied BGRA for Direct2D
fn premultiplied_bgra_pixels(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for &[red, green, blue, alpha] in rgba.as_chunks::<4>().0 {
        let alpha = alpha as u16;
        let premultiply = |channel: u8| ((channel as u16 * alpha + 127) / 255) as u8;
        bgra.extend_from_slice(&[
            premultiply(blue),
            premultiply(green),
            premultiply(red),
            alpha as u8,
        ]);
    }
    bgra
}

/// Calculate the destination rectangle for the image (centered, scaled to fit with margins).
///
/// `zoom` multiplies the fit-to-window size (1.0 = fit, >1.0 = zoom in).
/// `offset_x`/`offset_y` pan the image in DIPs from its centered position.
fn image_destination_rect(
    window_width_dip: f32,
    window_height_dip: f32,
    image_width: u32,
    image_height: u32,
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
) -> Option<D2D_RECT_F> {
    if image_width == 0 || image_height == 0 {
        return None;
    }

    let available_width = window_width_dip - IMAGE_MARGIN_DIP * 2.0;
    let available_height = window_height_dip - IMAGE_MARGIN_DIP * 2.0;
    if available_width <= 0.0 || available_height <= 0.0 {
        return None;
    }

    let scale = (available_width / image_width as f32)
        .min(available_height / image_height as f32)
        .min(1.0)
        * zoom;
    let width = image_width as f32 * scale;
    let height = image_height as f32 * scale;
    let left = (window_width_dip - width) / 2.0 + offset_x;
    let top = (window_height_dip - height) / 2.0 + offset_y;
    Some(D2D_RECT_F {
        left,
        top,
        right: left + width,
        bottom: top + height,
    })
}

/// Draw the window background at 50 % opacity.
///
/// `Background::Black` fills the entire area with solid black at 50 % alpha.
/// `Background::Checkered` draws a checkerboard pattern (alternating 20 DIP
/// squares) at 50 % alpha over a transparent base.
fn draw_background(
    context: &ID2D1DeviceContext,
    background: Background,
    width_dip: f32,
    height_dip: f32,
    foreground_brush: &ID2D1SolidColorBrush,
) {
    let checker_size = 20.0; // DIPs per square
    let alpha = 0.5;

    match background {
        Background::Black => unsafe {
            foreground_brush.SetColor(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: alpha,
            });
            context.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: width_dip,
                    bottom: height_dip,
                },
                foreground_brush,
            );
        },
        Background::Checkered => {
            let rows = (height_dip / checker_size).ceil() as i32;
            let cols = (width_dip / checker_size).ceil() as i32;
            for row in 0..rows {
                for col in 0..cols {
                    let is_dark = (row + col) % 2 == 0;
                    if !is_dark {
                        continue;
                    }
                    let left = col as f32 * checker_size;
                    let top = row as f32 * checker_size;
                    let right = (left + checker_size).min(width_dip);
                    let bottom = (top + checker_size).min(height_dip);
                    unsafe {
                        foreground_brush.SetColor(&D2D1_COLOR_F {
                            r: 0.5,
                            g: 0.5,
                            b: 0.5,
                            a: alpha,
                        });
                        context.FillRectangle(
                            &D2D_RECT_F {
                                left,
                                top,
                                right,
                                bottom,
                            },
                            foreground_brush,
                        );
                    }
                }
            }
        }
    }
}

/// Draw the close button (quarter circle with X)
fn draw_close_button(
    context: &ID2D1DeviceContext,
    background_brush: &ID2D1SolidColorBrush,
    foreground_brush: &ID2D1SolidColorBrush,
    width: f32,
) {
    let icon_center = CLOSE_BUTTON_RADIUS_DIP * 0.42;
    unsafe {
        context.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: width, y: 0.0 },
                radiusX: CLOSE_BUTTON_RADIUS_DIP,
                radiusY: CLOSE_BUTTON_RADIUS_DIP,
            },
            background_brush,
        );
        context.DrawLine(
            D2D_POINT_2F {
                x: width - icon_center - 5.0,
                y: icon_center - 5.0,
            },
            D2D_POINT_2F {
                x: width - icon_center + 5.0,
                y: icon_center + 5.0,
            },
            foreground_brush,
            1.8,
            None::<&windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>,
        );
        context.DrawLine(
            D2D_POINT_2F {
                x: width - icon_center + 5.0,
                y: icon_center - 5.0,
            },
            D2D_POINT_2F {
                x: width - icon_center - 5.0,
                y: icon_center + 5.0,
            },
            foreground_brush,
            1.8,
            None::<&windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>,
        );
    }
}

/// Draw the gallery strip at the bottom of the window.
///
/// Draws a background bar of `GALLERY_HEIGHT_DIP` height, then lays out
/// thumbnails left-to-right: the current image at `CURRENT_THUMB_SIZE_DIP`
/// centered, neighbors at `THUMB_SIZE_DIP` on each side, as many as fit.
/// The current thumbnail gets a border to distinguish it.
fn draw_gallery_strip(
    context: &ID2D1DeviceContext,
    width_dip: f32,
    height_dip: f32,
    background_brush: &ID2D1SolidColorBrush,
    foreground_brush: &ID2D1SolidColorBrush,
    thumbnails: &[(PathBuf, Arc<RgbaImage>)],
    current: Option<&PathBuf>,
) {
    if thumbnails.is_empty() {
        return;
    }

    let gallery_top = height_dip - GALLERY_HEIGHT_DIP;
    // Background bar
    unsafe {
        context.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: gallery_top,
                right: width_dip,
                bottom: height_dip,
            },
            background_brush,
        );
    }

    // Layout: current image centered at CURRENT_THUMB_SIZE_DIP,
    // neighbors at THUMB_SIZE_DIP on each side, as many as fit.
    let current_size = CURRENT_THUMB_SIZE_DIP;
    let neighbor_size = THUMB_SIZE_DIP;
    let spacing = 8.0; // DIPs between thumbnails

    let current_index = current.and_then(|c| thumbnails.iter().position(|(p, _)| p == c));

    // Compute total width needed for all thumbnails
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

    let start_x = ((width_dip - total_width) / 2.0).max(0.0);
    let mut x = start_x;

    for (i, (_path, image)) in thumbnails.iter().enumerate() {
        let is_current = current_index == Some(i);
        let size = if is_current {
            current_size
        } else {
            neighbor_size
        };
        let rect = D2D_RECT_F {
            left: x,
            top: gallery_top + (GALLERY_HEIGHT_DIP - size) / 2.0,
            right: x + size,
            bottom: gallery_top + (GALLERY_HEIGHT_DIP + size) / 2.0,
        };

        // Create a bitmap from the thumbnail image
        let bitmap = create_bitmap_from_rgba(context, image);
        if let Ok(bitmap) = bitmap {
            unsafe {
                context.DrawBitmap(
                    &bitmap,
                    Some(&rect),
                    1.0,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
        }

        // Draw border around current thumbnail
        if is_current {
            unsafe {
                context.DrawRectangle(&rect, foreground_brush, 2.0, None::<&ID2D1StrokeStyle>);
            }
        }

        x += size + spacing;
    }
}

/// Create a Direct2D bitmap from an RgbaImage
fn create_bitmap_from_rgba(
    context: &ID2D1DeviceContext,
    image: &RgbaImage,
) -> windows::core::Result<ID2D1Bitmap1> {
    let width = image.width();
    let height = image.height();
    let pitch = width.checked_mul(4).ok_or_else(|| {
        windows::core::Error::new(
            windows::core::HRESULT(0x80070057u32 as i32),
            "image row exceeds Direct2D's pitch limit",
        )
    })?;
    let pixels = premultiplied_bgra_pixels(image.as_raw());
    let properties = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: ManuallyDrop::new(None),
    };
    unsafe {
        context.CreateBitmap(
            D2D_SIZE_U { width, height },
            Some(pixels.as_ptr().cast()),
            pitch,
            &properties,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_is_downscaled_to_the_margin_bounded_area_and_centered() {
        let destination = image_destination_rect(1000.0, 800.0, 1600, 1200, 1.0, 0.0, 0.0).unwrap();

        let actual = [
            destination.left,
            destination.top,
            destination.right,
            destination.bottom,
        ];
        let expected = [80.0, 85.0, 920.0, 715.0];
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 0.001);
        }
    }

    #[test]
    fn image_smaller_than_the_available_area_keeps_its_native_size() {
        let destination = image_destination_rect(1000.0, 800.0, 200, 100, 1.0, 0.0, 0.0).unwrap();

        assert_eq!(
            (
                destination.left,
                destination.top,
                destination.right,
                destination.bottom
            ),
            (400.0, 350.0, 600.0, 450.0)
        );
    }

    #[test]
    fn rgba_pixels_are_converted_to_premultiplied_bgra() {
        assert_eq!(
            premultiplied_bgra_pixels(&[255, 128, 64, 128, 11, 22, 33, 0]),
            [32, 64, 128, 128, 0, 0, 0, 0]
        );
    }

    #[test]
    fn image_destination_rect_rejects_invalid_dimensions_and_too_small_areas() {
        assert!(image_destination_rect(100.0, 100.0, 0, 10, 1.0, 0.0, 0.0).is_none());
        assert!(image_destination_rect(100.0, 100.0, 10, 0, 1.0, 0.0, 0.0).is_none());
        assert!(image_destination_rect(100.0, 100.0, 10, 10, 1.0, 0.0, 0.0).is_none());
    }

    #[test]
    fn direct2d_new_returns_an_error_for_an_invalid_hwnd() {
        let result =
            Direct2DRenderer::new(HWND::default(), 100, 80, 96, image::RgbaImage::new(1, 1));

        assert!(result.is_err());
    }

    #[test]
    fn window_status_returns_the_expected_visible_text() {
        assert_eq!(WindowStatus::Loading.text(), "Cargando...");
        assert_eq!(WindowStatus::Image.text(), "");
        assert_eq!(
            WindowStatus::InvalidFormat.text(),
            "El formato del archivo no es válido"
        );
    }

    #[test]
    fn zoom_in_multiplies_by_zoom_step() {
        let mut state = ZoomState::default();
        state.factor = (state.factor * ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        assert!((state.factor - ZOOM_STEP).abs() < 0.001);
    }

    #[test]
    fn zoom_out_divides_by_zoom_step() {
        let mut state = ZoomState::default();
        state.factor = (state.factor / ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        assert!((state.factor - (1.0 / ZOOM_STEP)).abs() < 0.001);
    }

    #[test]
    fn zoom_clamped_to_min_and_max() {
        let mut state = ZoomState::default();
        state.factor = MIN_ZOOM;
        state.factor = (state.factor / ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        assert!((state.factor - MIN_ZOOM).abs() < 0.001);

        state.factor = MAX_ZOOM;
        state.factor = (state.factor * ZOOM_STEP).clamp(MIN_ZOOM, MAX_ZOOM);
        assert!((state.factor - MAX_ZOOM).abs() < 0.001);
    }

    #[test]
    fn zoom_factor_scales_destination_rect() {
        let fit = image_destination_rect(1000.0, 800.0, 1600, 1200, 1.0, 0.0, 0.0).unwrap();
        let zoomed = image_destination_rect(1000.0, 800.0, 1600, 1200, 2.0, 0.0, 0.0).unwrap();

        let fit_w = fit.right - fit.left;
        let fit_h = fit.bottom - fit.top;
        let zoom_w = zoomed.right - zoomed.left;
        let zoom_h = zoomed.bottom - zoomed.top;

        assert!((zoom_w - fit_w * 2.0).abs() < 0.001);
        assert!((zoom_h - fit_h * 2.0).abs() < 0.001);
    }

    #[test]
    fn pan_offset_shifts_destination_rect() {
        let base = image_destination_rect(1000.0, 800.0, 1600, 1200, 1.0, 0.0, 0.0).unwrap();
        let panned = image_destination_rect(1000.0, 800.0, 1600, 1200, 1.0, 50.0, -30.0).unwrap();

        assert!((panned.left - (base.left + 50.0)).abs() < 0.001);
        assert!((panned.top - (base.top - 30.0)).abs() < 0.001);
        assert!((panned.right - (base.right + 50.0)).abs() < 0.001);
        assert!((panned.bottom - (base.bottom - 30.0)).abs() < 0.001);
    }

    #[test]
    fn zoom_state_default_is_fit_to_window() {
        let state = ZoomState::default();
        assert!((state.factor - 1.0).abs() < 0.001);
        assert!((state.offset_x - 0.0).abs() < 0.001);
        assert!((state.offset_y - 0.0).abs() < 0.001);
    }

    #[test]
    fn background_default_is_black() {
        assert_eq!(Background::default(), Background::Black);
    }

    #[test]
    fn background_variants_are_distinct() {
        assert_ne!(Background::Black, Background::Checkered);
    }
}
