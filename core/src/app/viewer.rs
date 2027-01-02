use crate::FileInfo;
use crate::MimeType;
use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::background_loader::{BackgroundImageLoader, LoadMessage, send_message};
use crate::display::{Display, DisplayHandle};
use crate::files::FolderListing;
use crate::launch_origin::{LaunchOrigin, detect, show_message_box};
use crate::window::win32::ResidentImage;
use image::RgbaImage;
use log::{error, info};
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Presupuesto de memoria para caché de imágenes (CPU y GPU)
#[derive(Debug, Clone)]
struct MemoryBudget {
    // CPU: previews + thumbnails en Viewer
    cpu_limit_bytes: u64,      // Límite total CPU (15% RAM disponible)
    max_cpu_previews: usize,   // Hard cap previews
    max_cpu_thumbnails: usize, // Hard cap thumbnails

    // GPU: imágenes completas en Renderer
    gpu_limit_bytes: u64,  // Límite total GPU (50% VRAM dedicada)
    max_gpu_images: usize, // Hard cap imágenes completas

    // Umbrales suaves (porcentaje del límite para empezar a evictar)
    cpu_soft_threshold_pct: u8, // ej. 80%
    gpu_soft_threshold_pct: u8, // ej. 80%
}

impl MemoryBudget {
    /// Calcula el presupuesto de memoria dinámicamente al arrancar
    fn calculate() -> Self {
        // RAM del sistema
        let mut mem_status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let (_total_ram, available_ram) = unsafe {
            match GlobalMemoryStatusEx(&mut mem_status) {
                Ok(_) => (mem_status.ullTotalPhys, mem_status.ullAvailPhys),
                Err(_) => {
                    // Fallback conservador
                    (8 * 1024 * 1024 * 1024, 4 * 1024 * 1024 * 1024)
                }
            }
        };

        // VRAM - estimación conservadora (requiere D3D11 device para valor real)
        // Usamos 512 MB como fallback típico para gráficos integrados
        let vram = 512 * 1024 * 1024;

        Self {
            cpu_limit_bytes: (available_ram as f64 * 0.15) as u64, // 15% RAM libre
            gpu_limit_bytes: (vram as f64 * 0.50) as u64,          // 50% VRAM
            max_cpu_previews: 100,
            max_cpu_thumbnails: 500,
            max_gpu_images: 20,
            cpu_soft_threshold_pct: 80,
            gpu_soft_threshold_pct: 80,
        }
    }

    /// Límite suave CPU en bytes
    fn cpu_soft_limit(&self) -> u64 {
        self.cpu_limit_bytes * self.cpu_soft_threshold_pct as u64 / 100
    }

    /// Límite suave GPU en bytes
    fn gpu_soft_limit(&self) -> u64 {
        self.gpu_limit_bytes * self.gpu_soft_threshold_pct as u64 / 100
    }
}

/// Tracker de uso de memoria CPU (previews + thumbnails)
#[allow(dead_code)]
struct CpuCacheTracker {
    previews: HashMap<PathBuf, RgbaImage>,
    thumbnails: HashMap<PathBuf, RgbaImage>,
    budget: MemoryBudget,
}

#[allow(dead_code)]
impl CpuCacheTracker {
    fn new(budget: MemoryBudget) -> Self {
        Self {
            previews: HashMap::new(),
            thumbnails: HashMap::new(),
            budget,
        }
    }

    fn current_usage(&self) -> u64 {
        let previews_bytes: u64 = self
            .previews
            .values()
            .map(|img| (img.width() * img.height() * 4) as u64)
            .sum();
        let thumbnails_bytes: u64 = self
            .thumbnails
            .values()
            .map(|img| (img.width() * img.height() * 4) as u64)
            .sum();
        previews_bytes + thumbnails_bytes
    }

    fn can_add_preview(&self, width: u32, height: u32) -> bool {
        let size = (width * height * 4) as u64;
        self.current_usage() + size < self.budget.cpu_soft_limit()
            && self.previews.len() < self.budget.max_cpu_previews
    }

