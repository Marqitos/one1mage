
pub mod file_system;
pub mod null;

use std::fs::File;
use std::path::{Path, PathBuf};
use crate::ImageDatabase;

/// Cache directory structure
pub struct Cache(PathBuf);

/// Application storage paths (database, cache)
pub trait AppStoragePaths {
    /// Get database file path, if available
    fn database(&self) -> Box<dyn ImageDatabase>;
    /// Get cache directory
    fn cache(&self) -> Cache;
    /// Get app data directory, if available
    fn app_data_dir(&self) -> Option<&Path>;
}

impl Cache {
    /// Get the cache root path
    pub fn path(&self) -> &PathBuf {
        &self.0
    }

    /// Get thumbnail for a hash
    pub fn thumbnail(&self, hash: &crate::SHA256) -> Option<File> {
        // thumbnail path for a hash (uses sharding: first 2 chars / thumb / rest)
        let path = self.0
            .join(hash.first())
            .join("thumb")
            .join(hash.last());
        if path.exists() &&
           path.is_file() {
            match File::open(&path) {
                Ok(file) => Some(file),
                Err(_) => {
                    // TODO: Registrar el error
                    None
                },
            }
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).ok();
                // else: no se pudo determinar la carpeta de la miniatura
            }
            None
        }
    }
}