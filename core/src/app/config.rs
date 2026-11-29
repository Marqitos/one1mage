//! Application configuration and storage paths
//!
//! Manages per-user application data directories for database and cache.

use std::{fs, io};
use std::path::{Path, PathBuf};

/// Product folder name
const PART_PRODUCT_FOLDER: &str = "One1mage";
/// Cache folder name
const PART_CACHE_FOLDER: &str = "cache";
/// Database file name
const PART_DATABASE_FILE: &str = "1mage.sqlite3";

/// Cache directory structure
pub struct Cache(PathBuf);

impl Cache {
    /// Get the cache root path
    pub fn path(&self) -> &PathBuf {
        &self.0
    }
    
    /// Get thumbnail path for a hash (uses sharding: first 2 chars / thumb / rest)
    pub fn thumbnail_path(&self, hash: &crate::SHA256) -> io::Result<PathBuf> {
        Ok(self.0
            .join(hash.first())
            .join("thumb")
            .join(hash.last()))
    }
}

/// Application storage paths (database, cache)
#[derive(Clone, Debug)]
pub struct AppStoragePaths {
    app_data_dir: PathBuf,
}

impl AppStoragePaths {
    /// Create new storage paths from LOCALAPPDATA
    pub fn new(local_app_data: &Path, create: bool) -> io::Result<Self> {
        let app_data_dir = local_app_data.join(PART_PRODUCT_FOLDER);
        if create {
            fs::create_dir_all(&app_data_dir)?;
        }
        Ok(Self {
            app_data_dir,
        })
    }
    
    /// Get database file path
    pub fn database_file(&self) -> PathBuf {
        self.app_data_dir.join(PART_DATABASE_FILE)
    }
    
    /// Get cache directory
    pub fn cache(&self) -> Cache {
        Cache(self.app_data_dir.join(PART_CACHE_FOLDER))
    }
    
    /// Get app data directory
    pub fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }
}