    fn can_add_thumbnail(&self, width: u32, height: u32) -> bool {
        let size = (width * height * 4) as u64;
        self.current_usage() + size < self.budget.cpu_soft_limit()
            && self.thumbnails.len() < self.budget.max_cpu_thumbnails
    }

    fn insert_preview(&mut self, path: PathBuf, image: RgbaImage) {
        self.previews.insert(path, image);
    }

    fn insert_thumbnail(&mut self, path: PathBuf, image: RgbaImage) {
        self.thumbnails.insert(path, image);
    }

    fn get_preview(&self, path: &Path) -> Option<&RgbaImage> {
        self.previews.get(path)
    }

    fn get_thumbnail(&self, path: &Path) -> Option<&RgbaImage> {
        self.thumbnails.get(path)
    }

    fn remove(&mut self, path: &Path) {
        self.previews.remove(path);
        self.thumbnails.remove(path);
    }

    fn preview_count(&self) -> usize {
        self.previews.len()
    }

    fn thumbnail_count(&self) -> usize {
        self.thumbnails.len()
    }
}

/// Tracker de uso de memoria GPU (imágenes completas en Renderer)
#[allow(dead_code)]
struct GpuCacheTracker {
    // Almacenamos solo las rutas y tamaños estimados; el Renderer gestiona los bitmaps reales
    loaded_paths: HashMap<PathBuf, u64>, // path -> tamaño estimado en bytes
    budget: MemoryBudget,
}

#[allow(dead_code)]
impl GpuCacheTracker {
    fn new(budget: MemoryBudget) -> Self {
        Self {
            loaded_paths: HashMap::new(),
            budget,
        }
    }

    fn current_usage(&self) -> u64 {
        self.loaded_paths.values().sum()
    }

    fn can_add_image(&self, width: u32, height: u32) -> bool {
        let size = (width * height * 4) as u64; // estimación RGBA
        self.current_usage() + size < self.budget.gpu_soft_limit()
            && self.loaded_paths.len() < self.budget.max_gpu_images
    }

    #[allow(dead_code)]
    fn insert_image(&mut self, path: PathBuf, width: u32, height: u32) {
        let size = (width * height * 4) as u64;
        self.loaded_paths.insert(path, size);
    }

    #[allow(dead_code)]
    fn remove_image(&mut self, path: &Path) {
        self.loaded_paths.remove(path);
    }

    #[allow(dead_code)]
    fn loaded_count(&self) -> usize {
        self.loaded_paths.len()
    }

    #[allow(dead_code)]
    fn get_loaded_paths(&self) -> Vec<PathBuf> {
        self.loaded_paths.keys().cloned().collect()
    }
}

/// Imagen destino tras una navegación (T10e).
struct NavigationTarget {
    index: usize,
    file: FileInfo,
}

/// Estado de navegación compartido entre `Viewer` y el callback de ventana.
///
/// El callback registrado en `AppWindow` es `'static` (lo invoca el window
/// procedure), así que no puede capturar `&Viewer`: el estado vive en un
/// `Rc` clonado a ambos lados. Ambos lados corren en el hilo de UI (el
/// bucle de mensajes es el mismo hilo que ejecuta `run`), de ahí `Rc` y no
/// `Arc`: los `RefCell` internos no son `Sync`.
struct NavigationState {
    folder_listing: RefCell<Option<FolderListing>>,
    current_index: RefCell<Option<usize>>,
    cpu_tracker: RefCell<CpuCacheTracker>,
    gpu_tracker: RefCell<GpuCacheTracker>,
    loaded_images: RefCell<Vec<PathBuf>>,
}

impl NavigationState {
    fn new(budget: MemoryBudget) -> Self {
        Self {
            folder_listing: RefCell::new(None),
            current_index: RefCell::new(None),
            cpu_tracker: RefCell::new(CpuCacheTracker::new(budget.clone())),
            gpu_tracker: RefCell::new(GpuCacheTracker::new(budget)),
            loaded_images: RefCell::new(Vec::new()),
        }
    }

