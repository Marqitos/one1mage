//! App module - Application lifecycle and business logic
//!
//! This module contains the core application logic:
//! - Application configuration and storage paths
//! - Image resolution and caching
//! - Database integration
//! - Folder listing and navigation

pub mod app_config;
mod background_loader;
pub mod resource_manager;
pub mod viewer;

pub use background_loader::LoadMessage;

use crate::ImageDatabase;
use crate::app::app_config::{AppConfig, ConfigPath};
use crate::app::resource_manager::ResourceManager;
#[cfg(test)]
use crate::files::FolderListing;
#[cfg(test)]
use crate::models::image_info::ImageInfo;
use crate::storage::AppStoragePaths;
use crate::storage::file_system::FileStoragePaths;
use crate::storage::null::NullStoragePaths;
use log::{info, warn};
use std::ffi::OsString;

pub trait AppRunner {
    fn config(&self) -> &AppConfig;
    fn program(&self) -> &OsString;
    fn run(&self) -> Result<(), Box<dyn std::error::Error>>;
}

/// Stores singletons for use throughout the application
pub struct AppService {
    // Config
    // - Create local storage folder if not exists
    create_storage: bool,
    // - UI language
    lang: String,
    // - Path por config and storage
    config_path: ConfigPath,
    // Singletons
    // - Database tier singleton
    database: Option<Box<dyn ImageDatabase>>,
    // - Local storage singleton
    storage: Option<Box<dyn AppStoragePaths>>,
    // - Localized resources
    resource_manager: Option<ResourceManager>,
}

impl AppService {
    /// Return a new AppService
    pub fn new(config: &AppConfig) -> AppService {
        info!(
            "Configuración aplicada: idioma={}, backend={}, log_level={}, storage_path={:?}, force_software={}, background={}",
            config.lang(),
            config.backend(),
            config.log_level(),
            config.storage_dir(),
            config.force_software(),
            config.background(),
        );

        AppService {
            create_storage: config.should_create_storage(),
            lang: config.lang().to_string(),
            config_path: config.storage_path().clone(),
            database: None,
            storage: None,
            resource_manager: None,
        }
    }

    pub fn database(&mut self) -> &dyn ImageDatabase {
        if self.database.is_none() {
            let storage = self.storage();
            self.database = Some(storage.database());
        }

        self.database.as_deref().unwrap()
    }

    pub fn storage(&mut self) -> &dyn AppStoragePaths {
        if self.storage.is_none()
            && let Some(custom_path) = self.config_path.custom()
        {
            match FileStoragePaths::new(custom_path, self.create_storage) {
                Ok(storage_paths) => {
                    info!(
                        "Configuración en la carpeta personalizada: {}",
                        storage_paths
                    );
                    self.storage = Some(Box::new(storage_paths));
                }
                Err(error) => {
                    warn!(
                        "no se ha podido crear la carpeta de configuración: {}",
                        error
                    );
                }
            }
        }
        if self.storage.is_none()
            && self.config_path.local_user()
            && let Some(local_app_data) = FileStoragePaths::local_app_data_dir()
        {
            match FileStoragePaths::new(&local_app_data, self.create_storage) {
                Ok(storage_paths) => {
                    info!(
                        "Configuración en la carpeta `local app data`: {}",
                        storage_paths
                    );
                    self.storage = Some(Box::new(storage_paths));
                }
                Err(error) => {
                    warn!(
                        "no se ha podido crear la carpeta de configuración: {}",
                        error
                    );
                }
            }
        }
        if self.storage.is_none()
            && self.config_path.machine()
            && let Some(program_data) = FileStoragePaths::program_data_dir()
        {
            match FileStoragePaths::new(&program_data, self.create_storage) {
                Ok(storage_paths) => {
                    info!(
                        "Configuración en la carpeta `program data`: {}",
                        storage_paths
                    );
                    self.storage = Some(Box::new(storage_paths));
                }
                Err(error) => {
                    warn!(
                        "no se ha podido crear la carpeta de configuración: {}",
                        error
                    );
                }
            }
        }
        if self.storage.is_none() {
            self.storage = Some(Box::new(NullStoragePaths::new()));
        }

        self.storage.as_ref().unwrap().as_ref()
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
}

/// Print image information to console
#[cfg(test)]
fn print_image_info(
    info: &ImageInfo,
    folder_images: &FolderListing,
    storage_paths: &dyn AppStoragePaths,
) {
    println!("Ruta: {:?}", info.file.path());
    println!("Carpeta: {:?}", info.file.folder());
    println!("Nombre del fichero: {:?}", info.file.name());
    println!("Tamaño: {} bytes", info.file.file_size());
    println!("SHA-256: {}", info.hash);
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
    use super::*;
    use crate::storage::AppStoragePaths;
    use crate::storage::file_system::FileStoragePaths;
    use log::LevelFilter;
    use std::path::Path;

    #[test]
    fn app_service_uses_custom_storage_and_caches_singletons() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let mut service = AppService::new(&config);

        assert_eq!(
            service.storage().data_dir(),
            Some(temp_dir.path().join("One1mage").as_path())
        );
        assert!(
            service
                .database()
                .as_any()
                .is::<crate::database::memory::InMemoryImageDatabase>()
        );
        assert_eq!(service.text("non_existent_key"), "non_existent_key");
        assert_eq!(service.resource_manager().lang(), "en");
    }

    #[test]
    fn file_storage_paths_open_database_and_expose_all_paths() {
        let temp_dir = tempfile::tempdir().unwrap();
        let paths = FileStoragePaths::new(temp_dir.path(), true).unwrap();

        assert_eq!(
            paths.database_file(),
            temp_dir.path().join("One1mage").join("1mage.sqlite3")
        );
        assert_eq!(
            paths.cache().path(),
            temp_dir.path().join("One1mage").join("cache").as_path()
        );
        assert_eq!(
            paths.data_dir(),
            Some(temp_dir.path().join("One1mage").as_path())
        );
        assert!(
            paths
                .database()
                .as_any()
                .is::<crate::database::sqlite::SqliteImageDatabase>()
        );
        assert_eq!(
            format!("{paths}"),
            temp_dir.path().join("One1mage").display().to_string()
        );
    }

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

    #[test]
    fn app_config_default() {
        let config = AppConfig::default();
        assert!(config.should_create_storage());
        assert_eq!(config.lang(), "es");
    }

    #[test]
    fn app_config_new() {
        let config = AppConfig::new(false, "es".to_string(), LevelFilter::Off);
        assert!(!config.should_create_storage());
        assert_eq!(config.lang(), "es");
    }

    #[test]
    fn resource_service_new() {
        let service = ResourceManager::new("en");
        assert_eq!(service.lang(), "en");
    }

    #[test]
    fn resource_service_text_fallback() {
        let service = ResourceManager::new("en");
        // Non-existent key should return the key itself
        let result = service.text("non_existent_key");
        assert_eq!(result, "non_existent_key");
    }

    #[test]
    fn print_image_info_reports_the_loaded_image_and_folder() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let copied = temp_dir.path().join("image.jpg");
        std::fs::copy(&fixture, &copied).unwrap();
        let file = crate::FileInfo::from_path(&copied).unwrap();
        let bytes = std::fs::read(&copied).unwrap();
        let info = ImageInfo::from_file_n_data(file, &bytes).unwrap();
        let folder = FolderListing::from_path(&copied).unwrap();

        print_image_info(&info, &folder, &NullStoragePaths::new());
    }
}
