use crate::database::memory::InMemoryImageDatabase;
use crate::storage::Cache;
use crate::{AppStoragePaths, ImageDatabase};
use std::fmt::Display;
use std::path::Path;

#[derive(Debug)]
pub struct NullStoragePaths {
    database: Option<Box<dyn ImageDatabase>>,
}

impl NullStoragePaths {
    pub fn new() -> Self {
        Self { database: None }
    }
}

impl Default for NullStoragePaths {
    fn default() -> Self {
        Self::new()
    }
}

impl Display for NullStoragePaths {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NullStoragePaths")
    }
}

impl AppStoragePaths for NullStoragePaths {
    /// Get database file path
    fn database(&self) -> Box<dyn ImageDatabase> {
        if self.database.is_none() {
            // This won't work with &self, so we need a different approach
            // For null implementation, just return a new in-memory database each time
            return Box::new(InMemoryImageDatabase::new());
        }
        // We can't return the boxed trait object from &self, so return a new one
        Box::new(InMemoryImageDatabase::new())
    }

    /// Get cache directory
    fn cache(&self) -> Cache {
        Cache(std::path::PathBuf::new())
    }

    /// Get app data directory
    fn data_dir(&self) -> Option<&Path> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_storage_returns_an_in_memory_database_and_no_data_dir() {
        let storage = NullStoragePaths::new();

        assert!(storage.database().as_any().is::<InMemoryImageDatabase>());
        assert!(storage.cache().path().as_os_str().is_empty());
        assert_eq!(storage.data_dir(), None);
        assert_eq!(format!("{storage}"), "NullStoragePaths");
    }
}