    fn set_listing(&self, listing: FolderListing) {
        let index = *listing.current_index();
        *self.folder_listing.borrow_mut() = Some(listing);
        *self.current_index.borrow_mut() = index;
    }

    #[cfg(test)]
    fn current_index(&self) -> Option<usize> {
        *self.current_index.borrow()
    }

    fn files_snapshot(&self) -> Vec<FileInfo> {
        self.folder_listing
            .borrow()
            .as_ref()
            .map(|listing| listing.files().cloned().collect())
            .unwrap_or_default()
    }

    fn remember_loaded(&self, path: PathBuf) {
        self.loaded_images.borrow_mut().push(path);
    }

    // Solo lo alimentan los tests: en producción la caché en memoria que
    // se consulta al navegar es la de la ventana (`AppWindow.previews`,
    // pintada por `set_gallery_current`); las previews precargadas llegan
    // allí por canal. Este método deja el punto de entrada simétrico.
    #[cfg(test)]
    fn store_preview(&self, path: PathBuf, image: RgbaImage) {
        self.cpu_tracker.borrow_mut().insert_preview(path, image);
    }

    fn navigate_direction(&self, is_next: bool) -> Option<NavigationTarget> {
        // El borrow del listado se suelta al salir del bloque, antes de
        // tocar los demás RefCell (nada de reentradas).
        let target = {
            let mut listing_opt = self.folder_listing.borrow_mut();
            let listing = listing_opt.as_mut()?;
            let moved = if is_next {
                listing.next()
            } else {
                listing.previous()
            };
            if !moved {
                return None;
            }
            let index = (*listing.current_index())?;
            let file = listing.files().nth(index)?.clone();
            NavigationTarget { index, file }
        };
        *self.current_index.borrow_mut() = Some(target.index);
        Some(target)
    }

    fn select_path(&self, path: &Path) -> Option<NavigationTarget> {
        let target = {
            let mut listing_opt = self.folder_listing.borrow_mut();
            let listing = listing_opt.as_mut()?;
            let index = listing.files().position(|file| file.path() == path)?;
            if !listing.select(index) {
                return None;
            }
            NavigationTarget {
                index,
                file: listing.files().nth(index)?.clone(),
            }
        };
        *self.current_index.borrow_mut() = Some(target.index);
        Some(target)
    }

    fn manage_memory(&self, current_index: usize) {
        // Foto de las rutas en orden de navegación, tomada con un borrow
        // corto y ya soltado antes de bloquear los trackers.
        let files = self.files_snapshot();
        let distance = |path: &PathBuf| {
            files
                .iter()
                .position(|file| file.path() == *path)
                .map(|position| position.abs_diff(current_index))
                .unwrap_or(usize::MAX)
        };

        {
            let mut tracker = self.cpu_tracker.borrow_mut();
            if tracker.current_usage() > tracker.budget.cpu_soft_limit() {
                let mut paths: Vec<PathBuf> = tracker.previews.keys().cloned().collect();
                paths.sort_by_key(|path| std::cmp::Reverse(distance(path)));
                for path in paths {
                    if tracker.current_usage() <= tracker.budget.cpu_soft_limit()
                        && tracker.previews.len() <= tracker.budget.max_cpu_previews
                    {
                        break;
                    }
                    tracker.remove(&path);
                }
            }
        }

        {
            let mut tracker = self.gpu_tracker.borrow_mut();
            if tracker.current_usage() > tracker.budget.gpu_soft_limit() {
                let mut paths: Vec<PathBuf> = tracker.loaded_paths.keys().cloned().collect();
                paths.sort_by_key(|path| std::cmp::Reverse(distance(path)));
                for path in paths {
                    if tracker.current_usage() <= tracker.budget.gpu_soft_limit()
                        && tracker.loaded_paths.len() <= tracker.budget.max_gpu_images
                    {
                        break;
                    }
                    tracker.remove_image(&path);
                }
            }
        }
    }
}

