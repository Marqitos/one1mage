//! App module - Application lifecycle and business logic
//!
//! This module contains the core application logic:
//! - Application configuration and storage paths
//! - Image resolution and caching
//! - Database integration
//! - Folder listing and navigation

pub mod config;
pub mod image_service;

use crate::app::config::AppStoragePaths;
use crate::app::image_service::ImageService;
use crate::database::ImageDatabase;
use crate::files::{FileInfo, FolderListing};
use std::path::Path;

/// Main application entry point
pub fn run(image_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    // Initialize storage paths
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
        .ok_or("no se encontró la carpeta local de datos de Windows (LOCALAPPDATA)")?;
    
    let storage_paths = AppStoragePaths::new(&local_app_data);
    
    // Ensure database directory exists
    std::fs::create_dir_all(
        storage_paths
            .database_file()
            .parent()
            .ok_or("no se pudo determinar la carpeta de la base de datos")?,
    )?;
    
    // Open database
    let database = ImageDatabase::open(&storage_paths.database_file())?;
    
    // Create image service
    let image_service = ImageService::new(database, storage_paths);
    
    // Resolve image info
    let file = FileInfo::from_path(image_path)
        .map_err(|error| format!("no se pudo inspeccionar '{}': {error}", image_path.display()))?;
    
    let info = image_service.resolve_image_info(image_path, file)?;
    
    // Get folder listing
    let folder_images = FolderListing::from_file_info(&info.file)?;
    
    // Ensure thumbnail cache directory exists
    let thumbnail_path = image_service.storage_paths().cache().thumbnail_path(&info.hash)?;
    std::fs::create_dir_all(
        thumbnail_path
            .parent()
            .ok_or("no se pudo determinar la carpeta de la miniatura")?,
    )?;
    
    // Print info
    print_image_info(&info, &folder_images, &thumbnail_path);
    
    // Show window
    crate::window::Window::show(image_path, crate::window::WindowConfig {
        title: info.file.name().to_string_lossy().to_string(),
        ..Default::default()
    })?;
    
    Ok(())
}

/// Print image information to console
fn print_image_info(
    info: &crate::app::image_service::ResolvedImageInfo,
    folder_images: &FolderListing,
    thumbnail_path: &Path,
) {
    println!("Ruta: {:?}", info.file.folder().path().join(info.file.name()));
    println!("Carpeta: {:?}", info.file.folder());
    println!("Nombre del fichero: {:?}", info.file.name());
    println!("Tamaño: {} bytes", info.file.file_size());
    println!("SHA-256: {}", &info.hash);
    println!("Dimensiones: {}x{}", info.width, info.height);
    println!("Tipo MIME: {}", info.mime_type);
    println!("Base de datos: {:?}", info.storage_paths.database_file());
    println!("Caché: {:?}", info.storage_paths.cache().path());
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
    use super::*;
    use crate::app::config::AppStoragePaths;
    use std::path::Path;

    #[test]
    fn app_storage_paths_use_a_per_user_local_directory() {
        let paths = AppStoragePaths::new(Path::new(r"C:\Users\test\AppData\Local"));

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