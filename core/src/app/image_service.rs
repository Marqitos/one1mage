//! Image service - Core business logic for image resolution and caching
//!
//! Handles:
//! - Reading image metadata (dimensions, MIME type)
//! - SHA-256 hashing
//! - Database caching (by path+size, then by hash)
//! - MIME type validation

use crate::database::ImageDatabase;
use crate::app::config::AppStoragePaths;
use crate::files::FileInfo;
use crate::SHA256;
use std::io;
use std::path::Path;

/// Resolved image information with all metadata
#[derive(Clone, Debug)]
pub struct ResolvedImageInfo {
    pub file: FileInfo,
    pub hash: SHA256,
    pub width: u32,
    pub height: u32,
    pub mime_type: String,
    pub storage_paths: AppStoragePaths,
}

/// Image service for resolving and caching image information
pub struct ImageService {
    database: ImageDatabase,
    storage_paths: AppStoragePaths,
}

impl ImageService {
    /// Create a new image service
    pub fn new(database: ImageDatabase, storage_paths: AppStoragePaths) -> Self {
        Self {
            database,
            storage_paths,
        }
    }
    
    /// Get storage paths
    pub fn storage_paths(&self) -> &AppStoragePaths {
        &self.storage_paths
    }
    
    /// Get database reference
    pub fn database(&self) -> &ImageDatabase {
        &self.database
    }
    
    /// Resolve image info with caching
    /// 
    /// 1. Try to find by path + file size in database
    /// 2. Try to find by hash in database
    /// 3. Read image, compute hash, store in database
    pub fn resolve_image_info(
        &self,
        path: &Path,
        file: FileInfo,
    ) -> Result<ResolvedImageInfo, Box<dyn std::error::Error>> {
        // Try path + size cache
        if let Some(image) = self.database.find_by_path(&file)? {
            validate_cached_mime(&file, &image.mime_type)?;
            return Ok(ResolvedImageInfo {
                file,
                hash: image.hash,
                width: image.width,
                height: image.height,
                mime_type: image.mime_type,
                storage_paths: self.storage_paths.clone(),
            });
        }

        // Compute hash
        let hash = SHA256::from_file(path)?;
        
        // Try hash cache
        if let Some(image) = self.database.find_by_hash(&file, &hash)? {
            validate_cached_mime(&file, &image.mime_type)?;
            self.database.add_file_location(&image)?;
            return Ok(ResolvedImageInfo {
                file,
                hash,
                width: image.width,
                height: image.height,
                mime_type: image.mime_type,
                storage_paths: self.storage_paths.clone(),
            });
        }

        // Read image and store
        let image = read_image_info(path, file.clone(), hash.clone())?;
        self.database.store_image_file(&image)?;
        
        Ok(ResolvedImageInfo {
            file,
            hash,
            width: image.width,
            height: image.height,
            mime_type: image.mime_type,
            storage_paths: self.storage_paths.clone(),
        })
    }
}

/// Read image info from file (dimensions, MIME type)
fn read_image_info(path: &Path, file: FileInfo, hash: SHA256) -> io::Result<crate::database::ImageFile> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let actual_mime_type = match reader.format() {
        Some(image::ImageFormat::Jpeg) => "image/jpeg",
        Some(image::ImageFormat::Png) => "image/png",
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "el contenido no es una imagen JPEG o PNG válida",
            ));
        }
    };
    if actual_mime_type != file.expected_mime_type() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "el formato del contenido no coincide con la extensión del archivo",
        ));
    }
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;

    Ok(crate::database::ImageFile {
        file,
        hash,
        width,
        height,
        mime_type: actual_mime_type.to_owned(),
    })
}