/// Índices a precargar desde `current` hacia afuera: anterior, siguiente,
/// anterior-1, siguiente-1… hasta `max` (T10c, aplicado en T10e).
fn preload_indices(current: usize, total: usize, max: usize) -> Vec<usize> {
    let mut indices = Vec::new();
    let mut offset = 1;
    while indices.len() < max && (current >= offset || current + offset < total) {
        if current >= offset {
            indices.push(current - offset);
        }
        if current + offset < total {
            indices.push(current + offset);
        }
        offset += 1;
    }
    indices.truncate(max);
    indices
}

fn immediate_neighbor_indices(current: usize, total: usize) -> Vec<usize> {
    [current.checked_sub(1), current.checked_add(1)]
        .into_iter()
        .flatten()
        .filter(|&index| index < total)
        .collect()
}

fn preload_immediate_complete_neighbors(
    state: &NavigationState,
    loader: &BackgroundImageLoader,
    current: usize,
    preview_width: u32,
    preview_height: u32,
    hwnd: HWND,
    sender: &mpsc::Sender<LoadMessage>,
) -> Vec<usize> {
    let files = state.files_snapshot();
    let neighbors = immediate_neighbor_indices(current, files.len());
    for &index in &neighbors {
        let file = &files[index];
        loader.begin_load_neighbor_complete(
            file,
            preview_width,
            preview_height,
            hwnd,
            sender.clone(),
        );
        state.remember_loaded(file.path());
    }
    neighbors
}

fn preload_navigation_neighbors(
    state: &NavigationState,
    loader: &BackgroundImageLoader,
    current: usize,
    preview_width: u32,
    preview_height: u32,
    hwnd: HWND,
    sender: &mpsc::Sender<LoadMessage>,
) {
    let immediate_neighbors = preload_immediate_complete_neighbors(
        state,
        loader,
        current,
        preview_width,
        preview_height,
        hwnd,
        sender,
    );
    let files = state.files_snapshot();
    for index in preload_indices(current, files.len(), 100) {
        if immediate_neighbors.contains(&index) {
            continue;
        }
        loader.begin_load_neighbor(
            &files[index],
            preview_width,
            preview_height,
            hwnd,
            sender.clone(),
        );
    }
}

fn begin_load_for_resident_image(
    loader: &BackgroundImageLoader,
    file: &FileInfo,
    resident: ResidentImage,
    preview_width: u32,
    preview_height: u32,
    hwnd: HWND,
    sender: &mpsc::Sender<LoadMessage>,
) {
    match resident {
        ResidentImage::Complete => {}
        ResidentImage::Preview => {
            loader.begin_load_original(file, preview_width, preview_height, hwnd, sender.clone())
        }
        ResidentImage::None => {
            loader.begin_load(file, preview_width, preview_height, hwnd, sender.clone())
        }
    }
}

fn load_navigation_target_and_neighbors(
    state: &NavigationState,
    loader: &BackgroundImageLoader,
    target: &NavigationTarget,
    resident: ResidentImage,
    preview_dimensions: (u32, u32),
    hwnd: HWND,
    sender: &mpsc::Sender<LoadMessage>,
) {
    let (preview_width, preview_height) = preview_dimensions;
    begin_load_for_resident_image(
        loader,
        &target.file,
        resident,
        preview_width,
        preview_height,
        hwnd,
        sender,
    );
    state.remember_loaded(target.file.path());
    preload_navigation_neighbors(
        state,
        loader,
        target.index,
        preview_width,
        preview_height,
        hwnd,
        sender,
    );
}

