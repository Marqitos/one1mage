//! App module - Application lifecycle and business logic
//!
//! This module contains the core application logic:
//! - Application configuration and storage paths
//! - Image resolution and caching
//! - Database integration
//! - Folder listing and navigation

mod resource_manager;

use crate::ImageDatabase;
use crate::app::resource_manager::ResourceManager;
use crate::files::{FileInfo, FolderListing};
use crate::models::image_info::ImageInfo;
use crate::storage::AppStoragePaths;
use crate::storage::file_system::FileStoragePaths;
use image::RgbaImage;
use log::{error, info, warn};
use std::path::{Path, PathBuf};
use std::thread;
use crate::storage::null::NullStoragePaths;

/// Stores singletons for use throughout the application
pub struct AppService {
    // Config
    // - Create local storage folder if not exists
    create_storage: bool,
    // - UI language
    lang: String,
    // Singletons
    // - Database tier singleton
    database: Option<Box<dyn ImageDatabase>>,
    // - Local storage singleton
    storage_paths: Option<Box<dyn AppStoragePaths>>,
    // - Localized resources
    resource_manager: Option<ResourceManager>,
}

impl AppService {
    /// Return a new AppService
    pub fn new(create_storage: bool, lang: String) -> AppService {
        AppService {
            create_storage,
            lang,
            database: None,
            storage_paths: None,
            resource_manager: None,
        }
    }

    pub fn database(&mut self) -> &dyn ImageDatabase {
        if self.database.is_none() {
            let storage = self
                .storage_paths();
            self.database = Some(storage.database());
        }

        self.database.as_deref().unwrap()
    }

    pub fn storage_paths(&mut self) -> &dyn AppStoragePaths {
        if self.storage_paths.is_none() &&
            let Some(local_app_data) = FileStoragePaths::local_app_data_dir() {
            match FileStoragePaths::new(&local_app_data, self.create_storage) {
                Ok(storage_paths) => {
                    info!("Configuración en la carpeta `local app data`: {}", storage_paths);
                    self.storage_paths = Some(Box::new(storage_paths));
                }
                Err(error) => {
                    warn!(
                        "no se ha podido crear la carpeta de configuración: {}",
                        error
                    );
                }
            }
        }
        if self.storage_paths.is_none() &&
            let Some(program_data) = FileStoragePaths::program_data_dir() {
            match FileStoragePaths::new(&program_data, self.create_storage) {
                Ok(storage_paths) => {
                    info!("Configuración en la carpeta `program data`: {}", storage_paths);
                    self.storage_paths = Some(Box::new(storage_paths));
                }
                Err(error) => {
                    warn!(
                        "no se ha podido crear la carpeta de configuración: {}",
                        error
                    );
                }
            }
        }
        if self.storage_paths.is_none() {
            self.storage_paths = Some(Box::new(NullStoragePaths::new()));
        }

        self.storage_paths.as_ref().unwrap().as_ref()
    }

    pub fn text(&mut self, key: &str) -> String {
        if let Some(resource_manager) = &self.resource_manager {
            resource_manager.text(key)
        } else {
            let resource_manager = ResourceManager::new(self.lang.as_ref());
            let result = resource_manager.text(key);
            self.resource_manager = Some(resource_manager);
            result
        }
    }

    pub fn resource_manager(&mut self) -> &ResourceManager {
        if self.resource_manager.is_none() {
            let resource_manager = ResourceManager::new(self.lang.as_ref());
            self.resource_manager = Some(resource_manager);
        }
        self.resource_manager.as_ref().unwrap()
    }

    /// Main application entry point
    ///
    /// Load the image viewer with the specified file.
    pub fn run(image_path: &Path) -> Result<(), Box<dyn std::error::Error>> {

        // Get folder info first (doesn't need database)
        let file_info = FileInfo::from_path(image_path).map_err(|error| {
            error!(
                "no se pudo inspeccionar '{}': {error}",
                image_path.display()
            );
            error
        })?;

        // Show window using Display (without image initially) - UI appears immediately!
        let mut display = crate::display::Display::default();
        let handle = display.show_window()?;
        let (preview_width, preview_height) = handle.preview_dimensions();
        
        // Get the sender for background thread to send images
        let image_sender = handle.image_sender().expect("image sender should be available");

        // Load image in background thread
        let bg_file_info = file_info.clone();

        thread::spawn(move || {
            let mut app_service = AppService::new(true, "es".to_string());
            // Get storage paths
            let cache_path: PathBuf;
            {
                let storage_paths = app_service.storage_paths();
                cache_path = storage_paths.cache().path().to_path_buf();
            }
            // Get database
            let database = app_service.database();

            // Get database and image info first
            let option_info = database.get_by_path(&bg_file_info);

            let image: RgbaImage;
            let _image_info = match option_info {
                Some(info) => {
                    // Load preview from cache
                    let cache = crate::storage::Cache(cache_path);
                    image = cache.preview(&info, preview_width, preview_height, None);
                    info
                }
                None => {
                    // Load full image from file
                    let (loaded_image, bytes) = bg_file_info.load_image().unwrap();
                    let image_info = ImageInfo::from_file_n_data(bg_file_info, &bytes).unwrap();
                    image = loaded_image;
                    image_info
                }
            };
            // Send image to UI thread via channel + PostMessage
            let _ = image_sender.send(image);

            let folder_images = FolderListing::from_file_info(&file_info);

        });

        /*
        // Print info while image loads (non-blocking)
        if let Some(ref info) = option_info {
            print_image_info(info, &folder_images, storage_paths);
        } else {
            // If no cached info, print after loading (will be printed when image arrives)
            // We could also print a "loading..." message here
        }
         */

        // Run the message loop - UI is responsive immediately!
        handle.run()?;

        Ok(())
    }
}
/// Print image information to console
fn print_image_info(
    info: &ImageInfo,
    folder_images: &FolderListing,
    storage_paths: &dyn AppStoragePaths,
) {
    println!("Ruta: {:?}", info.file.path());
    println!("Carpeta: {:?}", info.file.folder());
    println!("Nombre del fichero: {:?}", info.file.name());
    println!("Tamaño: {} bytes", info.file.file_size());
    println!("SHA-256: {}", &info.hash);
    println!("Dimensiones: {}x{}", info.width, info.height);
    println!("Tipo MIME: {}", info.mime_type);
    println!("Base de datos: {:?}", storage_paths.database());
    println!("Caché: {:?}", storage_paths.cache().path());
    println!("Archivos de la carpeta:");
    println!(
        "Orden: {}",
        if folder_images.used_explorer_order() {
            "vista abierta del Explorador"
        } else {
            "nombre natural (fallback; no se encontró la vista)"
        }
    );
    for (index, file) in folder_images.files().enumerate() {
        let marker = if let Some(current_index) = folder_images.current_index()
            && index == *current_index
        {
            ">"
        } else {
            " "
        };
        println!("{marker} {}", file.name().to_string_lossy());
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::AppStoragePaths;
    use crate::storage::file_system::FileStoragePaths;
    use std::path::Path;

    #[test]
    fn app_storage_paths_use_a_per_user_local_directory() {
        let paths =
            FileStoragePaths::new(Path::new(r"C:\Users\test\AppData\Local"), false).unwrap();

        assert_eq!(
            paths.database_file(),
            Path::new(r"C:\Users\test\AppData\Local\One1mage\1mage.sqlite3")
        );
        assert_eq!(
            paths.cache().path(),
            Path::new(r"C:\Users\test\AppData\Local\One1mage\cache")
        );
    }
}
