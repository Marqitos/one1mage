//! Application configuration

use std::path::{Path, PathBuf};

/// Application configuration
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Whether to create local storage folder if not exists
    create_storage: bool,
    /// UI language code (e.g., "en", "es")
    lang: String,
    /// Log level
    log_level: log::LevelFilter,
    /// Storage path
    storage_path: ConfigPath,
    /// Preferred rendering backend: "gdi", "d2d" or "composition"
    backend: String,
    /// Force software rendering (GDI) even if another backend is preferred
    force_software: bool,
    /// Window background: "black" or "checkered"
    background: String,
}

#[derive(Debug, Clone)]
pub struct ConfigPath {
    local_user: bool,
    machine: bool,
    custom: Option<PathBuf>,
}

impl AppConfig {
    /// Create a new configuration with defaults
    pub fn new(create_storage: bool, lang: String, log_level: log::LevelFilter) -> Self {
        Self {
            create_storage,
            lang,
            log_level,
            storage_path: ConfigPath::default(),
            backend: "d2d".to_string(),
            force_software: false,
            background: "black".to_string(),
        }
    }

    /// Create a new configuration with custom storage path
    pub fn with_custom_storage(
        create_storage: bool,
        lang: String,
        log_level: log::LevelFilter,
        custom_path: PathBuf,
    ) -> Self {
        Self {
            create_storage,
            lang,
            log_level,
            storage_path: ConfigPath::new(custom_path),
            backend: "d2d".to_string(),
            force_software: false,
            background: "black".to_string(),
        }
    }

    /// Get the language code
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Get the log level filter
    pub fn log_level(&self) -> &log::LevelFilter {
        &self.log_level
    }

    /// Check if storage creation is enabled
    pub fn should_create_storage(&self) -> bool {
        self.create_storage
    }

    /// Get custom storage path if set
    pub fn storage_path(&self) -> &ConfigPath {
        &self.storage_path
    }

    /// Get the preferred rendering backend
    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Check if software rendering is forced
    pub fn force_software(&self) -> bool {
        self.force_software
    }

    /// Get the window background style
    pub fn background(&self) -> &str {
        &self.background
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::new(true, "es".to_string(), log::LevelFilter::Debug)
    }
}

impl ConfigPath {
    pub fn new(custom: PathBuf) -> Self {
        Self {
            local_user: false,
            machine: false,
            custom: Some(custom),
        }
    }
    pub fn local_user(&self) -> bool {
        self.local_user
    }
    pub fn machine(&self) -> bool {
        self.machine
    }
    pub fn custom(&self) -> Option<&Path> {
        self.custom.as_deref()
    }
}

impl Default for ConfigPath {
    fn default() -> Self {
        Self {
            local_user: true,
            machine: true,
            custom: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    #[test]
    fn custom_storage_config_preserves_all_values() {
        let config = AppConfig::with_custom_storage(
            false,
            "es".to_string(),
            LevelFilter::Debug,
            PathBuf::from(r"C:\One1mageData"),
        );

        assert!(!config.should_create_storage());
        assert_eq!(config.lang(), "es");
        assert_eq!(config.log_level(), &LevelFilter::Debug);
        assert_eq!(
            config.storage_path().custom(),
            Some(Path::new(r"C:\One1mageData"))
        );
        assert!(!config.storage_path().local_user());
        assert!(!config.storage_path().machine());
    }

    #[test]
    fn default_config_path_uses_local_and_machine_storage() {
        let path = ConfigPath::default();

        assert!(path.local_user());
        assert!(path.machine());
        assert_eq!(path.custom(), None);
    }
}