/// Cambia el índice y notifica a la ventana antes de iniciar la carga.
fn handle_direction_navigation(
    state: &NavigationState,
    hwnd: HWND,
    sender: &mpsc::Sender<LoadMessage>,
    is_next: bool,
) -> bool {
    let Some(target) = state.navigate_direction(is_next) else {
        return false;
    };

    // RF-51: la galería destaca ya la nueva imagen actual.
    send_message(
        sender,
        hwnd,
        LoadMessage::GalleryCurrent(target.file.path()),
    );

    // AppWindow paints its resident complete/preview before this message
    // invokes the navigation callback and starts any disk work.
    state.manage_memory(target.index);
    true
}

#[allow(dead_code)]
pub struct Viewer {
    config: AppConfig,
    path: PathBuf,
    program: OsString,

    // Estado de navegación (RF-30 a RF-36), compartido con el callback de ventana
    navigation: Rc<NavigationState>,

    // Precargas RF-34: previews de vecinas
    previews: RefCell<HashMap<PathBuf, RgbaImage>>, // Previews precargadas
    thumbnails: RefCell<HashMap<PathBuf, RgbaImage>>, // Thumbnails precargados

    max_cached_images: usize, // Límite de imágenes en memoria (legacy, usa trackers)
}

impl Viewer {
    pub fn new(program: OsString, config: AppConfig, path: PathBuf) -> Self {
        let budget = MemoryBudget::calculate();
        info!(
            "MemoryBudget: CPU={}MB (soft={}MB), GPU={}MB (soft={}MB), max_previews={}, max_thumbs={}, max_gpu={}",
            budget.cpu_limit_bytes / 1024 / 1024,
            budget.cpu_soft_limit() / 1024 / 1024,
            budget.gpu_limit_bytes / 1024 / 1024,
            budget.gpu_soft_limit() / 1024 / 1024,
            budget.max_cpu_previews,
            budget.max_cpu_thumbnails,
            budget.max_gpu_images,
        );

        Self {
            config,
            path,
            program,
            navigation: Rc::new(NavigationState::new(budget)),
            previews: RefCell::new(HashMap::new()),
            thumbnails: RefCell::new(HashMap::new()),
            max_cached_images: 3, // Mantener: actual + vecinas inmediatas + 1 otra (legacy)
        }
    }
}

fn show_window(
    display: &mut Display,
    navigate_sender: Option<std::sync::mpsc::Sender<PathBuf>>,
    navigate_receiver: Option<std::sync::mpsc::Receiver<PathBuf>>,
) -> Result<DisplayHandle, Box<dyn Error>> {
    display
        .show_window(navigate_sender, navigate_receiver)
        .map_err(|error| {
            // No usable render backend (spec 001 RF-22): from Explorer,
            // explain with a msgbox; from a console the error already
            // reaches the log in `main` (RF-37).
            if detect() == LaunchOrigin::Explorer {
                show_message_box(
                    "No se puede mostrar la imagen: ningún backend de renderizado está disponible.",
                );
            }
            Box::from(error) as Box<dyn Error>
        })
}

fn existing_file_with_unsupported_extension(path: &PathBuf) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.is_file())
        .unwrap_or(false)
        && MimeType::image_mime_type_for_extension(path).is_none()
}