/// Validate that cached MIME type matches file extension
fn validate_cached_mime(file: &FileInfo, mime_type: &str) -> io::Result<()> {
    if mime_type == file.expected_mime_type() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "el formato MIME almacenado no coincide con la extensión del archivo",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::ImageDatabase;
    use crate::app::config::AppStoragePaths;
    use image::{DynamicImage, ImageFormat};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::path::{Path, PathBuf};

    static NEXT_TEMP_FILE_ID: AtomicU64 = AtomicU64::new(0);

    struct TemporaryFile(PathBuf);

    impl TemporaryFile {
        fn new(extension: &str) -> Self {
            let format = match extension.to_ascii_lowercase().as_str() {
                "jpg" | "jpeg" | "jpe" | "jfif" => ImageFormat::Jpeg,
                "png" => ImageFormat::Png,
                _ => panic!("unsupported test image extension"),
            };
            Self::with_format(extension, format)
        }

        fn with_format(extension: &str, format: ImageFormat) -> Self {
            let path = std::env::temp_dir().join(format!(
                "one1mage-test-{}-{}.{}",
                std::process::id(),
                NEXT_TEMP_FILE_ID.fetch_add(1, Ordering::Relaxed),
                extension
            ));
            DynamicImage::new_rgb8(2, 3)
                .save_with_format(&path, format)
                .unwrap();
            Self(path)
        }

        fn with_bytes(extension: &str, contents: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "one1mage-test-{}-{}.{}",
                std::process::id(),
                NEXT_TEMP_FILE_ID.fetch_add(1, Ordering::Relaxed),
                extension
            ));
            std::fs::write(&path, contents).unwrap();
            Self(path)
        }
    }

    impl Drop for TemporaryFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    struct TemporaryDatabase(PathBuf);

    impl TemporaryDatabase {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "one1mage-resolution-test-{}-{}.sqlite",
                std::process::id(),
                NEXT_TEMP_FILE_ID.fetch_add(1, Ordering::Relaxed)
            ));
            Self(path)
        }
    }

    impl Drop for TemporaryDatabase {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn read_image_info_rejects_content_that_does_not_match_extension() {
        let path = TemporaryFile::with_format("jpg", ImageFormat::Png);
        let file = FileInfo::from_path(&path.0).unwrap();

        let error = read_image_info(&path.0, file, SHA256::new("a".repeat(64)).unwrap()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn read_image_info_returns_hash_dimensions_and_detected_mime() {
        let path = TemporaryFile::new("png");
        let file = FileInfo::from_path(&path.0).unwrap();
        let hash = SHA256::from_file(&path.0).unwrap();

        let info = read_image_info(&path.0, file, hash.clone()).unwrap();

        assert_eq!(info.hash, hash);
        assert_eq!((info.width, info.height), (2, 3));
        assert_eq!(info.mime_type, "image/png");
    }

    #[test]
    fn resolve_image_info_uses_the_path_and_size_cache_before_reading_contents() {
        let contents = b"changed but same-sized invalid image";
        let path = TemporaryFile::with_bytes("png", contents);
        let file = FileInfo::from_path(&path.0).unwrap();
        let cached = crate::database::ImageFile {
            file: file.clone(),
            hash: SHA256::new("c".repeat(64)).unwrap(),
            width: 7,
            height: 9,
            mime_type: "image/png".to_owned(),
        };
        let database_path = TemporaryDatabase::new();
        let database = ImageDatabase::open(&database_path.0).unwrap();
        database.store_image_file(&cached).unwrap();
        let service = ImageService::new(database, AppStoragePaths::new(&std::env::temp_dir()));

        let resolved = service.resolve_image_info(&path.0, file).unwrap();

        assert_eq!(resolved.hash, cached.hash);
        assert_eq!((resolved.width, resolved.height), (7, 9));
    }

    #[test]
    fn resolve_image_info_reuses_hash_for_duplicate_file_paths() {
        let original = TemporaryFile::new("png");
        let original_bytes = std::fs::read(&original.0).unwrap();
        let duplicate = TemporaryFile::with_bytes("png", &original_bytes);
        let database_path = TemporaryDatabase::new();
        let database = ImageDatabase::open(&database_path.0).unwrap();
        let service = ImageService::new(database, AppStoragePaths::new(&std::env::temp_dir()));

        let original_info = service.resolve_image_info(&original.0, FileInfo::from_path(&original.0).unwrap()).unwrap();
        let duplicate_info = service.resolve_image_info(&duplicate.0, FileInfo::from_path(&duplicate.0).unwrap()).unwrap();

        assert_eq!(duplicate_info.hash, original_info.hash);
        assert_eq!(duplicate_info.mime_type, original_info.mime_type);
        assert!(
            service.database().find_by_path(&duplicate_info.file).unwrap().is_some()
        );
    }
}