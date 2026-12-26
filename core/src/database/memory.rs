//! In memory database implementation
//!
//! Implementation that allows the application to function without
//! persistent caching when the database file cannot be accessed.

use crate::files::FileInfo;
use crate::models::image_info::ImageInfo;
use crate::{ImageDatabase, SHA256};
use std::any::Any;
use std::collections::HashMap;
use std::fmt::{Display, Formatter};

/// In memory image database - no persistent storage
///
/// All operations succeed but return in memory data.
/// Allows the application to continue functioning without a database.
#[derive(Debug, Clone, Default)]
pub struct InMemoryImageDatabase {
    paths: HashMap<(String, String), SHA256>,
    images: HashMap<SHA256, (u32, u32, String, Option<SHA256>, u64)>,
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
    fn get_by_path(&self, _file: &FileInfo) -> Option<ImageInfo> {
        None
    }

    fn get_by_hash(&self, file: &FileInfo, hash: &SHA256) -> Option<ImageInfo> {
        self.images.get(hash).map(|tuple| ImageInfo {
            file: file.clone(),
            hash: hash.clone(),
            hash64k: tuple.3.clone(),
            width: tuple.0,
            height: tuple.1,
            mime_type: tuple.2.clone(),
        })
    }

    fn get_by_partial(&self, file: &FileInfo, hash64k: &SHA256) -> Option<ImageInfo> {
        self.images
            .iter()
            .find(|(_, tuple)| {
                tuple.4 == file.file_size()
                    && tuple.3.as_ref().is_some_and(|h| h == hash64k)
                    && tuple.2 == file.expected_mime_type()
            })
            .map(|(hash, tuple)| ImageInfo {
                file: file.clone(),
                hash: hash.clone(),
                hash64k: tuple.3.clone(),
                width: tuple.0,
                height: tuple.1,
                mime_type: tuple.2.clone(),
            })
    }

    fn add_file_location(
        &mut self,
        image: &ImageInfo,
    ) -> Result<(), Box<dyn std::error::Error + '_>> {
        self.paths.insert(
            (
                image.file.folder().canonical_name().to_string(),
                image.file.canonical_name().to_string(),
            ),
            image.hash.clone(),
        );
        Ok(())
    }

    fn store_image_file(
        &mut self,
        image: &ImageInfo,
    ) -> Result<(), Box<dyn std::error::Error + '_>> {
        self.images.insert(
            image.hash.clone(),
            (
                image.width,
                image.height,
                image.mime_type.clone(),
                image.hash64k.clone(),
                image.file.file_size(),
            ),
        );
        self.add_file_location(image)
    }

    fn as_dynamic(&self) -> &dyn ImageDatabase {
        self
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn clone_box(&self) -> Box<dyn ImageDatabase> {
        Box::new(self.clone())
    }
}

impl Display for InMemoryImageDatabase {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "Memory database")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::SHA256;
    use crate::database::ImageDatabase;
    use crate::files::FileInfo;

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
            hash64k: None,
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
            hash64k: None,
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
