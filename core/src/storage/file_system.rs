use crate::database::memory::InMemoryImageDatabase;
use crate::database::sqlite::SqliteImageDatabase;
use crate::storage::Cache;
use crate::{AppStoragePaths, ImageDatabase};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Product folder name
const PART_PRODUCT_FOLDER: &str = "One1mage";
/// Cache folder name
const PART_CACHE_FOLDER: &str = "cache";
/// Database file name
const PART_DATABASE_FILE: &str = "1mage.sqlite3";

/// Application storage paths (database, cache)
#[derive(Clone, Debug)]
pub struct FileStoragePaths {
    data_dir: PathBuf,
}

impl FileStoragePaths {
    /// Create new storage paths from LOCALAPPDATA
    pub fn new(app_data: &Path, create: bool) -> io::Result<Self> {
        let data_dir = app_data.join(PART_PRODUCT_FOLDER);
        if create {
            fs::create_dir_all(&data_dir)?;
        }
        Ok(Self { data_dir })
    }
    /// Returns the LOCALAPPDATA path
    pub fn local_app_data_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }
    /// Returns the PROGRAMDATA path
    pub fn program_data_dir() -> Option<PathBuf> {
        std::env::var_os("PROGRAMDATA")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }
    /// Get database file path
    pub fn database_file(&self) -> PathBuf {
        self.data_dir.join(PART_DATABASE_FILE)
    }
}

impl Display for FileStoragePaths {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.data_dir.display())
    }
}
impl AppStoragePaths for FileStoragePaths {
    /// Get database file path
    fn database(&self) -> Box<dyn ImageDatabase> {
        let database_path = self.data_dir.join(PART_DATABASE_FILE);
        match SqliteImageDatabase::open(database_path.as_path()) {
            Ok(sqlite_database) => Box::new(sqlite_database),
            Err(error) => {
                // Falls back to null implementation if unavailable
                eprintln!("No se ha podido cargar la base de datos SQLite: {}", error);
                Box::new(InMemoryImageDatabase::new())
            }
        }
    }

    /// Get cache directory
    fn cache(&self) -> Cache {
        Cache(self.data_dir.join(PART_CACHE_FOLDER))
    }

    /// Get app data directory
    fn data_dir(&self) -> Option<&Path> {
        Some(&self.data_dir.as_path())
    }
}