impl AppRunner for Viewer {
    fn config(&self) -> &AppConfig {
        &self.config
    }
    fn program(&self) -> &OsString {
        &self.program
    }
    /// Run de Viewer Application
    fn run(&self) -> Result<(), Box<dyn Error>> {
        // Get folder info first
        // - doesn't need database
        let file_info = match FileInfo::from_path(&self.path) {
            Ok(file_info) => file_info,
            Err(_) if existing_file_with_unsupported_extension(&self.path) => {
                // Unsupported extension: the window is already the place
                // to explain it (spec 001 RF-11), not a pre-window msgbox.
                let mut display = Display::default();
                let mut handle = show_window(&mut display, None, None)?;
                handle.show_invalid_format()?;
                return handle.run().map_err(|e| Box::from(e) as Box<dyn Error>);
            }
            Err(error) => {
                error!("no se pudo inspeccionar '{}': {error}", self.path.display());
                return Err(Box::from(error));
            }
        };

        // Show window using Display (without image initially)
        // - UI appears immediately!
        let mut display = Display::default();
        let (navigate_sender, navigate_receiver) = std::sync::mpsc::channel();
        let mut handle = show_window(&mut display, Some(navigate_sender), Some(navigate_receiver))?;
        let (preview_width, preview_height) = handle.preview_dimensions();

        // Get the sender for background thread to send data
        // - images, folder listing
        let image_sender = handle
            .image_sender()
            .expect("image sender should be available");

        // Create background image loader
        let background_loader = BackgroundImageLoader::new(&self.config);

        // Load folder listing and determine current index
        let listing = FolderListing::from_file_info(&file_info)?;
        let current_index = *listing.current_index();

        // Store folder listing and current index for navigation
        let files: Vec<_> = listing.files().cloned().collect();
        self.navigation.set_listing(listing);

        // T15b: la galería se dibuja y se pulsa en el orden del
        // FolderListing, destacando la imagen inicial como actual.
        handle.set_gallery_order(files.iter().map(|file| file.path()).collect());
        let resident = handle.set_gallery_current(file_info.path());

        // Load image in background and send to UI thread
        begin_load_for_resident_image(
            &background_loader,
            &file_info,
            resident,
            preview_width,
            preview_height,
            handle.hwnd(),
            &image_sender,
        );
        self.navigation.remember_loaded(file_info.path());

        // T10b: precarga de imagen completa de las vecinas inmediatas.
        // T10c: precarga de previews en orden de navegación (prev, next,
        // prev-1, next-1…) hasta 100 o toda la carpeta.
        preload_navigation_neighbors(
            &self.navigation,
            &background_loader,
            current_index.unwrap_or(0),
            preview_width,
            preview_height,
            handle.hwnd(),
            &image_sender,
        );

        // The window invokes this after selecting the current image from
        // resident memory, so the callback can skip unnecessary disk work.
        // T10e also syncs the listing index for later arrow-key navigation.
        let hwnd = handle.hwnd();
        let image_sender_for_nav = image_sender.clone();
        let navigation_for_gallery = Rc::clone(&self.navigation);
        let background_loader_for_gallery = BackgroundImageLoader::new(&self.config);
        handle.set_navigate_callback(Box::new(move |path: PathBuf, resident| {
            if let Some(target) = navigation_for_gallery.select_path(&path) {
                load_navigation_target_and_neighbors(
                    &navigation_for_gallery,
                    &background_loader_for_gallery,
                    &target,
                    resident,
                    (preview_width, preview_height),
                    hwnd,
                    &image_sender_for_nav,
                );
            }
        }));

        // T10e: directional navigation callback (keyboard left/right),
        // registered on the original handle: its AppWindow is the instance
        // the window procedure reads via GWLP_USERDATA.
        let hwnd_for_dir = handle.hwnd();
        let image_sender_for_dir = image_sender.clone();
        let navigation_for_dir = Rc::clone(&self.navigation);
        handle.set_navigate_direction_callback(Box::new(move |is_next: bool| {
            handle_direction_navigation(
                &navigation_for_dir,
                hwnd_for_dir,
                &image_sender_for_dir,
                is_next,
            );
        }));

        // Load gallery thumbnails in background for all images in the folder
        // (spec 002 T15): every thumbnail is requested at 64x64, including
        // neighbors — the renderer draws them smaller, but whichever image
        // becomes current is then highlighted at 64 DIP from a 64px source
        // instead of an upscaled 40px one.
        for file_info in files.iter() {
            background_loader.begin_load_gallery_thumb(
                file_info,
                64,
                64,
                handle.hwnd(),
                image_sender.clone(),
            );
        }

        // Run the message loop - UI is responsive immediately!
        handle.run()?;

        Ok(())
    }
}

