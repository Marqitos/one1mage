//! App module - Application lifecycle and business logic
//!
//! This module contains the core application logic:
//! - Application configuration and storage paths
//! - Image resolution and caching
//! - Database integration
//! - Folder listing and navigation

use crate::ImageDatabase;
use crate::files::{FileInfo, FolderListing};
use crate::models::image_info::ImageInfo;
use crate::storage::AppStoragePaths;
use crate::storage::file_system::FileStoragePaths;
use log::{debug, warn};
use std::path::Path;

/// Stores singletons for use throughout the application
pub struct AppService {
    // Config
    // Create local storage folder if not exists
    create_storage: bool,
    // Singletons
    // - Database tier singleton
    database: Option<Box<dyn ImageDatabase>>,
    // - Local storage singleton
    storage_paths: Option<Box<dyn AppStoragePaths>>,
}

impl AppService {
    /// Return a new AppService
    pub fn new(create_storage: bool) -> AppService {
        AppService {
            create_storage,
            database: None,
            storage_paths: None,
        }
    }

    pub fn database(&mut self) -> &dyn ImageDatabase {
        if self.database.is_none() {
            let storage = self
                .storage_paths
                .as_ref()
                .expect("storage_paths must be initialized");
            self.database = Some(storage.database());
        }

        self.database.as_deref().unwrap()
    }

    pub fn storage_paths(&mut self) -> Result<&dyn AppStoragePaths, Box<dyn std::error::Error>> {
        if self.storage_paths.is_none() {
            if let Some(local_app_data) = FileStoragePaths::local_app_data_dir() {
                match FileStoragePaths::new(&local_app_data, self.create_storage) {
                    Ok(storage_paths) => {
                        debug!("Using local app data directory:{}", storage_paths);
                        self.storage_paths = Some(Box::new(storage_paths));
                    }
                    Err(error) => {
                        warn!(
                            "no se ha podido crear la carpeta de configuración: {}",
                            error
                        );
                        return Err(Box::new(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            error,
                        )));
                    }
                }
            } else {
                let message = "no se encontró la carpeta local de datos de Windows (LOCALAPPDATA)";
                warn!("{}", message);
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    message,
                )));
            }
        }

        Ok(self.storage_paths.as_ref().unwrap().as_ref())
    }

    /// Main application entry point
    ///
    /// Load the image viewer with the specified file.
    pub fn run(image_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut app_service = AppService::new(true);

        // Get folder listing first (doesn't need database)
        let file_info = FileInfo::from_path(image_path).map_err(|error| {
            format!(
                "no se pudo inspeccionar '{}': {error}",
                image_path.display()
            )
        })?;

        let folder_images = FolderListing::from_file_info(&file_info)?;

        // Get database and image info first
        let database = app_service.database();
        let image_info = database.get_by_path(&file_info);

        // Get storage paths
        let storage_paths = app_service.storage_paths()?;

        let thumbnail_path = if let Some(ref info) = image_info {
            Some(storage_paths.cache().thumbnail_path(&info.hash))
        } else {
            None
        };

        // Show window
        crate::window::Window::show(
            image_path,
            crate::window::WindowConfig {
                title: file_info.name().to_string_lossy().to_string(),
                ..Default::default()
            },
        )?;

        // Print info
        if let Some(ref info) = image_info {
            print_image_info(
                info,
                &folder_images,
                storage_paths,
                thumbnail_path.as_deref(),
            );
        }

        Ok(())
    }
}
/// Print image information to console
fn print_image_info(
    info: &ImageInfo,
    folder_images: &FolderListing,
    storage_paths: &dyn AppStoragePaths,
    thumbnail_path: Option<&Path>,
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
    println!("Ruta de miniatura: {:?}", thumbnail_path);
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
