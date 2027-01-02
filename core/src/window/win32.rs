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
use std::path::{Path, PathBuf};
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

/// Máximo de previews escaladas en memoria (alineado con el tope de
/// precarga de vecinas): al superarlo se desaloja la más lejana a la actual.
const PREVIEW_CACHE_MAX: usize = 100;

/// Caché de imágenes completas en memoria: pocas y acotadas en bytes
/// (una completa de 24 MP son ~96 MB); lo demás lo cubre la preview.
const COMPLETE_CACHE_MAX_COUNT: usize = 3;
const COMPLETE_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidentImage {
    Complete,
    Preview,
    None,
}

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
    pub gallery_thumbnails: HashMap<PathBuf, std::sync::Arc<RgbaImage>>,
    /// Previews escaladas recibidas por ruta (incluidas las de vecinas
    /// precargadas, que no se pintan en el centro).
    pub previews: HashMap<PathBuf, image::RgbaImage>,
    /// Ruta de la imagen mostrada en el centro (para tests/diagnóstico).
    pub center_image_path: Option<PathBuf>,
    /// Imagen completa recibida pero no pintada aún: ya se muestra una
    /// preview a tamaño de pantalla y la completa solo se necesita para
    /// hacer zoom; se pinta entonces (`flush_pending_complete`).
    pub pending_complete: Option<(std::sync::Arc<image::RgbaImage>, PathBuf)>,
    /// Completas ya decodificadas, por ruta: paso 1 de la preferencia de
    /// pintado (completa en RAM antes que preview/disco/miniatura).
    pub complete_cache: HashMap<PathBuf, std::sync::Arc<image::RgbaImage>>,
    /// Ruta de la imagen actual en la galería (para distinguirla visualmente).
    pub gallery_current: Option<PathBuf>,
    /// Orden de navegación de la carpeta (RF-49): las miniaturas se
    /// dibujan y se pulsan en este orden, no en el del HashMap.
    pub gallery_order: Vec<PathBuf>,
    /// Channel sender for navigation requests (gallery thumbnail click).
    pub navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
    /// Channel receiver for navigation requests (gallery thumbnail click).
    pub navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
    /// Callback to navigate to a different image (set by Viewer::run).
    pub navigate_callback: Option<Box<dyn FnMut(PathBuf, ResidentImage)>>,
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

    /// Marca `path` como imagen actual de la galería y refresca el strip.
    ///
    /// Pinta primero la imagen residente, si existe, e informa al coordinador
    /// para omitir las fuentes secundarias que ya no hacen falta.
    pub fn set_gallery_current(&mut self, path: PathBuf) -> ResidentImage {
        if self
            .pending_complete
            .as_ref()
            .is_some_and(|(_, pending_path)| pending_path != &path)
        {
            self.pending_complete = None;
        }
        self.gallery_current = Some(path.clone());
        self.sync_gallery_to_renderer();
        if let Some(complete) = self.complete_cache.get(&path).cloned() {
            self.pending_complete = None;
            self.center_image_path = Some(path);
            if let Err(error) = self.update_image((*complete).clone()) {
                self.record_failure(error);
            }
            ResidentImage::Complete
        } else if let Some(preview) = self.previews.get(&path).cloned() {
            self.center_image_path = Some(path);
            if let Err(error) = self.update_image(preview) {
                self.record_failure(error);
            }
            ResidentImage::Preview
        } else {
            ResidentImage::None
        }
    }

    /// Fija el orden de navegación (`FolderListing`) con el que se dibujan
    /// y se pulsan las miniaturas.
    pub fn set_gallery_order(&mut self, order: Vec<PathBuf>) {
        self.gallery_order = order;
        self.sync_gallery_to_renderer();
    }

    /// Desaloja previews hasta volver al máximo, empezando por la más
    /// lejana a la imagen actual en el orden de navegación.
    fn evict_excess_previews(&mut self) {
        while self.previews.len() > PREVIEW_CACHE_MAX {
            let current_position = self
                .gallery_current
                .as_ref()
                .and_then(|current| self.gallery_order.iter().position(|p| p == current));
            let victim = self
                .previews
                .keys()
                .filter(|path| Some(*path) != self.gallery_current.as_ref())
                .max_by_key(|path| {
                    let position = self
                        .gallery_order
                        .iter()
                        .position(|ordered| ordered == *path)
                        .unwrap_or(usize::MAX);
                    match (position, current_position) {
                        (usize::MAX, _) => usize::MAX,
                        (index, Some(current)) => index.abs_diff(current),
                        (index, None) => index,
                    }
                })
                .cloned();
            match victim {
                Some(path) => {
                    self.previews.remove(&path);
                }
                None => break,
            }
        }
    }

    /// Desaloja completas hasta cumplir el límite de cantidad y de bytes,
    /// empezando por la más lejana a la actual (nunca la actual).
    fn evict_excess_completes(&mut self) {
        let total_bytes = |cache: &HashMap<PathBuf, std::sync::Arc<image::RgbaImage>>| {
            cache
                .values()
                .map(|image| u64::from(image.width()) * u64::from(image.height()) * 4)
                .sum::<u64>()
        };
        while self.complete_cache.len() > COMPLETE_CACHE_MAX_COUNT
            || total_bytes(&self.complete_cache) > COMPLETE_CACHE_MAX_BYTES
        {
            let current_position = self
                .gallery_current
                .as_ref()
                .and_then(|current| self.gallery_order.iter().position(|p| p == current));
            let victim = self
                .complete_cache
                .keys()
                .filter(|path| Some(*path) != self.gallery_current.as_ref())
                .max_by_key(|path| {
                    let position = self
                        .gallery_order
                        .iter()
                        .position(|ordered| ordered == *path)
                        .unwrap_or(usize::MAX);
                    match (position, current_position) {
                        (usize::MAX, _) => usize::MAX,
                        (index, Some(current)) => index.abs_diff(current),
                        (index, None) => index,
                    }
                })
                .cloned();
            match victim {
                Some(path) => {
                    self.complete_cache.remove(&path);
                }
                None => break,
            }
        }
    }

    /// Pasa las miniaturas, ya ordenadas, y la imagen actual al renderer.
    fn sync_gallery_to_renderer(&mut self) {
        let thumbnails = ordered_gallery_thumbnails(self);
        let current = self.gallery_current.clone();
        let result = match self.renderer.as_mut() {
            Some(renderer) => renderer.set_gallery_thumbnails(&thumbnails, current.as_ref()),
            None => Ok(()),
        };
        if let Err(error) = result {
            self.record_failure(error);
        }
    }

    /// ¿Debe pintarse en el centro la imagen de `path`? Si aún no hay
    /// imagen actual fijada, la primera que llega pasa a serlo; a partir
    /// de ahí solo se acepta la ruta de `gallery_current`.
    pub(crate) fn accepts_image(&mut self, path: &Path) -> bool {
        match &self.gallery_current {
            None => {
                self.gallery_current = Some(path.to_path_buf());
                true
            }
            Some(current) => current == path,
        }
    }

    /// Aplica un mensaje del loader. Las previews de vecinas precargadas
    /// se guardan en `previews` sin pintarse; el centro solo cambia con
    /// la imagen actual (incluidos sus `Complete`/`InvalidFormat`).
    pub fn handle_load_message(&mut self, message: LoadMessage) {
        match message {
            LoadMessage::Scaled(image, path) => {
                // No degradar lo ya mostrado/guardado target con una
                // escalada menor, ni repintarla en el centro.
                let already_shown_bigger = self.center_image_path.as_deref()
                    == Some(path.as_path())
                    && self.previews.get(&path).is_some_and(|existing| {
                        existing.width() >= image.width() && existing.height() >= image.height()
                    });
                let supersedes = self.previews.get(&path).is_none_or(|existing| {
                    u64::from(image.width()) * u64::from(image.height())
                        > u64::from(existing.width()) * u64::from(existing.height())
                });
                if supersedes {
                    self.previews.insert(path.clone(), image.clone());
                }
                self.evict_excess_previews();
                if self.accepts_image(&path) && !already_shown_bigger {
                    self.center_image_path = Some(path);
                    if let Err(error) = self.update_image(image) {
                        self.record_failure(error);
                    }
                }
            }
            LoadMessage::Complete(image, path) => {
                // La completa se conserva en RAM (paso 1 de la preferencia
                // al volver a ella), aunque ahora sea de una vecina
                // precargada y no deba pintarse en el centro. Su preview
                // queda preservada antes de poder descartarla: la escalada
                // ya guardada si llegó una, o una derivada de la propia
                // completa si no. En disco la guarda el loader tras
                // verificar el hash (begin_load).
                let complete = std::sync::Arc::new(image);
                self.complete_cache.insert(path.clone(), complete.clone());
                self.evict_excess_completes();
                self.previews
                    .entry(path.clone())
                    .or_insert_with(|| derive_preview(&complete));
                self.evict_excess_previews();
                if self.accepts_image(&path) {
                    if self.center_image_path.as_deref() == Some(path.as_path()) {
                        // Ya se ve una preview a tamaño de pantalla: la
                        // completa queda en espera para el zoom, sin el
                        // coste de crear su bitmap en el hilo de UI ahora.
                        self.pending_complete = Some((complete, path));
                    } else {
                        self.pending_complete = None;
                        self.center_image_path = Some(path);
                        if let Err(error) = self.update_image((*complete).clone()) {
                            self.record_failure(error);
                        }
                    }
                }
            }
            LoadMessage::GalleryCurrent(path) => {
                let resident = self.set_gallery_current(path.clone());
                if let Some(callback) = &mut self.navigate_callback {
                    callback(path, resident);
                }
            }
            LoadMessage::GalleryThumb(image, path) => {
                self.gallery_thumbnails
                    .insert(path, std::sync::Arc::new(image));
                self.sync_gallery_to_renderer();
            }
            LoadMessage::InvalidFormat(path) => {
                if self.accepts_image(&path)
                    && let Err(error) = self.show_invalid_format()
                {
                    self.record_failure(error);
                }
            }
        }
    }

    /// Pinta la completa diferida si la hay y sigue siendo la actual.
    /// Se invoca al hacer zoom: la completa solo se necesita entonces.
    fn flush_pending_complete(&mut self) {
        let Some((image, path)) = self.pending_complete.take() else {
            return;
        };
        if self.accepts_image(&path) {
            self.center_image_path = Some(path);
            if let Err(error) = self.update_image((*image).clone()) {
                self.record_failure(error);
            }
        }
    }

    pub fn zoom_in(&mut self) -> windows::core::Result<()> {
        self.flush_pending_complete();
        match self.renderer.as_mut() {
            Some(renderer) => renderer.zoom_in(),
            None => Ok(()),
        }
    }

    pub fn zoom_out(&mut self) -> windows::core::Result<()> {
        self.flush_pending_complete();
        match self.renderer.as_mut() {
            Some(renderer) => renderer.zoom_out(),
            None => Ok(()),
        }
    }

    pub fn reset_zoom(&mut self) -> windows::core::Result<()> {
        self.flush_pending_complete();
        match self.renderer.as_mut() {
            Some(renderer) => renderer.reset_zoom(),
            None => Ok(()),
        }
    }

    pub fn set_zoom_factor(&mut self, factor: f32) -> windows::core::Result<()> {
        self.flush_pending_complete();
        match self.renderer.as_mut() {
            Some(renderer) => renderer.set_zoom_factor(factor),
            None => Ok(()),
        }
    }

    pub fn pan(&mut self, dx: f32, dy: f32) -> windows::core::Result<()> {
        self.flush_pending_complete();
        match self.renderer.as_mut() {
            Some(renderer) => renderer.pan(dx, dy),
            None => Ok(()),
        }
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

/// Preview derivada de una imagen completa al perderla de memoria:
/// ajuste a 512×512 conservando el aspecto, sin ampliar.
fn derive_preview(image: &image::RgbaImage) -> image::RgbaImage {
    let (width, height) = image.dimensions();
    let scale = (512.0 / f64::from(width.max(1)))
        .min(512.0 / f64::from(height.max(1)))
        .min(1.0);
    let target_w = ((f64::from(width) * scale).round() as u32).max(1);
    let target_h = ((f64::from(height) * scale).round() as u32).max(1);
    image::imageops::resize(
        image,
        target_w,
        target_h,
        image::imageops::FilterType::Lanczos3,
    )
}

/// Miniaturas en el orden fijado por `gallery_order` (RF-49); las que no
/// estén en la lista van al final ordenadas por ruta.
pub(crate) fn ordered_gallery_thumbnails(
    state: &AppWindow,
) -> Vec<(PathBuf, std::sync::Arc<image::RgbaImage>)> {
    let mut thumbnails: Vec<(PathBuf, std::sync::Arc<image::RgbaImage>)> = state
        .gallery_thumbnails
        .iter()
        .map(|(path, image)| (path.clone(), image.clone()))
        .collect();
    thumbnails.sort_by(|a, b| {
        let position = |path: &PathBuf| {
            state
                .gallery_order
                .iter()
                .position(|ordered| ordered == path)
                .unwrap_or(usize::MAX)
        };
        position(&a.0)
            .cmp(&position(&b.0))
            .then_with(|| a.0.cmp(&b.0))
    });
    thumbnails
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
            previews: HashMap::new(),
            center_image_path: None,
            pending_complete: None,
            complete_cache: HashMap::new(),
            gallery_current: None,
            gallery_order: Vec::new(),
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
                let message = state
                    .image_receiver
                    .as_ref()
                    .and_then(|receiver| receiver.try_recv().ok());
                if let Some(message) = message {
                    state.handle_load_message(message);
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
                    let resident = state.set_gallery_current(clicked_path.clone());
                    if let Some(callback) = &mut state.navigate_callback {
                        callback(clicked_path, resident);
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

    /// Renderer que anota las dimensiones de cada imagen pintada.
    struct RecordingRenderer {
        painted: std::rc::Rc<std::cell::RefCell<Vec<(u32, u32)>>>,
    }

    impl crate::renderer::Renderer for RecordingRenderer {
        fn resize(&mut self, _width: u32, _height: u32, _dpi: u32) -> windows::core::Result<()> {
            Ok(())
        }

        fn render(&self) -> windows::core::Result<()> {
            Ok(())
        }

        fn update_image(&mut self, image: image::RgbaImage) -> windows::core::Result<()> {
            self.painted.borrow_mut().push(image.dimensions());
            Ok(())
        }

        fn size(&self) -> (u32, u32) {
            (0, 0)
        }

        fn dpi(&self) -> u32 {
            96
        }
    }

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
    fn ordered_gallery_thumbnails_follow_gallery_order() {
        let mut state = app_window();
        let paths: Vec<PathBuf> = ["a.jpg", "b.jpg", "c.jpg"]
            .iter()
            .map(PathBuf::from)
            .collect();
        for path in &paths {
            state.gallery_thumbnails.insert(
                path.clone(),
                std::sync::Arc::new(image::RgbaImage::new(1, 1)),
            );
        }
        state.gallery_order = vec![paths[2].clone(), paths[1].clone(), paths[0].clone()];

        let ordered = ordered_gallery_thumbnails(&state);
        let ordered_paths: Vec<&PathBuf> = ordered.iter().map(|(path, _)| path).collect();
        assert_eq!(
            ordered_paths,
            vec![&paths[2], &paths[1], &paths[0]],
            "la galería debe dibujarse en el orden de navegación (RF-49)"
        );
    }

    #[test]
    fn set_gallery_current_marks_the_current_image() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");

        state.set_gallery_current(current.clone());

        assert_eq!(state.gallery_current, Some(current));
    }

    #[test]
    fn gallery_click_follows_the_navigation_order_not_alphabetical_order() {
        let window = create_test_window_with_size(1000, 800);
        let mut state = app_window();
        let paths: Vec<PathBuf> = ["a.jpg", "b.jpg", "c.jpg"]
            .iter()
            .map(PathBuf::from)
            .collect();
        for path in &paths {
            state.gallery_thumbnails.insert(
                path.clone(),
                std::sync::Arc::new(image::RgbaImage::new(1, 1)),
            );
        }
        // Orden del FolderListing (no alfabético): c, b, a.
        state.gallery_order = vec![paths[2].clone(), paths[1].clone(), paths[0].clone()];

        // Sin imagen actual: 3 miniaturas de 40 DIPs + 2 espacios de 8 = 136;
        // empiezan en x=432. El primer hueco (432..472, y=740) es c.jpg.
        let clicked = crate::window::hit_test::gallery_click_path(
            window.hwnd(),
            &state,
            LPARAM(((740isize) << 16) | 450),
        );
        assert_eq!(clicked, Some(paths[2].clone()));
    }

    #[test]
    fn neighbor_preview_is_cached_without_becoming_the_current_image() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        let neighbor = PathBuf::from("a.jpg");
        state.set_gallery_current(current.clone());

        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(2, 2),
            neighbor.clone(),
        ));

        // La preview vecina queda guardada para el primer pintado al
        // navegar, pero no se acepta como imagen del centro.
        assert!(state.previews.contains_key(&neighbor));
        assert_eq!(state.gallery_current, Some(current.clone()));
        assert!(!state.accepts_image(&neighbor));
        assert!(state.accepts_image(&current));
    }

    #[test]
    fn stale_complete_from_previous_navigation_is_not_accepted() {
        let mut state = app_window();
        state.set_gallery_current(PathBuf::from("b.jpg"));

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(2, 2),
            PathBuf::from("a.jpg"),
        ));

        // Un Complete obsoleto no se guarda como preview ni se acepta.
        assert!(!state.previews.contains_key(&PathBuf::from("a.jpg")));
        assert!(!state.accepts_image(&PathBuf::from("a.jpg")));
    }

    #[test]
    fn current_image_scaled_preview_is_accepted_and_cached() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());

        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(2, 2),
            current.clone(),
        ));

        assert!(state.previews.contains_key(&current));
        assert!(state.accepts_image(&current));
    }

    #[test]
    fn gallery_current_paints_the_memory_preview_before_any_load() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        let neighbor = PathBuf::from("a.jpg");
        state.set_gallery_current(current.clone());

        // Precarga de la vecina: se guarda, pero el centro sigue sin imagen.
        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(2, 2),
            neighbor.clone(),
        ));
        assert_eq!(state.center_image_path, None);

        // Al navegar a ella, la preview en memoria se pinta al instante.
        state.handle_load_message(LoadMessage::GalleryCurrent(neighbor.clone()));
        assert_eq!(state.center_image_path, Some(neighbor));
    }

    #[test]
    fn set_gallery_current_paints_cached_memory_preview_on_gallery_click() {
        let mut state = app_window();
        let clicked = PathBuf::from("c.jpg");
        state
            .previews
            .insert(clicked.clone(), image::RgbaImage::new(2, 2));

        state.set_gallery_current(clicked.clone());

        assert_eq!(state.center_image_path, Some(clicked));
    }

    #[test]
    fn set_gallery_current_reports_complete_before_preview() {
        let mut state = app_window();
        let path = PathBuf::from("cached.jpg");
        state.complete_cache.insert(
            path.clone(),
            std::sync::Arc::new(image::RgbaImage::new(4, 4)),
        );
        state
            .previews
            .insert(path.clone(), image::RgbaImage::new(2, 2));

        assert_eq!(
            state.set_gallery_current(path.clone()),
            ResidentImage::Complete
        );

        state.complete_cache.remove(&path);
        assert_eq!(
            state.set_gallery_current(path.clone()),
            ResidentImage::Preview
        );

        state.previews.remove(&path);
        assert_eq!(state.set_gallery_current(path), ResidentImage::None);
    }

    #[test]
    fn gallery_current_callback_receives_resident_image_kind() {
        let mut state = app_window();
        let path = PathBuf::from("cached.jpg");
        let reported = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let reported_by_callback = std::rc::Rc::clone(&reported);
        state.navigate_callback = Some(Box::new(move |_, resident| {
            reported_by_callback.borrow_mut().push(resident);
        }));
        state.complete_cache.insert(
            path.clone(),
            std::sync::Arc::new(image::RgbaImage::new(4, 4)),
        );
        state
            .previews
            .insert(path.clone(), image::RgbaImage::new(2, 2));

        state.handle_load_message(LoadMessage::GalleryCurrent(path.clone()));
        state.complete_cache.remove(&path);
        state.handle_load_message(LoadMessage::GalleryCurrent(path));

        assert_eq!(
            *reported.borrow(),
            vec![ResidentImage::Complete, ResidentImage::Preview]
        );
    }

    #[test]
    fn preview_cache_evicts_farthest_from_current_beyond_the_limit() {
        let mut state = app_window();
        let paths: Vec<PathBuf> = (0..101)
            .map(|i| PathBuf::from(format!("{i}.jpg")))
            .collect();
        state.gallery_order = paths.clone();
        state.set_gallery_current(paths[50].clone());

        for path in &paths {
            state.handle_load_message(LoadMessage::Scaled(
                image::RgbaImage::new(1, 1),
                path.clone(),
            ));
        }

        assert_eq!(state.previews.len(), 100);
        assert!(state.previews.contains_key(&paths[50]));
        assert!(
            !state.previews.contains_key(&paths[0]) || !state.previews.contains_key(&paths[100]),
            "debe desalojar una de las más alejadas"
        );
    }

    #[test]
    fn accepted_complete_preserves_a_preview_derived_from_the_full_image() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());
        assert!(!state.previews.contains_key(&current));

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(600, 400),
            current.clone(),
        ));

        // Sin Scaled previa, la preview se deriva de la completa antes de
        // que el bitmap quede sustituible en el renderer.
        let preserved = state.previews.get(&current).expect("preview preservada");
        assert_eq!(preserved.dimensions(), (512, 341));
    }

    #[test]
    fn accepted_complete_keeps_the_existing_scaled_preview() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());
        state
            .previews
            .insert(current.clone(), image::RgbaImage::new(800, 600));

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(600, 400),
            current.clone(),
        ));

        // La escalada ya guardada (resolución de la zona de imagen) no se
        // degrada a la derivada.
        assert_eq!(
            state.previews.get(&current).unwrap().dimensions(),
            (800, 600)
        );
    }

    #[test]
    fn accepted_complete_is_deferred_when_a_scaled_preview_is_already_shown() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());
        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(800, 600),
            current.clone(),
        ));
        assert_eq!(state.center_image_path, Some(current.clone()));

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(600, 400),
            current.clone(),
        ));

        // La completa espera en memoria sin sustituir el bitmap: la
        // preview a tamaño de pantalla ya se ve; la completa solo se
        // pinta si el usuario hace zoom.
        let (pending, pending_path) = state.pending_complete.clone().expect("pendiente");
        assert_eq!(pending_path, current);
        assert_eq!(pending.dimensions(), (600, 400));

        state.zoom_in().unwrap();
        assert!(state.pending_complete.is_none());
        assert_eq!(state.center_image_path, Some(current));
    }

    #[test]
    fn complete_paints_immediately_when_no_scaled_preview_is_shown() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(600, 400),
            current.clone(),
        ));

        assert!(state.pending_complete.is_none());
        assert_eq!(state.center_image_path, Some(current));
    }

    #[test]
    fn smaller_scaled_does_not_downgrade_the_shown_preview() {
        let mut state = app_window();
        let current = PathBuf::from("b.jpg");
        state.set_gallery_current(current.clone());
        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(800, 600),
            current.clone(),
        ));

        state.handle_load_message(LoadMessage::Scaled(
            image::RgbaImage::new(100, 75),
            current.clone(),
        ));

        assert_eq!(
            state.previews.get(&current).unwrap().dimensions(),
            (800, 600)
        );
    }

    #[test]
    fn complete_in_memory_paints_before_the_memory_preview() {
        let painted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut state = app_window();
        state.renderer = Some(Box::new(RecordingRenderer {
            painted: painted.clone(),
        }));
        let current = PathBuf::from("b.jpg");
        state
            .previews
            .insert(current.clone(), image::RgbaImage::new(100, 75));
        state.complete_cache.insert(
            current.clone(),
            std::sync::Arc::new(image::RgbaImage::new(600, 400)),
        );

        state.set_gallery_current(current);

        // Paso 1 de la preferencia: la completa en RAM, no la preview.
        assert_eq!(*painted.borrow(), vec![(600, 400)]);
    }

    #[test]
    fn neighbor_complete_is_cached_without_painting_the_center() {
        let painted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut state = app_window();
        state.renderer = Some(Box::new(RecordingRenderer {
            painted: painted.clone(),
        }));
        let current = PathBuf::from("a.jpg");
        let neighbor = PathBuf::from("b.jpg");
        state.set_gallery_current(current);

        state.handle_load_message(LoadMessage::Complete(
            image::RgbaImage::new(600, 400),
            neighbor.clone(),
        ));

        assert!(state.complete_cache.contains_key(&neighbor));
        assert!(painted.borrow().is_empty());
        assert_ne!(state.center_image_path, Some(neighbor));
    }

    #[test]
    fn complete_cache_evicts_farthest_beyond_count_limit() {
        let mut state = app_window();
        let paths: Vec<PathBuf> = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]
            .iter()
            .map(PathBuf::from)
            .collect();
        state.gallery_order = paths.clone();
        state.set_gallery_current(paths[1].clone());

        for path in &paths {
            state.handle_load_message(LoadMessage::Complete(
                image::RgbaImage::new(10, 10),
                path.clone(),
            ));
        }

        assert_eq!(state.complete_cache.len(), COMPLETE_CACHE_MAX_COUNT);
        assert!(state.complete_cache.contains_key(&paths[1]));
        assert!(!state.complete_cache.contains_key(&paths[3]));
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