impl Viewer {
    /// Gestiona la memoria de caché (CPU y GPU) evictando elementos más
    /// lejanos del índice actual cuando se superan los umbrales suaves.
    pub fn manage_memory(&self, current_index: usize) {
        self.navigation.manage_memory(current_index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    #[test]
    fn viewer_exposes_config_and_program() {
        let config = AppConfig::new(false, "es".to_string(), LevelFilter::Off);
        let viewer = Viewer::new(
            OsString::from("1mageViewer"),
            config,
            PathBuf::from(r"C:\missing.jpg"),
        );

        assert_eq!(viewer.program(), &OsString::from("1mageViewer"));
        assert_eq!(viewer.config().lang(), "es");
    }

    #[test]
    fn viewer_run_returns_error_when_the_path_does_not_exist() {
        let config = AppConfig::new(false, "en".to_string(), LevelFilter::Off);
        let viewer = Viewer::new(
            OsString::from("1mageViewer"),
            config,
            PathBuf::from(r"C:\definitely-missing-one1mage.jpg"),
        );

        assert!(viewer.run().is_err());
    }

    #[test]
    fn unsupported_extension_detection_requires_an_existing_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        let gif = temp_dir.path().join("image.gif");
        let jpg = temp_dir.path().join("image.jpg");
        std::fs::write(&gif, b"GIF89a").unwrap();
        std::fs::write(&jpg, b"jpeg").unwrap();

        assert!(existing_file_with_unsupported_extension(&gif));
        assert!(!existing_file_with_unsupported_extension(&jpg));
        assert!(!existing_file_with_unsupported_extension(&PathBuf::from(
            r"C:\missing.gif"
        )));
    }

    // --- T10e: navegación direccional completa en Viewer::run ---

    fn navigation_state_with_three_fake_images(
        budget: MemoryBudget,
    ) -> (tempfile::TempDir, Rc<NavigationState>) {
        let temp_dir = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            std::fs::write(temp_dir.path().join(name), b"fake jpg").unwrap();
        }
        let listing = FolderListing::from_path(&temp_dir.path().join("a.jpg")).unwrap();
        let state = Rc::new(NavigationState::new(budget));
        state.set_listing(listing);
        (temp_dir, state)
    }

    fn tiny_budget() -> MemoryBudget {
        MemoryBudget {
            cpu_limit_bytes: 100,
            max_cpu_previews: 100,
            max_cpu_thumbnails: 500,
            gpu_limit_bytes: 100,
            max_gpu_images: 20,
            cpu_soft_threshold_pct: 80,
            gpu_soft_threshold_pct: 80,
        }
    }

    #[test]
    fn resident_complete_does_not_start_a_disk_load() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let file = state.files_snapshot().remove(0);
        let config = AppConfig::new(false, "en".to_string(), LevelFilter::Off);
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        begin_load_for_resident_image(
            &loader,
            &file,
            ResidentImage::Complete,
            200,
            200,
            HWND::default(),
            &sender,
        );

        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn navigation_next_notifies_ui_before_starting_image_loading() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let files = state.files_snapshot();

        let (sender, receiver) = mpsc::channel();
        let moved = handle_direction_navigation(&state, HWND::default(), &sender, true);

