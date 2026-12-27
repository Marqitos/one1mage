pub mod file_system;
pub mod null;

use crate::ImageDatabase;
use log::{error, warn};
use std::fs::File;
use std::path::{Path, PathBuf};

/// Cache directory structure
#[derive(Clone)]
pub struct Cache(pub PathBuf);

/// Application storage paths (database, cache)
pub trait AppStoragePaths: Send + Sync {
    /// Get database file path, if available
    fn database(&self) -> Box<dyn ImageDatabase>;
    /// Get cache directory
    fn cache(&self) -> Cache;
    /// Get app data directory, if available
    fn data_dir(&self) -> Option<&Path>;
}

impl Cache {
    /// Get the cache root path
    pub fn path(&self) -> &PathBuf {
        &self.0
    }

    /// Get thumbnail path for a hash (uses sharding: first 2 chars / thumb / rest)
    pub fn thumbnail_path(cache_dir: &Path, hash: &crate::SHA256) -> PathBuf {
        cache_dir.join(hash.first()).join("thumb").join(hash.last())
    }

    /// Get thumbnail for a hash
    pub fn thumbnail(&self, hash: &crate::SHA256) -> Option<File> {
        let path = Cache::thumbnail_path(&self.0, hash);
        if path.exists() && path.is_file() {
            match File::open(&path) {
                Ok(file) => Some(file),
                Err(error) => {
                    error!("Error al cargar la miniatura: {}", error);
                    None
                }
            }
        } else {
            if let Some(parent) = path.parent() {
                match std::fs::create_dir_all(parent) {
                    Ok(_) => (),
                    Err(error) => {
                        error!(
                            "Error al crear la estructura de cache de archivos: {}",
                            error
                        );
                    }
                };
            } else {
                warn!("no se pudo determinar la carpeta de la miniatura");
            }
            None
        }
    }

    /// Load or generate a preview image at the specified dimensions
    pub fn preview(
        &self,
        info: &crate::models::image_info::ImageInfo,
        preview_width: u32,
        preview_height: u32,
        _thumbnail: Option<image::RgbaImage>,
    ) -> image::RgbaImage {
        // Try to load from cache first
        let preview_path = self
            .0
            .join(info.hash.first())
            .join("preview")
            .join(format!("{}x{}.png", preview_width, preview_height));

        if preview_path.exists()
            && preview_path.is_file()
            && let Ok(image) = image::open(&preview_path)
        {
            return image.into_rgba8();
        }

        // Generate preview from original image
        let original_path = info.file.path();
        if let Ok(image) = image::open(&original_path) {
            let preview = image.resize(
                preview_width,
                preview_height,
                image::imageops::FilterType::Lanczos3,
            );

            // Save to cache for future use
            if let Some(parent) = preview_path.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            let _ = preview.save(&preview_path);

            return preview.into_rgba8();
        }

        // Fallback: return a placeholder
        image::RgbaImage::new(preview_width.max(1), preview_height.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileInfo;
    use crate::models::image_info::ImageInfo;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn cache_paths_and_preview_generation_work() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file = FileInfo::from_path(&fixture).unwrap();
        let bytes = fs::read(&fixture).unwrap();
        let info = ImageInfo::from_file_n_data(file, &bytes).unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));

        assert_eq!(
            Cache::thumbnail_path(cache.path(), &info.hash),
            cache
                .path()
                .join(info.hash.first())
                .join("thumb")
                .join(info.hash.last())
        );
        assert!(cache.thumbnail(&info.hash).is_none());

        let preview = cache.preview(&info, 200, 200, None);
        assert!(preview.width() <= 200);
        assert!(preview.height() <= 200);
        assert_eq!(
            cache.preview(&info, 200, 200, None).dimensions(),
            preview.dimensions()
        );
    }
}
