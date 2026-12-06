//! In memory database implementation
//!
//! Implementation that allows the application to function without
//! persistent caching when the database file cannot be accessed.

use std::collections::HashMap;
use crate::{ImageDatabase, SHA256};
use crate::files::FileInfo;
use crate::models::image_info::ImageInfo;

/// In memory image database - no persistent storage
///
/// All operations succeed but return in memory data.
/// Allows the application to continue functioning without a database.
#[derive(Debug, Clone, Default)]
pub struct InMemoryImageDatabase {
    paths: HashMap<(String, String), SHA256>,
    images: HashMap<SHA256, (u32, u32, String)>,
}

impl InMemoryImageDatabase {
    pub fn new() -> InMemoryImageDatabase {
        InMemoryImageDatabase {
            paths: HashMap::new(),
            images: HashMap::new(),
        }
    }
}

impl ImageDatabase for InMemoryImageDatabase {
    fn get_by_path(&self, file: &FileInfo) -> Option<ImageInfo> {
        let option_hash = self.paths.iter()
            .find(|item| {

                false
            })
            .map(|item| {
                item.1
            });
        if let Some(hash) = option_hash {
            self.get_by_hash(file, hash)
        } else {
            None
        }
    }

    fn get_by_hash(&self, file: &FileInfo, hash: &SHA256) -> Option<ImageInfo> {
        if let Some(tuple) = self.images.get(hash) {
            Some(ImageInfo {
                file: file.clone(),
                hash: hash.clone(),
                width: tuple.0,
                height: tuple.1,
                mime_type: tuple.2.clone(),
            })
        } else {
            None
        }
    }

    fn add_file_location(&mut self, image: &ImageInfo) -> Result<(), Box<dyn std::error::Error>> {
        self.paths.insert(
            (image.file.folder().canonical_name().to_string(), image.file.canonical_name().to_string()),
            image.hash.clone()
        );
        Ok(())
    }

    fn store_image_file(&mut self, _image: &ImageInfo) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }

    fn as_dynamic(&self) -> &dyn ImageDatabase {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::ImageDatabase;
    use crate::files::FileInfo;
    use crate::SHA256;

    #[test]
    fn null_database_returns_none_for_find_by_path() {
        let db = InMemoryImageDatabase::new();
        let file = FileInfo::sample_file(r"c:\images", "test.png");
        let result = db.get_by_path(&file);
        assert!(result.is_none());
    }

    #[test]
    fn null_database_returns_none_for_find_by_hash() {
        let db = InMemoryImageDatabase::new();
        let file = FileInfo::sample_file(r"c:\images", "test.png");
        let hash = SHA256::new("a".repeat(64)).unwrap();
        let result = db.get_by_hash(&file, &hash);
        assert!(result.is_none());
    }

    #[test]
    fn null_database_add_file_location_succeeds() {
        let mut db = InMemoryImageDatabase::new();
        let file = FileInfo::sample_file(r"c:\images", "test.png");
        let hash = SHA256::new("a".repeat(64)).unwrap();
        let image = ImageInfo {
            file,
            hash,
            width: 100,
            height: 100,
            mime_type: "image/png".to_owned(),
        };
        let result = db.add_file_location(&image);
        assert!(result.is_ok());
    }

    #[test]
    fn null_database_store_image_file_succeeds() {
        let mut db = InMemoryImageDatabase::new();
        let file = FileInfo::sample_file(r"c:\images", "test.png");
        let hash = SHA256::new("a".repeat(64)).unwrap();
        let image = ImageInfo {
            file,
            hash,
            width: 100,
            height: 100,
            mime_type: "image/png".to_owned(),
        };
        let result = db.store_image_file(&image);
        assert!(result.is_ok());
    }

    #[test]
    fn null_database_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<InMemoryImageDatabase>();
    }
}