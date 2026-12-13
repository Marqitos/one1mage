//! Tests for the new app module structure

use crate::app::{AppConfig, StorageService, ResourceService, BackgroundImageLoader};
use crate::app::service_traits::{StorageService as StorageServiceTrait, ResourceService as ResourceServiceTrait, BackgroundImageLoader as BackgroundImageLoaderTrait};
use crate::files::FileInfo;
use crate::storage::Cache;
use crate::ImageDatabase;
use image::RgbaImage;
use std::sync::mpsc;

#[cfg(test)]
mod tests {
    use crate::app::ResourceManager;
    use super::*;

    #[test]
    fn app_config_default() {
        let config = AppConfig::default();
        assert!(config.should_create_storage());
        assert_eq!(config.lang(), "en");
    }

    #[test]
    fn app_config_new() {
        let config = AppConfig::new(false, "es".to_string());
        assert!(!config.should_create_storage());
        assert_eq!(config.lang(), "es");
    }

    #[test]
    fn storage_service_new() {
        let service = StorageService::new(true);
        // Just verify it can be created
        assert!(true);
    }

    #[test]
    fn resource_service_new() {
        let service = ResourceManager::new("en");
        assert_eq!(service.lang(), "en");
    }

    #[test]
    fn resource_service_text_fallback() {
        let mut service = ResourceManager::new("en");
        // Non-existent key should return the key itself
        let result = service.text("non_existent_key");
        assert_eq!(result, "non_existent_key");
    }

    #[test]
    fn background_image_loader_new() {
        let cache = Cache(std::path::PathBuf::new());
        let database = crate::database::memory::InMemoryImageDatabase::new();
        let loader = BackgroundImageLoader::new(cache, Box::new(database));
        // Just verify it can be created
        assert!(true);
    }

    #[test]
    fn storage_service_implements_trait() {
        let mut service = StorageService::new(true);
        let _cache = service.cache();
        let _database = service.database();
        // Verify it implements the trait
        let _: &mut dyn StorageServiceTrait = &mut service;
    }

    #[test]
    fn background_image_loader_implements_trait() {
        let cache = Cache(std::path::PathBuf::new());
        let database = crate::database::memory::InMemoryImageDatabase::new();
        let loader = BackgroundImageLoader::new(cache, Box::new(database));
        // Verify it implements the trait
        let _: &dyn BackgroundImageLoaderTrait = &loader;
    }
}