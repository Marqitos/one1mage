use crate::FileInfo;
use crate::MimeType;
use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::background_loader::BackgroundImageLoader;
use crate::display::{Display, DisplayHandle};
use crate::files::FolderListing;
use crate::launch_origin::{LaunchOrigin, detect, show_message_box};
use image::RgbaImage;
use log::error;
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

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

    // Control de memoria
    loaded_images: RefCell<Vec<PathBuf>>, // Rutas de imágenes completamente cargadas
    max_cached_images: usize,             // Límite de imágenes en memoria
}

impl Viewer {
    pub fn new(program: OsString, config: AppConfig, path: PathBuf) -> Self {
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

            // Control de memoria
            loaded_images: RefCell::new(Vec::new()),
            max_cached_images: 3, // Mantener: actual + vecinas inmediatas + 1 otra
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