        assert!(moved);
        assert_eq!(state.current_index(), Some(1));
        // The UI first selects its resident complete/preview, then the
        // navigation callback decides whether disk loading is needed.
        let first = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(matches!(&first, LoadMessage::GalleryCurrent(path) if *path == files[1].path()));
        assert!(
            receiver
                .recv_timeout(std::time::Duration::from_millis(50))
                .is_err()
        );
    }

    #[test]
    fn directional_navigation_tells_gallery_the_new_current_image() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let files = state.files_snapshot();
        let (sender, receiver) = mpsc::channel();

        let moved = handle_direction_navigation(&state, HWND::default(), &sender, true);

        assert!(moved);
        // Primer mensaje: la galería debe destacar la nueva imagen actual
        // antes de que llegue la carga completa (RF-51).
        let first = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(
            matches!(&first, LoadMessage::GalleryCurrent(path) if *path == files[1].path()),
            "se esperaba GalleryCurrent de la segunda imagen, llegó otro mensaje"
        );
    }

    #[test]
    fn directional_navigation_preloads_full_images_for_immediate_neighbors() {
        let images_dir = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for name in ["a.png", "b.png", "c.png"] {
            let path = images_dir.path().join(name);
            RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]))
                .save(&path)
                .unwrap();
            paths.push(path);
        }

        let listing = FolderListing::from_path(&paths[0]).unwrap();
        let state = Rc::new(NavigationState::new(MemoryBudget::calculate()));
        state.set_listing(listing);
        let storage_dir = tempfile::tempdir().unwrap();
        let config = AppConfig::with_custom_storage(
            true,
            "en".to_string(),
            LevelFilter::Off,
            storage_dir.path().to_path_buf(),
        );
        let mut service = crate::app::AppService::new(&config);
        let _ = service.database();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        let target = state.navigate_direction(true).unwrap();
        load_navigation_target_and_neighbors(
            &state,
            &loader,
            &target,
            ResidentImage::None,
            (200, 200),
            HWND::default(),
            &sender,
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut completed = std::collections::HashSet::new();
        while completed.len() < paths.len() {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match receiver.recv_timeout(remaining) {
                Ok(LoadMessage::Complete(_, path)) => {
                    completed.insert(path);
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    panic!("el canal de cargas se cerró antes de recibir las completas")
                }
            }
        }

        let missing: Vec<_> = paths
            .into_iter()
            .filter(|path| !completed.contains(path))
            .collect();
        assert!(
            missing.is_empty(),
            "faltaron cargas completas para: {}",
            missing
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    #[test]
    fn navigation_previous_at_first_image_keeps_current_and_loads_nothing() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let (sender, receiver) = mpsc::channel();

        let moved = handle_direction_navigation(&state, HWND::default(), &sender, false);

        assert!(!moved);
        assert_eq!(state.current_index(), Some(0));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn navigation_next_at_last_image_keeps_current() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let files = state.files_snapshot();
        state.select_path(&files[2].path());
        assert_eq!(state.current_index(), Some(2));

        let (sender, _receiver) = mpsc::channel();
        let moved = handle_direction_navigation(&state, HWND::default(), &sender, true);

        assert!(!moved);
        assert_eq!(state.current_index(), Some(2));
    }

    #[test]
    fn select_path_syncs_index_for_later_directional_navigation() {
        let (_dir, state) = navigation_state_with_three_fake_images(MemoryBudget::calculate());
        let files = state.files_snapshot();

        let target = state.select_path(&files[2].path()).unwrap();
        assert_eq!(target.index, 2);
        let back = state.navigate_direction(false).unwrap();
        assert_eq!(back.index, 1);
    }

    #[test]
    fn preload_indices_go_outward_from_current() {
        assert_eq!(preload_indices(2, 6, 100), vec![1, 3, 0, 4, 5]);
        assert_eq!(preload_indices(0, 3, 100), vec![1, 2]);
        assert_eq!(preload_indices(1, 2, 100), vec![0]);
        assert_eq!(preload_indices(2, 6, 2), vec![1, 3]);
        assert_eq!(preload_indices(0, 0, 100), Vec::<usize>::new());
    }

    #[test]
    fn manage_memory_evicts_previews_over_soft_limit_without_panicking() {
        let (_dir, state) = navigation_state_with_three_fake_images(tiny_budget());
        let files = state.files_snapshot();
        for file in &files {
            state.store_preview(file.path(), RgbaImage::new(10, 10));
        }

        // No debe entrar en pánico por los RefCell aunque haya listado cargado.
        state.manage_memory(1);

        assert_eq!(state.cpu_tracker.borrow().preview_count(), 0);
    }
}
