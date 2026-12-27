//! Database module - Data access layer with multiple backends
//!
//! Provides a trait-based abstraction for image metadata storage:
//! - `ImageDatabase` - Trait defining the database interface
//! - `SqliteImageDatabase` - SQLite implementation with full caching
//! - `InMemoryImageDatabase` - In-memory implementation for when database is unavailable

pub mod memory;
pub mod sqlite;

use crate::SHA256;
use crate::files::FileInfo;
use crate::models::image_info::ImageInfo;
use std::any::Any;
use std::fmt::Debug;
use std::path::Path;

/// Trait for image database operations
///
/// Allows switching between different types of storage:
/// - SQLite
/// - Non-persistent implementation
pub trait ImageDatabase: Send + Sync + Debug + Any {
    /// Get image by folder path, file name, and file size, or None
    fn get_by_path(&self, file: &FileInfo) -> Option<ImageInfo>;

    /// Get image by hash and file size, or None
    fn get_by_hash(&self, file: &FileInfo, hash: &SHA256) -> Option<ImageInfo>;

    /// Get a probable candidate by file size, SHA-256 of the first
    /// 64 KiB, and expected MIME type, or None. A match is never proof
    /// of identity: verify with the full hash before reusing it.
    fn get_by_partial(&self, file: &FileInfo, hash64k: &SHA256) -> Option<ImageInfo>;

    /// Add a new file location for an existing image (by hash)
    fn add_file_location(
        &mut self,
        image: &ImageInfo,
    ) -> Result<(), Box<dyn std::error::Error + '_>>;

    /// Store a new image file with all metadata
    fn store_image_file(
        &mut self,
        image: &ImageInfo,
    ) -> Result<(), Box<dyn std::error::Error + '_>>;

    /// Downcast to concrete type
    fn as_dynamic(&self) -> &dyn ImageDatabase;

    /// Downcast to Any for type checking
    fn as_any(&self) -> &dyn Any;

    /// Clone the database as a boxed trait object
    fn clone_box(&self) -> Box<dyn ImageDatabase>;
}

/// Open a database connection, falling back to null implementation on failure
///
/// Attempts to open SQLite database at the given path. If the database
/// cannot be opened (file locked, permission denied, disk full, etc.),
/// returns a `NullImageDatabase` that allows the application to continue
/// without caching.
pub fn open_database(path: &Path) -> Box<dyn ImageDatabase> {
    match sqlite::SqliteImageDatabase::open(path) {
        Ok(db) => Box::new(db),
        Err(error) => {
            eprintln!(
                "Warning: Could not open database at {}: {}. Continuing without cache.",
                path.display(),
                error
            );
            Box::new(memory::InMemoryImageDatabase::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::memory::InMemoryImageDatabase;
    use crate::database::sqlite::SqliteImageDatabase;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TemporaryDatabase(PathBuf);

    impl TemporaryDatabase {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "one1mage-database-mod-test-{}-{}.sqlite",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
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
    fn sqlite_database_implements_trait() {
        let temp_database = TemporaryDatabase::new();
        let database = SqliteImageDatabase::open(&temp_database.0).unwrap();

        // Verify it implements the trait
        let _: &dyn ImageDatabase = &database;
    }

    #[test]
    fn null_database_implements_trait() {
        let database = InMemoryImageDatabase::new();
        let _: &dyn ImageDatabase = &database;
    }

    #[test]
    fn open_database_returns_sqlite_when_available() {
        let temp_database = TemporaryDatabase::new();
        let database = open_database(&temp_database.0);

        // Should be SqliteImageDatabase when file is accessible
        // Check by trying to downcast the boxed trait object
        let is_sqlite = database
            .as_dynamic()
            .as_any()
            .downcast_ref::<SqliteImageDatabase>()
            .is_some();
        assert!(is_sqlite);
    }

    #[test]
    fn open_database_returns_null_when_path_invalid() {
        // Use a path that cannot be created - use a file path where parent is a file
        let invalid_path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts\database.sqlite");
        let database = open_database(&invalid_path);

        // Should fall back to NullImageDatabase
        assert!(database.as_dynamic().as_any().is::<InMemoryImageDatabase>());
    }
}
