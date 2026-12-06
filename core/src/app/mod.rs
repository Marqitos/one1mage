//! App module - Application lifecycle and business logic
//!
//! This module contains the core application logic:
//! - Application configuration and storage paths
//! - Image resolution and caching
//! - Database integration
//! - Folder listing and navigation

pub mod config;

use std::ops::Deref;
use crate::database::memory::InMemoryImageDatabase;
use crate::database::sqlite::SqliteImageDatabase;
use crate::files::{FileInfo, FolderListing};
use crate::ImageDatabase;
use crate::storage::AppStoragePaths;
use crate::storage::file_system::FileStoragePaths;
use std::path::Path;
use crate::models::image_info::ImageInfo;

/// Stores singletons for use throughout the application
struct AppService {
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
    pub fn new(create_storage: bool) -> AppService{
        AppService {
            create_storage,
            database: None,
            storage_paths: None,
        }
    }

    pub fn database(&mut self) -> Box<&dyn ImageDatabase> {
        if self.database.is_none() {
            self.database = self.storage_paths().unwrap()
                .database().into();
        }
        
        Box::new(&self.database.unwrap())
    }

    pub fn storage_paths(&mut self) -> Result<Box<&dyn AppStoragePaths>, Box<dyn std::error::Error>> {
        match self.storage_paths {
            Some(storage_paths) => {
                Ok(Box::new(&(*storage_paths)))
            },
            None => {
                if let Some(local_app_data) = FileStoragePaths::local_app_data_dir() {
                    match FileStoragePaths::new(&local_app_data, self.create_storage) {
                        Ok(storage_paths) => {
                            self.storage_paths = Some(Box::new(storage_paths));
                            Ok(Box::new(&(*self.storage_paths.unwrap())))
                        },
                        Err(error) => {
                            eprintln!("no se ha podido crear la carpeta de configuración: {}", error);
                            Err(Box::new(std::io::Error::new(std::io::ErrorKind::PermissionDenied, error)))
                        }
                    }
                } else {
                    eprintln!("no se encontró la carpeta local de datos de Windows (LOCALAPPDATA)");
                    Err(Box::new(std::io::Error::new(std::io::ErrorKind::PermissionDenied,
                                                     "no se encontró la carpeta local de datos de Windows (LOCALAPPDATA)")))
                }
            }
        }
    }

    /// Main application entry point
    ///
    /// Load the image viewer with the specified file.
    pub fn run(image_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut app_service = AppService::new(true);
        let storage_paths = app_service.storage_paths()?;
        let mut database: Box<&dyn ImageDatabase> = app_service.database();

        // TODO: Mover usar un ImageService sin cache
        // Create image service

        // Resolve image info
        let file_info = FileInfo::from_path(image_path)
            .map_err(|error| format!("no se pudo inspeccionar '{}': {error}", image_path.display()))?;

        let image_info = database.get_by_path(&file_info);

        // Show window
        crate::window::Window::show(image_path, crate::window::WindowConfig {
            title: file_info.name().to_string_lossy().to_string(),
            ..Default::default()
        })?;

        // Get folder listing
        let folder_images = FolderListing::from_file_info(&file_info)?;

        // Ensure thumbnail cache directory exists
        let thumbnail_path = storage_paths.cache()
            .thumbnail(&image_info.hash());


        // Print info
        print_image_info(&image_info, &folder_images, &storage_paths, &thumbnail_path);

        Ok(())
    }
}


/// Print image information to console
fn print_image_info(
    info: &ImageInfo,
    folder_images: &FolderListing,
    storage_paths: &dyn AppStoragePaths,
    thumbnail_path: &Path,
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
            && index == *current_index { ">" } else { " " };
        println!("{marker} {}", file.name().to_string_lossy());
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::AppStoragePaths;
    use std::path::Path;

    #[test]
    fn app_storage_paths_use_a_per_user_local_directory() {
        let paths = AppStoragePaths::new(Path::new(r"C:\Users\test\AppData\Local"), false)
            .unwrap();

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