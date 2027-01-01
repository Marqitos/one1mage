use crate::FileInfo;
use crate::MimeType;
use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::background_loader::BackgroundImageLoader;
use crate::display::{Display, DisplayHandle};
use crate::files::FolderListing;
use crate::launch_origin::{LaunchOrigin, detect, show_message_box};
use image::RgbaImage;
use log::{error, info};
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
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

#[allow(dead_code)]
pub struct Viewer {
    config: AppConfig,
    path: PathBuf,
    program: OsString,

    // Estado de navegación (RF-30 a RF-36)
    folder_listing: RefCell<Option<FolderListing>>, // Lista ordenada de la carpeta actual
    current_index: RefCell<Option<usize>>,          // Índice de la imagen actual en el listado

    // Precargas RF-34: previews de vecinas
    previews: RefCell<HashMap<PathBuf, RgbaImage>>, // Previews precargadas
    thumbnails: RefCell<HashMap<PathBuf, RgbaImage>>, // Thumbnails precargados

    // Control de memoria (T10d)
    cpu_tracker: RefCell<CpuCacheTracker>,
    gpu_tracker: RefCell<GpuCacheTracker>,
    loaded_images: RefCell<Vec<PathBuf>>, // Rutas de imágenes completamente cargadas (orden LRU por navegación)
    max_cached_images: usize,             // Límite de imágenes en memoria (legacy, usa trackers)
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

            // Estado de navegación (RF-30 a RF-36)
            folder_listing: RefCell::new(None),
            current_index: RefCell::new(None),

            // Precargas RF-34: previews de vecinas
            previews: RefCell::new(HashMap::new()),
            thumbnails: RefCell::new(HashMap::new()),

            // Control de memoria (T10d)
            cpu_tracker: RefCell::new(CpuCacheTracker::new(budget.clone())),
            gpu_tracker: RefCell::new(GpuCacheTracker::new(budget)),
            loaded_images: RefCell::new(Vec::new()), // Rutas de imágenes completamente cargadas (orden LRU por navegación)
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
        *self.folder_listing.borrow_mut() = Some(listing);
        *self.current_index.borrow_mut() = current_index;

        // Load image in background and send to UI thread
        background_loader.begin_load(
            &file_info,
            preview_width,
            preview_height,
            handle.hwnd(),
            image_sender.clone(),
        );

        // T10b: Precarga de imagen completa de vecinas (siguiente/anterior)
        // después de begin_load_neighbor, lanzar begin_load para la imagen
        // completa de vecinas inmediatas y almacenar en loaded_images
        // para control de memoria.
        if let Some(listing) = self.folder_listing.borrow().as_ref() {
            let files: Vec<_> = listing.files().cloned().collect();
            let total = files.len();
            let current = current_index.unwrap_or(0);

            // Siguiente (RF-32)
            if current + 1 < total {
                let next_file = &files[current + 1];
                // Precargar preview del vecino siguiente
                background_loader.begin_load_neighbor(
                    next_file,
                    preview_width,
                    preview_height,
                    handle.hwnd(),
                    image_sender.clone(),
                );
                // Precargar imagen completa del vecino siguiente
                background_loader.begin_load(
                    next_file,
                    preview_width,
                    preview_height,
                    handle.hwnd(),
                    image_sender.clone(),
                );
                self.loaded_images.borrow_mut().push(next_file.path());
            }

            // Anterior (RF-33)
            if current > 0 {
                let prev_file = &files[current - 1];
                // Precargar preview del vecino anterior
                background_loader.begin_load_neighbor(
                    prev_file,
                    preview_width,
                    preview_height,
                    handle.hwnd(),
                    image_sender.clone(),
                );
                // Precargar imagen completa del vecino anterior
                background_loader.begin_load(
                    prev_file,
                    preview_width,
                    preview_height,
                    handle.hwnd(),
                    image_sender.clone(),
                );
                self.loaded_images.borrow_mut().push(prev_file.path());
            }
        }

        // T10c: Precarga de previews en orden de navegación desde la imagen actual
        // hacia afuera: prev, next, prev-1, next-1, prev-2, next-2...
        // hasta precargar toda la carpeta o máximo 100 previews.
        if let Some(listing) = self.folder_listing.borrow().as_ref() {
            let files: Vec<_> = listing.files().cloned().collect();
            let total = files.len();
            let current = current_index.unwrap_or(0);

            // Generar índices en orden de navegación: prev, next, prev-1, next-1, ...
            let mut indices = Vec::new();
            let mut offset = 1;
            while indices.len() < 100 && (current >= offset || current + offset < total) {
                // Anterior (prev)
                if current >= offset {
                    indices.push(current - offset);
                }
                // Siguiente (next)
                if current + offset < total {
                    indices.push(current + offset);
                }
                offset += 1;
            }

            // Precargar previews en ese orden
            for idx in indices {
                let file = &files[idx];
                background_loader.begin_load_neighbor(
                    file,
                    preview_width,
                    preview_height,
                    handle.hwnd(),
                    image_sender.clone(),
                );
            }
        }

        // Set navigation callback: when a gallery thumbnail is clicked,
        // load that image in the background (gallery_current is updated
        // by the window procedure in WM_LBUTTONUP).
        let background_loader_for_nav = BackgroundImageLoader::new(&self.config);
        let hwnd = handle.hwnd();
        let image_sender_for_nav = image_sender.clone();
        handle.set_navigate_callback(Box::new(move |path: PathBuf| {
            // Re-create FileInfo from the clicked path to load it.
            if let Ok(file_info) = FileInfo::from_path(&path) {
                background_loader_for_nav.begin_load(
                    &file_info,
                    preview_width,
                    preview_height,
                    hwnd,
                    image_sender_for_nav.clone(),
                );
            }
        }));

        // Load gallery thumbnails in background for all images in the folder
        // (spec 002 T15): 64x64 for the current image, 40x40 for neighbors.
        if let Some(listing) = self.folder_listing.borrow().as_ref() {
            let current_index = *listing.current_index();
            for (index, file_info) in listing.files().collect::<Vec<_>>().into_iter().enumerate() {
                let thumb_size = if Some(index) == current_index { 64 } else { 40 };
                background_loader.begin_load_gallery_thumb(
                    file_info,
                    thumb_size,
                    thumb_size,
                    handle.hwnd(),
                    image_sender.clone(),
                );
            }
        }

        // Run the message loop - UI is responsive immediately!
        handle.run()?;

        Ok(())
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
}
